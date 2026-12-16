# AI Models

This directory contains AI models used by ProctorApp.

## Silero VAD Model

The audio monitoring feature requires the Silero VAD (Voice Activity Detection) model.

### Bundled model (download only to restore the file)

1. Download `silero_vad.onnx` from the official Silero VAD repository:
   - Direct link: https://github.com/snakers4/silero-vad/raw/v5.1.2/src/silero_vad/data/silero_vad.onnx
   - Or visit: https://github.com/snakers4/silero-vad

2. Place the downloaded file in this directory:
   ```
   src-tauri/models/models/silero_vad.onnx
   ```

3. The file should be approximately 2.2 MiB in size.

### Model Information

- **Model**: Silero VAD v5
- **Input**: 512 samples at 16kHz (32ms window)
- **Output**: Speech probability [0.0, 1.0]
- **License**: MIT License

### Verification

After downloading, verify the file exists:
```bash
ls -lh src-tauri/models/models/silero_vad.onnx
```

Sessions requiring audio will fail preflight if the model cannot run.
