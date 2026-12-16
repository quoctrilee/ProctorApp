// Audio Violation Detector
// Processes VAD results, detects speech violations, generates events with audio clips

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::EventSender;
use anyhow::{Context, Result};
use hound::{SampleFormat, WavSpec, WavWriter};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::path::PathBuf;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::vad::SileroVAD;

const SAMPLE_RATE: u32 = 16000;
const VAD_WINDOW_SAMPLES: usize = 512; // Silero VAD window size

// Detection thresholds
const SPEECH_THRESHOLD: f32 = 0.6; // Speech probability threshold
const MIN_SPEECH_DURATION_MS: u64 = 3000; // 3 seconds continuous speech
const SLIDING_WINDOW_MS: u64 = 30000; // 30 seconds sliding window
const SLIDING_WINDOW_SPEECH_THRESHOLD_MS: u64 = 5000; // 5 seconds in 30s window

// Merging and cooldown
const COOLDOWN_MS: u64 = 10000; // 10 seconds cooldown between violations

// Audio clip settings
const PRE_ROLL_MS: u64 = 1000; // 1 second before speech
const POST_ROLL_MS: u64 = 1000; // 1 second after speech

/// Speech segment detected by VAD
#[derive(Debug, Clone)]
struct SpeechSegment {
    start_ms: u64,
    end_ms: u64,
    max_confidence: f32,
}

/// Main detector loop
pub async fn run_detector(
    mut sample_rx: mpsc::Receiver<Vec<f32>>,
    bus: EventSender,
    cancel: CancellationToken,
    meter: &super::Meter,
) -> Result<()> {
    // Load VAD model
    let mut vad = SileroVAD::load()?;

    let mut samples = VecDeque::new();
    let mut history = VecDeque::<f32>::new();
    let mut segments = VecDeque::<SpeechSegment>::new();
    let mut last_violation = None;
    let mut pending: Option<u64> = None;
    let mut now = 0u64;
    const FRAME_MS: u64 = VAD_WINDOW_SAMPLES as u64 * 1000 / SAMPLE_RATE as u64;
    const HISTORY: usize = ((SLIDING_WINDOW_MS + PRE_ROLL_MS + POST_ROLL_MS + FRAME_MS)
        * SAMPLE_RATE as u64
        / 1000) as usize;

    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => break,
            chunk = sample_rx.recv() => chunk.context("Audio stream closed")?,
        };
        samples.extend(chunk);
        while samples.len() >= VAD_WINDOW_SAMPLES {
            let frame: Vec<_> = samples.drain(..VAD_WINDOW_SAMPLES).collect();
            let probability = vad.process_chunk(&frame)?;
            meter.update(&frame, probability, probability >= SPEECH_THRESHOLD);
            history.extend(frame);
            history.drain(..history.len().saturating_sub(HISTORY));
            now += FRAME_MS;
            while segments.front().is_some_and(|s| {
                pending.is_none() && s.end_ms <= now.saturating_sub(SLIDING_WINDOW_MS)
            }) {
                segments.pop_front();
            }
            if probability >= SPEECH_THRESHOLD {
                if let Some(seg) = segments.back_mut().filter(|s| s.end_ms == now - FRAME_MS) {
                    seg.end_ms = now;
                    seg.max_confidence = seg.max_confidence.max(probability);
                } else {
                    segments.push_back(SpeechSegment {
                        start_ms: now - FRAME_MS,
                        end_ms: now,
                        max_confidence: probability,
                    });
                }
                if pending.is_none() && should_trigger_violation(&segments, now, last_violation) {
                    pending = Some(now + POST_ROLL_MS);
                }
            }
            if pending.is_some_and(|deadline| now >= deadline) {
                let mut segment = segments.back().unwrap().clone();
                let mut duration = segment.end_ms - segment.start_ms;
                if duration < MIN_SPEECH_DURATION_MS || segment.start_ms >= now - POST_ROLL_MS {
                    let cutoff = now.saturating_sub(SLIDING_WINDOW_MS + POST_ROLL_MS);
                    segment.start_ms = segments.front().unwrap().start_ms.max(cutoff);
                    duration = segments
                        .iter()
                        .map(|s| s.end_ms.saturating_sub(s.start_ms.max(cutoff)))
                        .sum();
                    segment.max_confidence =
                        segments.iter().map(|s| s.max_confidence).fold(0., f32::max);
                }
                let start = segment.start_ms.saturating_sub(PRE_ROLL_MS);
                let len = ((now - start) * SAMPLE_RATE as u64 / 1000) as usize;
                let offset = history.len().saturating_sub(len);
                let clip = &history.make_contiguous()[offset..];
                generate_violation_event(&bus, &segment, duration, clip, start, now).await?;
                last_violation = Some(now);
                pending = None;
                segments.clear();
            }
        }
    }
    tracing::info!("Audio detector stopped");
    Ok(())
}

