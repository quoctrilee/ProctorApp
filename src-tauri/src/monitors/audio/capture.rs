// Audio Capture with cpal
// Captures audio from default microphone, resamples to 16kHz mono for VAD

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rubato::{
    audioadapter_buffers::direct::InterleavedSlice, Async, FixedAsync, Resampler,
    SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const TARGET_SAMPLE_RATE: u32 = 16000;
const CHUNK_DURATION_MS: u64 = 30; // 30ms chunks for VAD (480 samples at 16kHz)
const CHUNK_SAMPLES: usize = (TARGET_SAMPLE_RATE as u64 * CHUNK_DURATION_MS / 1000) as usize;

/// Run audio capture on a dedicated thread (required by cpal)
pub fn run_capture(
    mut consume: impl FnMut(Vec<f32>) -> bool,
    cancel: CancellationToken,
) -> Result<()> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .context("No default input device available")?;

    let config = device
        .default_input_config()
        .context("Failed to get default input config")?;

    tracing::info!(
        "Audio capture: device={:?}, sample_rate={}, channels={}",
        device.name(),
        config.sample_rate().0,
        config.channels()
    );

    let sample_rate = config.sample_rate().0;
    let channels = config.channels() as usize;

    // Create resampler if needed
    let resampler = if sample_rate != TARGET_SAMPLE_RATE {
        let chunk_frames = (sample_rate as u64 * CHUNK_DURATION_MS / 1000) as usize;
        let params = SincInterpolationParameters {
            sinc_len: 256,
            f_cutoff: Some(0.95),
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 256,
            window: WindowFunction::BlackmanHarris2,
        };
        Some(Arc::new(Mutex::new(
            Async::<f32>::new_sinc(
                TARGET_SAMPLE_RATE as f64 / sample_rate as f64,
                2.0,
                &params,
                chunk_frames,
                1, // mono
                FixedAsync::Input,
            )
            .context("Failed to create resampler")?,
        )))
    } else {
        None
    };

    // Buffer for accumulating samples
    let buffer = Arc::new(Mutex::new(Vec::<f32>::new()));

    // Build the input stream
    let buffer_clone = buffer.clone();
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                process_samples(data, channels, &buffer_clone);
            },
            move |err| {
                tracing::error!("Audio stream error: {}", err);
            },
            None,
        )?,
        cpal::SampleFormat::I16 => device.build_input_stream(
            &config.into(),
            move |data: &[i16], _: &cpal::InputCallbackInfo| {
                let samples: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                process_samples(&samples, channels, &buffer_clone);
            },
            move |err| {
                tracing::error!("Audio stream error: {}", err);
            },
            None,
        )?,
        format => {
            anyhow::bail!("Unsupported sample format: {:?}", format);
        }
    };

    stream.play()?;

    // Process buffered samples periodically
    let target_buffer_size = if sample_rate != TARGET_SAMPLE_RATE {
        (sample_rate as u64 * CHUNK_DURATION_MS / 1000) as usize
    } else {
        CHUNK_SAMPLES
    };

    let mut last_data = Instant::now();
    while !cancel.is_cancelled() {
        std::thread::sleep(std::time::Duration::from_millis(10));

        anyhow::ensure!(
            last_data.elapsed() < Duration::from_secs(3),
            "Microphone timed out"
        );
        let mut buf = buffer.lock().unwrap();
        if buf.len() >= target_buffer_size {
            let chunk: Vec<f32> = buf.drain(..target_buffer_size).collect();
            drop(buf); // Release lock before processing

            // Resample if needed
            let resampled = if let Some(ref resampler) = resampler {
                let mut rs = resampler.lock().unwrap();
                let input = InterleavedSlice::new(&chunk, 1, chunk.len())
                    .context("Failed to adapt audio samples for resampling")?;
                match rs.process(&input, None) {
                    Ok(output) => output.take_data(),
                    Err(e) => {
                        tracing::warn!("Resampling error: {}", e);
                        continue;
                    }
                }
            } else {
                chunk
            };

            // Send to VAD processor
            last_data = Instant::now();
            if !consume(resampled) {
                break; // Channel closed
            }
        }
    }

    drop(stream);
    tracing::info!("Audio capture stopped");
    Ok(())
}

/// Process incoming audio samples: convert to mono if needed, accumulate in buffer
fn process_samples(data: &[f32], channels: usize, buffer: &Arc<Mutex<Vec<f32>>>) {
    let mut buf = buffer.lock().unwrap();

    if channels == 1 {
        // Already mono
        buf.extend_from_slice(data);
    } else {
        // Convert to mono by averaging channels
        for chunk in data.chunks(channels) {
            let mono = chunk.iter().sum::<f32>() / channels as f32;
            buf.push(mono);
        }
    }
}
