//! "Hey Darling" detection: a streaming port of the openWakeWord pipeline
//! (melspectrogram → speech embedding → wake-word classifier) on ONNX Runtime.

use anyhow::{Context, Result};
use ort::{session::Session, value::Tensor};
use std::{collections::VecDeque, path::Path};

/// Audio is processed in 80 ms chunks of 16 kHz samples.
pub const CHUNK: usize = 1280;
const MEL_CONTEXT: usize = CHUNK + 480; // 3 extra STFT hops of overlap → 8 mel frames per chunk
const MEL_WINDOW: usize = 76; // mel frames per embedding
const EMB_WINDOW: usize = 16; // embeddings per classification
// The runtime detection threshold is a user setting (`config::WakeSensitivity`).

pub struct WakeWord {
    mel: Session,
    emb: Session,
    clf: Session,
    raw: VecDeque<i16>,
    pending: Vec<i16>,
    mels: VecDeque<[f32; 32]>,
    embs: VecDeque<Vec<f32>>,
    cooldown: usize,
}

fn session(env: &ort::environment::Environment, path: &Path) -> Result<Session> {
    Session::builder(env)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_intra_threads(1)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .commit_from_file(path)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("loading {}", path.display()))
}

impl WakeWord {
    /// `dir` must contain melspectrogram.onnx, embedding_model.onnx and hey_darling.onnx (+ .data).
    pub fn load(dir: &Path) -> Result<Self> {
        let env = ort::init()
            .build()
            .map_err(|e| anyhow::anyhow!("ONNX Runtime init: {e}"))?;
        let mut w = WakeWord {
            mel: session(&env, &dir.join("melspectrogram.onnx"))?,
            emb: session(&env, &dir.join("embedding_model.onnx"))?,
            clf: session(&env, &dir.join("hey_darling.onnx"))?,
            raw: VecDeque::with_capacity(MEL_CONTEXT),
            pending: Vec::with_capacity(CHUNK * 2),
            mels: VecDeque::with_capacity(MEL_WINDOW + 8),
            embs: VecDeque::with_capacity(EMB_WINDOW + 1),
            cooldown: 0,
        };
        w.reset();
        Ok(w)
    }

    /// Clears all state (call after a detection or after the mic was paused).
    pub fn reset(&mut self) {
        self.raw.clear();
        self.pending.clear();
        self.mels.clear();
        self.mels
            .extend(std::iter::repeat_n([1.0f32; 32], MEL_WINDOW)); // openWakeWord's initial buffer
        self.embs.clear();
    }

    /// Feeds audio; returns the highest score seen in this call (0..1).
    pub fn push(&mut self, samples: &[i16]) -> Result<f32> {
        self.pending.extend_from_slice(samples);
        let mut best = 0.0f32;
        while self.pending.len() >= CHUNK {
            let chunk: Vec<i16> = self.pending.drain(..CHUNK).collect();
            let score = self.process_chunk(&chunk)?;
            if self.cooldown > 0 {
                self.cooldown -= 1;
            } else {
                best = best.max(score);
            }
        }
        Ok(best)
    }

    /// Ignore detections for the next `chunks` × 80 ms (used right after a trigger).
    pub fn suppress(&mut self, chunks: usize) {
        self.cooldown = chunks;
        self.embs.clear();
    }

    fn process_chunk(&mut self, chunk: &[i16]) -> Result<f32> {
        for &s in chunk {
            if self.raw.len() == MEL_CONTEXT {
                self.raw.pop_front();
            }
            self.raw.push_back(s);
        }
        if self.raw.len() < MEL_CONTEXT {
            return Ok(0.0);
        }

        // 1. melspectrogram of the last 1760 samples → 8 frames × 32 bins
        let audio: Vec<f32> = self.raw.iter().map(|&s| s as f32).collect();
        let input = Tensor::from_array(([1usize, MEL_CONTEXT], audio))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let out = self
            .mel
            .run(ort::inputs!["input" => input])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let (_, data) = out["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        for frame in data.as_chunks::<32>().0 {
            let mut m = [0f32; 32];
            for (dst, &v) in m.iter_mut().zip(frame) {
                *dst = v / 10.0 + 2.0;
            }
            if self.mels.len() == MEL_WINDOW {
                self.mels.pop_front();
            }
            self.mels.push_back(m);
        }
        drop(out);

        // 2. embedding of the last 76 mel frames → 96 values
        let flat: Vec<f32> = self.mels.iter().flat_map(|m| m.iter().copied()).collect();
        let input = Tensor::from_array(([1usize, MEL_WINDOW, 32, 1], flat))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let out = self
            .emb
            .run(ort::inputs!["input_1" => input])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let (_, data) = out["conv2d_19"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        if self.embs.len() == EMB_WINDOW {
            self.embs.pop_front();
        }
        self.embs.push_back(data.to_vec());
        drop(out);

        if self.embs.len() < EMB_WINDOW {
            return Ok(0.0);
        }
        // 3. classifier over the last 16 embeddings
        let flat: Vec<f32> = self.embs.iter().flat_map(|e| e.iter().copied()).collect();
        let input = Tensor::from_array(([1usize, EMB_WINDOW, 96], flat))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let out = self
            .clf
            .run(ort::inputs!["x" => input])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let (_, data) = out["sigmoid"]
            .try_extract_tensor::<f32>()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(data.first().copied().unwrap_or(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured on clean TTS clips: "Hey Darling" peaks at 0.89–0.95 across six voices, the worst
    /// look-alike ("Hey Charlie, …") at 0.69. A real, noisy laptop mic scores lower, which is why
    /// the runtime threshold is a setting; this guards the model's separation, not any one setting.
    const POSITIVE_FLOOR: f32 = 0.85;
    const NEGATIVE_CEILING: f32 = 0.70;

    fn assets() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    fn max_score(ww: &mut WakeWord, samples: &[i16]) -> f32 {
        let mut padded = vec![0i16; 16000];
        padded.extend_from_slice(samples);
        padded.extend(std::iter::repeat_n(0i16, 16000));
        padded
            .chunks(320)
            .map(|c| ww.push(c).unwrap())
            .fold(0.0, f32::max)
    }

    /// Raw s16le 16 kHz clips in tests/fixtures/wake (or DARLING_WAKE_FIXTURES):
    /// every *positive*.raw must trigger, every *negative*.raw must not.
    #[test]
    fn detects_wake_word_fixtures() {
        let dir = std::env::var("DARLING_WAKE_FIXTURES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wake")
            });
        let mut checked = (0, 0);
        let mut ww = WakeWord::load(&assets()).unwrap();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".raw") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let samples: Vec<i16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c))
                .collect();
            ww.reset();
            let s = max_score(&mut ww, &samples);
            println!("{name}: {s:.4}");
            if name.contains("positive") {
                assert!(s > POSITIVE_FLOOR, "{name} should trigger ({s})");
                checked.0 += 1;
            } else if name.contains("negative") {
                assert!(s < NEGATIVE_CEILING, "{name} should not trigger ({s})");
                checked.1 += 1;
            }
        }
        assert!(
            checked.0 >= 1 && checked.1 >= 1,
            "no fixtures found in {}",
            dir.display()
        );
    }
}
