# Audio Monitoring Feature

## Overview

The audio monitoring feature uses Voice Activity Detection (VAD) to detect speech during exam sessions. It captures audio from the default microphone, processes it in real-time, and flags violations based on configurable thresholds.

## Architecture

### Components

1. **Audio Capture** (`capture.rs`)
   - Uses `cpal` for cross-platform audio input
   - Runs on a dedicated thread (required by cpal callback)
   - Resamples audio to 16kHz mono for VAD processing
   - Sends 30ms chunks (480 samples) to the detector

2. **Voice Activity Detection** (`vad.rs`)
   - Uses Silero VAD v5 via ONNX Runtime
   - Processes 512-sample windows (32ms)
   - Returns speech probability [0.0, 1.0]
   - Maintains hidden state for continuous processing

3. **Violation Detector** (`detector.rs`)
   - Processes VAD results on async task
   - Detects speech violations based on duration and frequency
   - Generates events with audio clips
   - Implements merging and cooldown logic

### Data Flow

```
Microphone → cpal callback (std::thread)
           ↓
      Resample to 16kHz mono
           ↓
      30ms chunks (480 samples)
           ↓
      mpsc::channel
           ↓
      VAD Processor (tokio task)
           ↓
      Speech Detection Logic
           ↓
      Event + Audio Clip
```

## Violation Detection Logic

### Thresholds

| Parameter | Default Value | Description |
|-----------|--------------|-------------|
| `SPEECH_THRESHOLD` | 0.6 | VAD probability threshold for speech |
| `MIN_SPEECH_DURATION_MS` | 3000ms | Minimum continuous speech to flag |
| `SLIDING_WINDOW_MS` | 30000ms | Sliding window for speech accumulation |
| `SLIDING_WINDOW_SPEECH_THRESHOLD_MS` | 5000ms | Total speech in window to trigger violation |
| `COOLDOWN_MS` | 10000ms | Cooldown between violations |

### Detection Algorithm

1. **VAD Processing**
   - Each 30ms audio chunk is processed by VAD
   - Speech probability ≥ 0.6 marks the chunk as "speech"

2. **Segment Tracking**
   - Continuous speech frames are grouped into segments
   - Segments track start_ms, end_ms, max_confidence

3. **Violation Trigger**
   - Actual speech time ≥ 5 seconds in a 30-second window
   - OR a single continuous segment ≥ 3 seconds
   - Cooldown: 10 seconds between violations

4. **Audio Clip Recording**
   - Pre-roll: 1 second before speech
   - Post-roll: 1 second after the detection threshold is reached
   - Saved as 16kHz mono WAV file
   - SHA-256 hash for integrity verification

## Event Structure

```json
{
  "type": "AUDIO_SPEECH_DETECTED",
  "source": "audio",
  "severity": "medium",
  "ts": 1702987654321,
  "mono_ms": 1834200,
  "payload": {
    "clip_id": "c_7f3a...",
    "start_ms": 1834200,
    "end_ms": 1841700,
    "duration_ms": 7500,
    "confidence": 0.82,
    "reasons": ["speech_over_threshold", "extended_speech"],
    "model": {
      "vad": "silero-v5",
      "threshold": 0.6
    },
    "clip_sha256": "ab12...",
    "clip_range_ms": [1824200, 1851700],
    "clip_path": "1702987654321_c_7f3a....wav"
  }
}
```

### Severity Levels

- **Low** (0-5 seconds): Brief speech, possibly self-talk
- **Medium** (5-10 seconds): Moderate speech duration
- **High** (>10 seconds): Extended conversation, likely violation

## Configuration

### Policy Field

New desktop sessions use `enable_microphone: true`. A missing flag disables audio for older policies. A nested audio setting takes precedence. Changes before the exam require renewed consent. The microphone check discards the samples and verifies data delivery, including silence. Only event metadata and a local filename are sent to the server.

Example policy

```json
{
  "monitoring": {
    "audio": {
      "enabled": true
    }
  }
}
```

Or flat format:

```json
{
  "enable_microphone": true
}
```

### Model Setup

1. Silero VAD v5.1.2 ships with the app. To restore a missing model:
   ```bash
   cd src-tauri/models/models
   curl -LO https://github.com/snakers4/silero-vad/raw/v5.1.2/src/silero_vad/data/silero_vad.onnx
   ```

2. Verify model exists:
   ```bash
   ls -lh src-tauri/models/silero_vad.onnx
   # Should be ~2.2 MiB
   ```

## Privacy & Consent

### Best Practices

1. **Explicit Consent**
   - Request microphone permission alongside webcam
   - Display clear notice when audio is being recorded
   - Provide opt-out mechanism where appropriate

2. **Data Storage**
   - Audio clips stored in `%LOCALAPPDATA%/ProctorApp/data/audio-clips/`
   - Only violated segments are saved (not continuous recording)
   - Clips include SHA-256 for integrity verification

3. **Review Process**
   - Clips should be reviewed by human proctors
   - False positives (self-talk, ambient noise) should be dismissed
   - Clear appeal process for disputed violations

## Limitations

### Known Issues

1. **False Positives**
   - Loud ambient noise may trigger VAD
   - Self-talk or reading aloud may be flagged
   - Coughing, sneezing may register as speech

2. **False Negatives**
   - Whispered speech may not reach threshold
   - Very quiet conversations may be missed
   - Non-speech vocalizations may not be detected

3. **Performance**
   - VAD runs on CPU (ONNX Runtime)
   - Minimal overhead (~1-2% CPU on modern systems)
   - No GPU required

### Mitigation

- Adjust `SPEECH_THRESHOLD` based on environment
- Use `MIN_SPEECH_DURATION_MS` to filter brief noises
- Combine with webcam AI for corroboration
- Human review of flagged segments

## Testing

### Manual Testing

1. Start exam session with audio enabled
2. Speak for >3 seconds
3. Wait for violation event
4. Check `%LOCALAPPDATA%/ProctorApp/data/audio-clips/` for WAV file
5. Verify event in backend logs

### Unit Tests

```bash
cd src-tauri
cargo test audio
```

### Performance Testing

Monitor CPU usage during active session:
```bash
# Windows
Get-Process proctor-app | Select-Object CPU

# Linux/Mac
top -p $(pgrep proctor-app)
```

## Troubleshooting

### No audio input detected

1. Check default microphone is set in OS settings
2. Verify microphone permissions for the app
3. Check logs for cpal initialization errors

### VAD model not found

```
Error: VAD model not found at "models/silero_vad.onnx"
```

Download the model as per Setup instructions.

### High CPU usage

- Reduce `SAMPLE_RATE` (not recommended, affects accuracy)
- Increase `CHUNK_DURATION_MS` (reduces processing frequency)
- Disable audio monitoring for low-end devices

## Future Enhancements

1. **Speaker Recognition**
   - Enroll student voice at session start
   - Detect second speaker (different voice profile)
   - Requires speaker embedding model

2. **Language Detection**
   - Detect unauthorized language switching
   - Requires language identification model

3. **Keyword Detection**
   - Flag specific prohibited words/phrases
   - Requires speech-to-text integration

4. **Adaptive Thresholds**
   - Calibrate noise floor at session start
   - Adjust thresholds based on environment
   - Learn from false positive feedback

## References

- [Silero VAD](https://github.com/snakers4/silero-vad) - Voice Activity Detection model
- [cpal](https://github.com/RustAudio/cpal) - Cross-platform audio I/O
- [ONNX Runtime](https://onnxruntime.ai/) - Machine learning inference
- [rubato](https://github.com/HEnquist/rubato) - Audio resampling