/// Check if violation conditions are met
fn should_trigger_violation(
    segments: &VecDeque<SpeechSegment>,
    current_ms: u64,
    last_violation_ms: Option<u64>,
) -> bool {
    // Cooldown check
    if last_violation_ms.is_some_and(|last| current_ms.saturating_sub(last) < COOLDOWN_MS) {
        return false;
    }

    // Calculate total speech in sliding window
    let window_start = current_ms.saturating_sub(SLIDING_WINDOW_MS);
    let total_speech_ms: u64 = segments
        .iter()
        .filter(|seg| seg.end_ms >= window_start)
        .map(|seg| seg.end_ms.saturating_sub(seg.start_ms.max(window_start)))
        .sum();

    total_speech_ms >= SLIDING_WINDOW_SPEECH_THRESHOLD_MS
        || segments.iter().any(|seg| {
            seg.start_ms >= window_start
                && seg.end_ms.saturating_sub(seg.start_ms) >= MIN_SPEECH_DURATION_MS
        })
}

/// Generate violation event with audio clip
async fn generate_violation_event(
    bus: &EventSender,
    segment: &SpeechSegment,
    duration_ms: u64,
    audio_data: &[f32],
    recording_start_ms: u64,
    current_ms: u64,
) -> Result<()> {
    let clip_id = format!("c_{}", Uuid::now_v7().simple());

    // Save audio clip
    let clip_path = save_audio_clip(&clip_id, audio_data)?;

    // Calculate SHA256 of the clip
    let clip_sha256 = {
        let clip_data = std::fs::read(&clip_path)?;
        let mut hasher = Sha256::new();
        hasher.update(&clip_data);
        hex::encode(hasher.finalize())
    };

    // Determine severity based on duration
    let severity = match duration_ms {
        0..=5000 => Severity::Low,
        5001..=10000 => Severity::Medium,
        _ => Severity::High,
    };

    // Build reasons
    let mut reasons = vec!["speech_over_threshold".to_string()];
    if duration_ms > 10000 {
        reasons.push("extended_speech".to_string());
    }

    let event = RawEvent {
        event_type: "AUDIO_SPEECH_DETECTED".to_string(),
        source: EventSource::Audio,
        severity,
        ts: now_ms(),
        mono_ms: segment.start_ms,
        payload: json!({
            "clip_id": clip_id,
            "start_ms": segment.start_ms,
            "end_ms": segment.end_ms,
            "duration_ms": duration_ms,
            "confidence": segment.max_confidence,
            "reasons": reasons,
            "model": {
                "vad": "silero-v5",
                "threshold": SPEECH_THRESHOLD,
            },
            "clip_sha256": clip_sha256,
            "clip_range_ms": [recording_start_ms, current_ms],
            "clip_path": clip_path.file_name().unwrap().to_string_lossy(),
        }),
        throttle_key: Some(format!("audio_speech_{}", segment.start_ms)),
    };

    bus.send(event)
        .await
        .context("Failed to publish audio violation event")?;
    tracing::info!(
        "Audio violation detected: duration={}ms, confidence={:.2}",
        duration_ms,
        segment.max_confidence
    );

    Ok(())
}

/// Save audio clip to disk
fn save_audio_clip(clip_id: &str, samples: &[f32]) -> Result<PathBuf> {
    let public_dir = dirs_next::data_local_dir()
        .context("Missing local data directory")?
        .join("ProctorApp/data/audio-clips");
    std::fs::create_dir_all(&public_dir)?;

    let filename = format!("{}_{}.wav", now_ms(), clip_id);
    let path = public_dir.join(&filename);

    let spec = WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };

    let mut writer = WavWriter::create(&path, spec)?;

    for &sample in samples {
        let sample_i16 = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
        writer.write_sample(sample_i16)?;
    }

    writer.finalize()?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(start_ms: u64, end_ms: u64) -> SpeechSegment {
        SpeechSegment {
            start_ms,
            end_ms,
            max_confidence: 0.8,
        }
    }

    #[test]
    fn violation_triggers_on_long_segment_or_accumulated_speech() {
        assert!(should_trigger_violation(
            &VecDeque::from([segment(1_000, 4_000)]),
            4_000,
            None,
        ));
        assert!(should_trigger_violation(
            &VecDeque::from([segment(1_000, 3_000), segment(8_000, 11_000)]),
            11_000,
            None,
        ));
        assert!(!should_trigger_violation(
            &VecDeque::from([segment(1_000, 3_000), segment(8_000, 10_000)]),
            10_000,
            None,
        ));
    }

    #[test]
    fn violation_respects_cooldown() {
        assert!(!should_trigger_violation(
            &VecDeque::from([segment(10_000, 13_000)]),
            13_000,
            Some(5_000),
        ));
    }
}
