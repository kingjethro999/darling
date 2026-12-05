# Asset provenance

## Wake-word models (`assets/`)

openWakeWord pipeline, ONNX format (the live path — `wakeword.rs` loads
exactly these three):

- `melspectrogram.onnx` — mel spectrogram frontend
- `embedding_model.onnx` — speech embedding model
- `hey_darling.onnx` + `hey_darling.onnx.data` — trained "Hey Darling"
  classifier (external data file; both must ship together, see
  `tauri.conf.json` bundle resources)

The `*.tflite` files are the same pipeline in TensorFlow Lite format from
the original openWakeWord export. They are not loaded by the current Rust
code; they are kept for a possible retrain/port and are safe to delete if
that work is abandoned. (Copies that once sat under
`crates/jarvis-core/src/` were unreferenced duplicates and were removed.)

Threshold guidance: clean "Hey Darling" clips peak at 0.89-0.95, the
closest look-alike ("Hey Charlie") at 0.69; the default threshold is 0.75
(`DARLING_WAKE_THRESHOLD`).

## Logo

`logo.svg` / `logo-icon.svg` / `logo-mono.svg` / `logo-lockup.svg` are
original artwork for Darling (solid-color geometry, see `LOGO.md`).
PNG exports under `src-tauri/icons/` are generated from `logo-icon.svg`
with ffmpeg — see `LOGO.md` for the exact commands.
