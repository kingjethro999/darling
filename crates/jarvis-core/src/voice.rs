//! Voice: microphone capture with adaptive end-of-speech detection, Whisper transcription,
//! and a pipelined sentence-by-sentence text-to-speech player.

use crate::config::{Config, TtsMode, Voice};
use anyhow::{Context, Result, bail};
use std::{
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

pub const RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms

// ---------------------------------------------------------------- capture

/// Converts a linear `i16` RMS value to dBFS, clamped at `-96.0`.
pub fn rms_to_dbfs(rms: f32) -> f32 {
    if rms <= 0.5 {
        -96.0
    } else {
        (20.0 * (rms / 32_768.0).log10()).max(-96.0)
    }
}

/// DC-removed RMS level of a frame expressed in dBFS.
pub fn frame_dbfs(samples: &[i16]) -> f32 {
    rms_to_dbfs(frame_rms(samples))
}

/// Adaptive voice-activity detector working on 20 ms frames in DC-removed dBFS.
///
/// Speech must clear a high relative bar to start (`+12 dB` over the floor, above `-62 dBFS`)
/// but only a lower one to continue (`+6 dB` over the floor, above `-66 dBFS`), so quiet
/// built-in laptop mics work and soft trailing syllables don't count as silence. The noise
/// floor drops quickly on quieter frames and rises slowly (`0.06 dB/frame` ≈ 3 dB/s) so
/// speaking softly never lifts it.
pub struct Vad {
    floor_db: f32,
    frames: usize,
    speech_run: usize,
    silence_run: usize,
    speech_frames: usize,
    in_speech: bool,
    no_speech_limit: usize,
    pub heard_speech: bool,
}

pub enum VadState {
    Continue,
    EndOfSpeech,
    NoSpeech,
}

impl Default for Vad {
    fn default() -> Self {
        Vad {
            floor_db: -90.0,
            frames: 0,
            speech_run: 0,
            silence_run: 0,
            speech_frames: 0,
            in_speech: false,
            no_speech_limit: Self::NO_SPEECH_FRAMES,
            heard_speech: false,
        }
    }
}

impl Vad {
    const CALIBRATE: usize = 12; // 240 ms
    const START_FRAMES: usize = 4; // 80 ms of speech to start
    const END_FRAMES: usize = 75; // 1.5 s of silence ends a normal utterance
    const END_FRAMES_SHORT: usize = 110; // 2.2 s while fewer than ~1.2 s have been spoken
    const SHORT_UTTERANCE: usize = 60;
    const NO_SPEECH_FRAMES: usize = 400; // 8 s
    const FLOOR_MIN_DB: f32 = -90.0;
    const START_MARGIN_DB: f32 = 12.0;
    const CONTINUE_MARGIN_DB: f32 = 6.0;
    const START_ABS_DB: f32 = -62.0;
    const CONTINUE_ABS_DB: f32 = -66.0;
    const FLOOR_RISE_PER_FRAME_DB: f32 = 0.06;

    /// A detector that already knows the background level (linear RMS, e.g. measured by the
    /// wake-word listener), so it can start mid-speech without calibrating on the user's voice.
    pub fn with_floor(floor_rms: f32) -> Self {
        Vad {
            floor_db: rms_to_dbfs(floor_rms).max(Self::FLOOR_MIN_DB),
            frames: Self::CALIBRATE,
            ..Vad::default()
        }
    }

    /// A follow-up window: the user gets `seconds` to start talking, else the window closes.
    pub fn follow_up(seconds: f32) -> Self {
        Vad {
            no_speech_limit: Self::CALIBRATE + (seconds * 50.0) as usize,
            ..Vad::default()
        }
    }

    /// Returns (level 0..1 for the HUD, state). Accepts linear `i16` RMS.
    pub fn push(&mut self, rms: f32) -> (f32, VadState) {
        self.frames += 1;
        let db = rms_to_dbfs(rms).max(Self::FLOOR_MIN_DB);
        if self.frames <= Self::CALIBRATE {
            self.floor_db = if self.frames == 1 {
                db
            } else {
                self.floor_db * 0.7 + db * 0.3
            }
            .max(Self::FLOOR_MIN_DB);
            return (0.0, VadState::Continue);
        }
        let starts = db > self.floor_db + Self::START_MARGIN_DB && db > Self::START_ABS_DB;
        let continues = db > self.floor_db + Self::CONTINUE_MARGIN_DB && db > Self::CONTINUE_ABS_DB;
        let speaking = if self.in_speech { continues } else { starts };
        if speaking {
            self.speech_run += 1;
            self.silence_run = 0;
            if self.speech_run >= Self::START_FRAMES {
                self.heard_speech = true;
                self.in_speech = true;
            }
            if self.in_speech {
                self.speech_frames += 1;
            }
        } else {
            self.speech_run = 0;
            self.silence_run += 1;
            if self.silence_run > 10 {
                self.in_speech = false;
            }
            // Asymmetric noise-floor adaptation (from hex-dev): drop quickly on quieter frames,
            // rise very slowly on steady background noise, never track speech upward.
            if db < self.floor_db + 8.0 {
                if db < self.floor_db {
                    self.floor_db = (self.floor_db * 0.8 + db * 0.2).max(Self::FLOOR_MIN_DB);
                } else {
                    self.floor_db = (self.floor_db + Self::FLOOR_RISE_PER_FRAME_DB).min(db);
                }
            }
        }
        let level = ((db - self.floor_db) / 30.0).clamp(0.0, 1.0);
        let end_after = if self.speech_frames < Self::SHORT_UTTERANCE {
            Self::END_FRAMES_SHORT
        } else {
            Self::END_FRAMES
        };
        let state = if self.heard_speech && self.silence_run >= end_after {
            VadState::EndOfSpeech
        } else if !self.heard_speech && self.frames >= self.no_speech_limit {
            VadState::NoSpeech
        } else {
            VadState::Continue
        };
        (level, state)
    }
}

pub fn frame_rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mean = samples.iter().map(|&s| s as f64).sum::<f64>() / samples.len() as f64;
    let var = samples
        .iter()
        .map(|&s| (s as f64 - mean).powi(2))
        .sum::<f64>()
        / samples.len() as f64;
    var.sqrt() as f32
}

/// A microphone the user can pick: `id` is what the recorder takes (PipeWire node name,
/// DirectShow device name), `name` what people read.
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct MicDevice {
    pub id: String,
    pub name: String,
}

/// Capture devices from `pw-dump` JSON: Audio/Source nodes only, so speakers and monitor
/// streams never show up as microphones (isair skips output-only devices the same way).
pub fn parse_pw_dump(json: &str) -> Vec<MicDevice> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let p = o.pointer("/info/props")?;
            let class = p["media.class"].as_str()?;
            if !(class == "Audio/Source"
                || class == "Audio/Source/Virtual"
                || class == "Audio/Duplex")
            {
                return None;
            }
            let id = p["node.name"].as_str()?.to_string();
            if id.contains(".monitor") {
                return None;
            }
            if p["port.availability"]
                .as_str()
                .is_some_and(|a| a.eq_ignore_ascii_case("not available"))
            {
                return None;
            }
            let name = p["node.description"]
                .as_str()
                .or(p["node.nick"].as_str())
                .unwrap_or(&id)
                .to_string();
            Some(MicDevice { id, name })
        })
        .collect()
}

/// The microphones on this computer.
pub async fn microphones() -> Vec<MicDevice> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(crate::win::microphones)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|n| MicDevice {
                id: n.clone(),
                name: n,
            })
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        tokio::task::spawn_blocking(crate::mac::microphones)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|n| MicDevice {
                id: n.clone(),
                name: n,
            })
            .collect()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let o = crate::sys::run("pw-dump", &[], Duration::from_secs(5)).await;
        parse_pw_dump(&o.stdout)
    }
}

/// The device for a saved choice: an exact id or name beats a partial name match. `None`
/// when the chosen microphone isn't connected; the caller says so instead of switching
/// silently (isair's rule).
pub fn pick_mic<'a>(devices: &'a [MicDevice], wanted: &str) -> Option<&'a MicDevice> {
    let w = wanted.trim().to_lowercase();
    if w.is_empty() {
        return None;
    }
    devices
        .iter()
        .find(|d| d.id.to_lowercase() == w || d.name.to_lowercase() == w)
        .or_else(|| {
            devices
                .iter()
                .find(|d| d.name.to_lowercase().contains(&w) || d.id.to_lowercase().contains(&w))
        })
}

/// Live 16 kHz mono microphone stream (PipeWire on Linux, FFmpeg DirectShow on Windows,
/// FFmpeg AVFoundation on macOS), read in 20 ms frames.
pub struct Mic {
    child: Child,
    out: tokio::process::ChildStdout,
    pending: Vec<u8>,
    buf: Vec<u8>,
}

impl Mic {
    /// Opens `device` (an id from [`microphones`]) or the system default.
    #[cfg(windows)]
    pub fn open(device: Option<&str>) -> Result<Mic> {
        let device = match device.filter(|d| !d.trim().is_empty()) {
            Some(d) => d.to_string(),
            None => crate::win::default_microphone().context(
                "no microphone found (FFmpeg lists no DirectShow audio device; is FFmpeg installed?)",
            )?,
        };
        let input = format!("audio={device}");
        let rate = RATE.to_string();
        let mut child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "dshow",
                "-audio_buffer_size",
                "20",
                "-i",
                &input,
                "-ac",
                "1",
                "-ar",
                &rate,
                "-f",
                "s16le",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("cannot start FFmpeg for the microphone")?;
        let out = child.stdout.take().context("no audio stream")?;
        Ok(Mic {
            child,
            out,
            pending: Vec::with_capacity(FRAME * 4),
            buf: vec![0u8; FRAME * 2],
        })
    }

    /// Opens `device` (a name from [`microphones`]) or the system default, through
    /// FFmpeg's AVFoundation input.
    #[cfg(target_os = "macos")]
    pub fn open(device: Option<&str>) -> Result<Mic> {
        let input = crate::mac::mic_input(device);
        let rate = RATE.to_string();
        let mut child = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "avfoundation",
                "-i",
                &input,
                "-ac",
                "1",
                "-ar",
                &rate,
                "-f",
                "s16le",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("cannot start FFmpeg for the microphone (brew install ffmpeg)")?;
        let out = child.stdout.take().context("no audio stream")?;
        Ok(Mic {
            child,
            out,
            pending: Vec::with_capacity(FRAME * 4),
            buf: vec![0u8; FRAME * 2],
        })
    }

    /// Opens `device` (a PipeWire node name from [`microphones`]) or the default source.
    /// Deliberately leaves `media.role` unset so WirePlumber does not force A2DP Bluetooth
    /// headphones into HFP/HSP hands-free mode (the lesson from hex-dev).
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn open(device: Option<&str>) -> Result<Mic> {
        let rate = RATE.to_string();
        let mut args = vec!["--rate", &rate, "--channels", "1", "--format", "s16"];
        if let Some(d) = device.filter(|d| !d.trim().is_empty()) {
            args.extend(["--target", d]);
        }
        args.push("-");
        let mut child = Command::new("pw-record")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("cannot start pw-record (PipeWire)")?;
        let out = child.stdout.take().context("no audio stream")?;
        Ok(Mic {
            child,
            out,
            pending: Vec::with_capacity(FRAME * 4),
            buf: vec![0u8; FRAME * 2],
        })
    }

    /// Next 20 ms frame, or None when the stream ended.
    pub async fn frame(&mut self) -> Result<Option<Vec<i16>>> {
        while self.pending.len() < FRAME * 2 {
            let n = self
                .out
                .read(&mut self.buf)
                .await
                .context("microphone read failed")?;
            if n == 0 {
                return Ok(None);
            }
            self.pending.extend_from_slice(&self.buf[..n]);
        }
        let bytes: Vec<u8> = self.pending.drain(..FRAME * 2).collect();
        Ok(Some(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c))
                .collect(),
        ))
    }

    pub async fn close(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

pub struct Captured {
    pub samples: Vec<i16>,
    pub heard_speech: bool,
    /// Loudest 20 ms frame (RMS); near zero means the mic sends silence.
    pub peak: f32,
}

/// A muted or dead microphone delivers frames of (almost) pure zeros. Lowered from 20 to
/// 10 so quiet built-in laptop mics (around -58 dBFS) are not falsely rejected as silent.
const SILENT_PEAK: f32 = 10.0;

impl Captured {
    /// Every sample is literally zero (dead stream or hardware-muted input).
    pub fn is_digital_silence(&self) -> bool {
        !self.samples.is_empty() && self.samples.iter().all(|&s| s == 0)
    }

    /// More than a second and a half of audio with no sound at all: the microphone is
    /// muted, disconnected or not the one the user speaks into (isair's capture check).
    pub fn mic_silent(&self) -> bool {
        self.samples.len() > RATE as usize * 3 / 2
            && (self.is_digital_silence() || self.peak < SILENT_PEAK)
    }
}

/// Captures one utterance from an open mic: until `stop` fires, speech ends (if `auto_stop`),
/// or 30 s pass. `prefix` is audio already heard (e.g. the wake word and what followed it).
/// `on_level` receives a 0..1 level every 20 ms.
pub async fn capture(
    mic: &mut Mic,
    stop: oneshot::Receiver<()>,
    vad: Vad,
    prefix: Vec<i16>,
    auto_stop: bool,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    capture_opts(mic, stop, vad, prefix, auto_stop, false, on_level).await
}

async fn capture_opts(
    mic: &mut Mic,
    mut stop: oneshot::Receiver<()>,
    mut vad: Vad,
    prefix: Vec<i16>,
    auto_stop: bool,
    release_tail: bool,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    let mut peak = frame_rms(&prefix);
    let mut samples = prefix;
    samples.reserve(RATE as usize * 10);
    let max = RATE as usize * 30;
    let mut released = false;
    let mut tail_frames = 0usize;
    let mut tail_quiet = 0usize;
    // Dynamic post-release tail (from hex-dev): 200 ms base, up to 600 ms while speech lasts.
    const TAIL_MIN_FRAMES: usize = 10;
    const TAIL_MAX_FRAMES: usize = 30;
    const TAIL_QUIET_STOP: usize = 8;
    loop {
        let frame = if released {
            mic.frame().await?
        } else {
            tokio::select! {
                _ = &mut stop => {
                    if !release_tail {
                        break;
                    }
                    released = true;
                    continue;
                }
                f = mic.frame() => f?,
            }
        };
        let Some(frame) = frame else { break };
        let rms = frame_rms(&frame);
        peak = peak.max(rms);
        let (level, state) = vad.push(rms);
        on_level(level);
        samples.extend_from_slice(&frame);
        if released {
            tail_frames += 1;
            if rms_to_dbfs(rms) > (vad.floor_db + Vad::CONTINUE_MARGIN_DB).max(Vad::CONTINUE_ABS_DB)
            {
                tail_quiet = 0;
            } else {
                tail_quiet += 1;
            }
            if tail_frames >= TAIL_MAX_FRAMES
                || (tail_frames >= TAIL_MIN_FRAMES && tail_quiet >= TAIL_QUIET_STOP)
            {
                break;
            }
        }
        if (auto_stop && !matches!(state, VadState::Continue)) || samples.len() >= max {
            break;
        }
    }
    Ok(Captured {
        samples,
        heard_speech: vad.heard_speech,
        peak,
    })
}

/// Opens the mic and captures one utterance (push-to-talk).
pub async fn record(
    device: Option<&str>,
    stop: oneshot::Receiver<()>,
    auto_stop: bool,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    let mut mic = Mic::open(device)?;
    let cap = capture(&mut mic, stop, Vad::default(), vec![], auto_stop, on_level).await;
    mic.close().await;
    cap
}

/// Opens the mic for push-to-talk dictation, keeping a short dynamic tail after `stop` so
/// the final syllable isn't clipped when the hotkey is released.
pub async fn record_with_tail(
    device: Option<&str>,
    stop: oneshot::Receiver<()>,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    let mut mic = Mic::open(device)?;
    let cap = capture_opts(
        &mut mic,
        stop,
        Vad::default(),
        vec![],
        false,
        true,
        on_level,
    )
    .await;
    mic.close().await;
    cap
}

/// Trims leading and trailing silence from 20 ms frames before uploading to Whisper, keeping
/// 120 ms of lead-in and 100 ms of tail so word edges stay intact while silent padding that
/// triggers hallucinations is removed (from hex-dev).
pub fn trim_silence(samples: &[i16]) -> &[i16] {
    if samples.len() < FRAME * 12 {
        return samples;
    }
    let frames: Vec<f32> = samples.chunks_exact(FRAME).map(frame_dbfs).collect();
    if frames.is_empty() {
        return samples;
    }
    let mut sorted = frames.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted[sorted.len() / 10];
    let threshold = (floor + 10.0).max(-52.0);
    let Some(first) = frames.iter().position(|&db| db > threshold) else {
        return samples;
    };
    let last = frames
        .iter()
        .rposition(|&db| db > threshold)
        .unwrap_or(first);
    let start_frame = first.saturating_sub(6); // 120 ms lead-in
    let end_frame = (last + 1 + 5).min(frames.len()); // 100 ms tail
    if end_frame <= start_frame || (end_frame - start_frame) < 10 {
        return samples;
    }
    &samples[start_frame * FRAME..end_frame * FRAME]
}

pub fn wav(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Speech to text through the first service that answers: Groq's Whisper, OpenAI's, or a
/// Whisper server on this computer (see `stt`). With no internet the cloud ones fail at
/// once and the local one answers. Returns an empty string for silence/hallucinations.
pub async fn transcribe(http: &reqwest::Client, cfg: &Config, cap: &Captured) -> Result<String> {
    if cfg.stt.is_empty() {
        bail!(
            "Voice input needs speech-to-text: a Groq key (free), an OpenAI key, or a local Whisper server (LOCAL_STT_BASE_URL)."
        )
    }
    if cap.samples.len() < RATE as usize / 3 {
        return Ok(String::new());
    }
    let audio = wav(&condition_audio(trim_silence(&cap.samples)));
    let (language, words) = {
        let p = cfg.prefs();
        (p.language.clone(), p.vocabulary.clone())
    };
    let prompt = whisper_prompt(&language, &words);
    let mut errors = vec![];
    for ep in &cfg.stt {
        match transcribe_with(http, ep, &audio, &language, prompt.as_deref()).await {
            Ok(v) => {
                let text = tidy_cjk_spacing(&strip_trailing_credits(&strip_prompt_echo(
                    &strip_wake(&speech_text(&v)),
                )));
                return Ok(
                    if is_hallucination(&text) || is_vocabulary_echo(&text, &words) {
                        String::new()
                    } else {
                        with_vocabulary(&text, &words)
                    },
                );
            }
            Err(e) => {
                tracing::warn!("speech-to-text via {} failed: {e:#}", ep.name);
                errors.push(format!("{}: {e:#}", ep.name));
            }
        }
    }
    bail!("transcription failed ({})", errors.join("; "))
}

/// Words of the user's vocabulary that reach the Whisper prompt (it holds 224 tokens).
const PROMPT_WORDS: usize = 40;

/// The Whisper prompt: the wake word (for English or unknown speech: the prompt should
/// match the spoken language, Groq's guidance) and the user's names and terms, whose
/// spelling the model then follows.
pub fn whisper_prompt(language: &str, words: &[String]) -> Option<String> {
    let mut parts = vec![];
    if language.is_empty() || language == "en" {
        parts.push("Hey Darling.".to_string());
    }
    let words: Vec<&str> = words
        .iter()
        .map(|w| w.trim())
        .filter(|w| !w.is_empty())
        .take(PROMPT_WORDS)
        .collect();
    if !words.is_empty() {
        parts.push(format!("{}.", words.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The user's spelling of their own words: "kubernetes" becomes "Kubernetes" wherever it
/// stands as a whole word or phrase (Hex's own-words fix).
pub fn with_vocabulary(text: &str, words: &[String]) -> String {
    let mut out = text.to_string();
    for w in words
        .iter()
        .map(|w| w.trim())
        .filter(|w| w.chars().count() > 1)
    {
        let Ok(re) = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(w))) else {
            continue;
        };
        out = re.replace_all(&out, regex::NoExpand(w)).into_owned();
    }
    out
}

/// Removes DC offset and applies bounded soft-peak normalization so quiet built-in
/// laptop microphones (-45 to -58 dBFS) reach Whisper clearly without amplifying silence.
pub fn condition_audio(samples: &[i16]) -> Vec<i16> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mean = samples.iter().map(|&s| s as f64).sum::<f64>() / samples.len() as f64;
    let mut peak = 0.0f64;
    for &s in samples {
        let a = (s as f64 - mean).abs();
        if a > peak {
            peak = a;
        }
    }
    if peak < 60.0 {
        return samples.to_vec();
    }
    const TARGET_PEAK: f64 = 8_200.0; // ~ -12 dBFS
    const MAX_GAIN: f64 = 8.0; // ~ +18 dB
    let gain = if peak < TARGET_PEAK {
        (TARGET_PEAK / peak).min(MAX_GAIN)
    } else {
        1.0
    };
    samples
        .iter()
        .map(|&s| {
            ((s as f64 - mean) * gain)
                .round()
                .clamp(-32_768.0, 32_767.0) as i16
        })
        .collect()
}

/// Converts spoken formatting phrases ("new paragraph", "new line") into line breaks.
pub fn apply_spoken_formatting(text: &str) -> String {
    let mut out = text.to_string();
    for (pat, repl) in [
        (r"(?i)[,\.]?\s*\bnew paragraph\b[,\.]?\s*", "\n\n"),
        (r"(?i)[,\.]?\s*\bnew line\b[,\.]?\s*", "\n"),
    ] {
        if let Ok(re) = regex::Regex::new(pat) {
            out = re.replace_all(&out, repl).into_owned();
        }
    }
    out.trim().to_string()
}

/// Strips English filler words (`um`, `uh`, `erm`, `uhh`, `umm`) and tidies punctuation/case.
/// Non-English transcripts are returned unchanged.
pub fn strip_filler_words(text: &str, language: &str) -> String {
    if !language.is_empty() && !language.eq_ignore_ascii_case("en") {
        return text.to_string();
    }
    let Ok(re) = regex::Regex::new(r"(?i)\b(?:um+|uh+|erm)\b[,\s]*") else {
        return text.to_string();
    };
    let mut out = re.replace_all(text, "").into_owned();
    // Tidy any double spaces or stray space/comma artifacts.
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    for (bad, good) in [(" ,", ","), (" .", "."), (" ?", "?"), (" !", "!")] {
        out = out.replace(bad, good);
    }
    out = out.trim().trim_start_matches([',', ' ']).to_string();
    let mut chars = out.chars();
    if let Some(first) = chars.next()
        && first.is_ascii_lowercase()
    {
        out = format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
    }
    out
}

/// Applies longest-match, case-insensitive whole-phrase text replacements (snippets).
pub fn apply_replacements(text: &str, rules: &[(String, String)]) -> String {
    let mut sorted: Vec<(&str, &str)> = rules
        .iter()
        .map(|(k, v)| (k.trim(), v.as_str()))
        .filter(|(k, _)| !k.is_empty())
        .collect();
    sorted.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    let mut out = text.to_string();
    for (from, to) in sorted {
        let Ok(re) = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(from))) else {
            continue;
        };
        out = re.replace_all(&out, regex::NoExpand(to)).into_owned();
    }
    out
}

/// Post-processes dictation transcripts: filler cleanup, spoken formatting, and snippets.
pub fn format_dictation(
    text: &str,
    language: &str,
    replacements: &[(String, String)],
    strip_fillers: bool,
) -> String {
    let mut out = text.to_string();
    if strip_fillers {
        out = strip_filler_words(&out, language);
    }
    out = apply_spoken_formatting(&out);
    if !replacements.is_empty() {
        out = apply_replacements(&out, replacements);
    }
    out
}

/// Whisper heard silence and wrote the prompt's word list back: two or more of the user's
/// words and nothing else.
pub fn is_vocabulary_echo(text: &str, words: &[String]) -> bool {
    let norm = |t: &str| -> String {
        t.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut rest = format!(" {} ", norm(text));
    let mut found = 0;
    let mut known: Vec<String> = words
        .iter()
        .map(|w| norm(w))
        .filter(|w| !w.is_empty())
        .collect();
    // Longest first, so "New York" goes before "York".
    known.sort_by_key(|w| std::cmp::Reverse(w.len()));
    for w in &known {
        let needle = format!(" {w} ");
        while let Some(i) = rest.find(&needle) {
            rest.replace_range(i..i + needle.len(), " ");
            found += 1;
        }
    }
    found >= 2 && rest.trim().is_empty()
}

async fn transcribe_with(
    http: &reqwest::Client,
    ep: &crate::stt::Endpoint,
    audio: &[u8],
    language: &str,
    prompt: Option<&str>,
) -> Result<serde_json::Value> {
    let part = reqwest::multipart::Part::bytes(audio.to_vec())
        .file_name("speech.wav")
        .mime_str("audio/wav")?;
    let mut form = reqwest::multipart::Form::new()
        .text("model", ep.model.clone())
        .text("response_format", "verbose_json")
        .text("temperature", "0");
    if !language.is_empty() {
        form = form.text("language", language.to_string());
    }
    if let Some(p) = prompt {
        form = form.text("prompt", p.to_string());
    }
    let form = form.part("file", part);
    let mut req = http
        .post(ep.url())
        .multipart(form)
        // A local server on a CPU takes longer than Groq.
        .timeout(Duration::from_secs(if ep.local { 90 } else { 30 }));
    if let Some(key) = ep.key() {
        req = req.bearer_auth(key);
    }
    let res = req.send().await.context("request failed")?;
    if !res.status().is_success() {
        bail!(
            "HTTP {}: {}",
            res.status(),
            res.text()
                .await
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
    Ok(res.json().await?)
}

/// The transcript without segments Whisper itself marks as non-speech: a high
/// `no_speech_prob` with low confidence (Whisper's own silence rule), or a near-certain
/// one. Noise and room sound stop turning into "Thank you." requests.
pub fn speech_text(v: &serde_json::Value) -> String {
    let Some(segments) = v["segments"].as_array().filter(|s| !s.is_empty()) else {
        return v["text"].as_str().unwrap_or("").trim().to_string();
    };
    segments
        .iter()
        .filter(|seg| {
            let ns = seg["no_speech_prob"].as_f64().unwrap_or(0.0);
            let lp = seg["avg_logprob"].as_f64().unwrap_or(0.0);
            !(ns > 0.9 || (ns > 0.6 && lp < -1.0))
        })
        .filter_map(|seg| seg["text"].as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Removes a leading "Hey Darling" (and common mis-hearings) from a transcript.
pub fn strip_wake(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut cut = 0;
    for prefix in [
        "hey darling",
        "hi darling",
        "ok darling",
        "okay darling",
        "a darling",
        "hey, darling",
        "darling",
    ] {
        if lower.starts_with(prefix) {
            cut = prefix.len();
            break;
        }
    }
    let rest = text
        .get(cut..)
        .unwrap_or(text)
        .trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | ':' | '-')
        });
    let mut chars = rest.chars();
    match chars.next() {
        Some(f) if cut > 0 => f.to_uppercase().chain(chars).collect(),
        _ => rest.to_string(),
    }
}

/// A spoken answer to a yes/no question, e.g. an authorization Darling asked out loud.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// Approved; anything said after the approval ("…and text my wife") is the next request.
    Yes(Option<String>),
    No(Option<String>),
    Unclear,
}

const YES: &[&str] = &[
    "yes please",
    "yes",
    "yeah",
    "yep",
    "yup",
    "sure",
    "go ahead",
    "do it",
    "do that",
    "okay",
    "ok",
    "affirmative",
    "confirm",
    "confirmed",
    "approve",
    "approved",
    "absolutely",
    "of course",
    "alright",
    "all right",
    "please do",
    "proceed",
    "go for it",
    "correct",
];
const NO: &[&str] = &[
    "no thanks",
    "no",
    "nope",
    "nah",
    "don't",
    "do not",
    "cancel",
    "stop",
    "deny",
    "negative",
    "never mind",
    "nevermind",
    "abort",
    "hold on",
    "wait",
];

/// Reads a spoken yes/no. Leading words decide it; a request after the answer ("yes, and
/// open Spotify") is returned so it can run next.
pub fn parse_answer(text: &str) -> Answer {
    let norm: String = text
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = norm.split_whitespace().collect();
    let joined = words.join(" ");
    // Consume a run of answer words and filler: "yes yes do it please", "don't do that".
    let strip = |list: &[&str], filler: &[&str]| -> Option<String> {
        let mut rest = joined.as_str();
        let mut matched = false;
        loop {
            let starts = |w: &str| rest == w || rest.starts_with(&format!("{w} "));
            if let Some(w) = list.iter().find(|w| starts(w)) {
                matched = true;
                rest = rest[w.len()..].trim_start();
            } else if let Some(w) = filler.iter().find(|w| starts(w)) {
                rest = rest[w.len()..].trim_start();
            } else {
                break;
            }
        }
        if !matched {
            return None;
        }
        let rest = rest
            .trim_start_matches("and also ")
            .trim_start_matches("and then ")
            .trim_start_matches("and ")
            .trim_start_matches("also ")
            .trim_start_matches("then ")
            .trim();
        Some(rest.to_string())
    };
    const FILLER: &[&str] = &["please", "darling", "sir", "thanks", "thank you"];
    const NO_FILLER: &[&str] = &[
        "please",
        "darling",
        "sir",
        "thanks",
        "thank you",
        "do that",
        "do it",
        "that",
        "it",
    ];
    let follow = |rest: String| (rest.split_whitespace().count() >= 2).then_some(rest);
    if let Some(rest) = strip(NO, NO_FILLER) {
        return Answer::No(follow(rest));
    }
    if let Some(rest) = strip(YES, FILLER) {
        return Answer::Yes(follow(rest));
    }
    Answer::Unclear
}

/// Removes repeated Whisper prompt echoes (`"Hey Darling."`) from the edges of a transcript
/// (from hex-dev's `prompt_echo.rs`).
pub fn strip_prompt_echo(text: &str) -> String {
    const ECHOES: &[&str] = &[
        "hey darling",
        "hi darling",
        "ok darling",
        "okay darling",
        "a darling",
        "hey, darling",
    ];
    let mut s = text.trim();
    loop {
        let lower = s.to_lowercase();
        let mut changed = false;
        for e in ECHOES {
            if lower.starts_with(e) {
                let after = s.get(e.len()..).unwrap_or("");
                if after.is_empty() || after.starts_with(['.', '!', '?', ',', ':', ';', '-', ' ']) {
                    s = after.trim_start_matches(|c: char| {
                        c.is_whitespace() || matches!(c, '.' | '!' | '?' | ',' | ':' | ';')
                    });
                    changed = true;
                    break;
                }
            }
            if lower
                .trim_end_matches(['.', '!', '?', ',', ' '])
                .ends_with(e)
            {
                let trimmed = s.trim_end_matches(['.', '!', '?', ',', ' ']);
                let cut = trimmed.len().saturating_sub(e.len());
                if cut == 0 || trimmed[..cut].ends_with(['.', '!', '?', ',', ';', '\n', ' ']) {
                    s = trimmed[..cut].trim_end_matches(|c: char| {
                        c.is_whitespace() || matches!(c, ',' | ';' | '-' | '\n')
                    });
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(f) if s != text.trim() => f.to_uppercase().chain(chars).collect(),
        _ => s.to_string(),
    }
}

/// Removes trailing subtitle-credit hallucinations Whisper appends on quiet clip endings
/// across English, French, German, Turkish, Russian, and Chinese, leaving mid-sentence
/// mentions intact (from hex-dev's `subtitle_credits.rs`).
pub fn strip_trailing_credits(text: &str) -> String {
    const CREDITS: &[&str] = &[
        "thanks for watching",
        "thank you for watching",
        "please subscribe",
        "like and subscribe",
        "subtitles by",
        "transcribed by",
        "amara.org",
        "sous-titrage",
        "sous-titres réalisés par",
        "sous-titres par",
        "untertitel",
        "izlediğiniz için teşekkür ederim",
        "altyazı m.k.",
        "altyazı m.",
        "продолжение следует",
        "субтитры сделал dimatorzok",
        "субтитры делал dimatorzok",
        "субтитры создавались сообществом amara.org",
        "редактор субтитров",
        "谢谢观看",
        "謝謝觀看",
        "感谢观看",
        "感謝觀看",
        "谢谢大家收看",
        "謝謝大家收看",
        "感谢收看",
        "感謝收看",
        "字幕由 amara.org",
    ];
    let s = text.trim();
    if s.is_empty() {
        return String::new();
    }
    // Inspect the last clause/sentence only.
    let mut cut = 0usize;
    for (i, c) in s.char_indices() {
        if matches!(c, '.' | '!' | '?' | '\n' | '。' | '！' | '？') && i + c.len_utf8() < s.len()
        {
            let tail = s[i + c.len_utf8()..].trim();
            if !tail.is_empty() {
                cut = i + c.len_utf8();
            }
        }
    }
    // Normalize Turkish dotted capital İ (`i\u{307}` after lowercasing) -> `i`.
    let tail_clean = s[cut..]
        .trim()
        .trim_matches(|c: char| {
            c.is_whitespace()
                || matches!(c, '.' | '!' | '?' | ',' | '…' | '。' | '！' | '？' | '，')
        })
        .to_lowercase()
        .replace('\u{307}', "");
    let is_credit = CREDITS.iter().any(|p| tail_clean.starts_with(p))
        || (tail_clean.contains("amara.org") && tail_clean.split_whitespace().count() <= 8);
    if is_credit {
        if cut == 0 {
            return String::new();
        }
        return s[..cut].trim().to_string();
    }
    s.to_string()
}

fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
    )
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}')
}

fn is_fullwidth_punct(c: char) -> bool {
    matches!(
        c,
        '，' | '。' | '！' | '？' | '；' | '：' | '、' | '（' | '）' | '「' | '」' | '『' | '』'
    )
}

fn is_cjk_spaceless(c: char) -> bool {
    is_han(c) || is_kana(c)
}

/// Removes spurious spaces inserted between Han/kana characters (and around full-width
/// punctuation) and widens ASCII sentence punctuation after Han when no kana is present.
/// Preserves spaces around Latin/numbers and leaves Korean Hangul untouched (from hex-dev's
/// `cjk_spacing.rs`).
pub fn tidy_cjk_spacing(text: &str) -> String {
    if !text.chars().any(is_cjk_spaceless) {
        return text.to_string();
    }
    let widen = !text.chars().any(is_kana);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            let end = chars[i..]
                .iter()
                .position(|c| !c.is_whitespace())
                .map_or(chars.len(), |off| i + off);
            let before = out.chars().next_back();
            let after = chars.get(end).copied();
            let after_next = chars.get(end + 1).copied();
            let drop_ws = match (before, after) {
                (Some(b), Some(a)) => {
                    let punct_gap = is_cjk_spaceless(b)
                        && (matches!(a, ',' | '?' | '!' | ';' | ':')
                            || (a == '.' && after_next.is_none_or(char::is_whitespace)));
                    (is_cjk_spaceless(b) && is_cjk_spaceless(a))
                        || (is_fullwidth_punct(b) && is_cjk_spaceless(a))
                        || (is_cjk_spaceless(b) && is_fullwidth_punct(a))
                        || (is_fullwidth_punct(b) && is_fullwidth_punct(a))
                        || punct_gap
                }
                _ => false,
            };
            if !drop_ws {
                out.extend(&chars[i..end]);
            }
            i = end;
            continue;
        }
        let after_han = out.chars().next_back().is_some_and(is_han);
        let next = chars.get(i + 1).copied();
        let joined = ch == '.' && next.is_some_and(|n| !n.is_whitespace());
        let widened = if widen && after_han && !joined {
            match ch {
                ',' => Some('，'),
                '?' => Some('？'),
                '!' => Some('！'),
                ';' => Some('；'),
                ':' => Some('：'),
                '.' => Some('。'),
                _ => None,
            }
        } else {
            None
        };
        out.push(widened.unwrap_or(ch));
        i += 1;
    }
    out
}

/// Whisper's well-known outputs for silence or noise.
pub fn is_hallucination(t: &str) -> bool {
    let n: String = t
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect();
    let n = n.trim();
    n.is_empty()
        || matches!(
            n,
            "you"
                | "thank you"
                | "thanks for watching"
                | "thank you for watching"
                | "bye"
                | "so"
                | "uh"
                | "um"
                | "hmm"
        )
}

// ---------------------------------------------------------------- speech

/// Splits streamed text into speakable sentences as soon as each one completes.
/// Currently unused by the app path: replies are spoken in a single request
/// (free-tier quota — see src-tauri `run_ask`). Kept tested for a future
/// streaming mode.
/// The first chunk is cut as early as possible (fast first audio); later chunks are
/// grouped to ~90+ characters so the voice service gets fewer, larger requests.
#[derive(Default)]
pub struct Sentences {
    buf: String,
    emitted: usize,
}

impl Sentences {
    pub fn push(&mut self, text: &str) -> Vec<String> {
        self.buf.push_str(text);
        let mut out = vec![];
        loop {
            let chars: Vec<(usize, char)> = self.buf.char_indices().collect();
            let mut cut = None;
            for (i, &(pos, c)) in chars.iter().enumerate() {
                let next = chars.get(i + 1).map(|x| x.1);
                let ends = c == '\n'
                    || (matches!(c, '.' | '!' | '?' | ';' | ':')
                        && next.is_some_and(char::is_whitespace));
                // Avoid splitting "e.g. " / "3.5 " / very short fragments.
                let min = if self.emitted == 0 { 24 } else { 90 };
                if ends && pos >= min {
                    let prev = self.buf[..pos].split_whitespace().last().unwrap_or("");
                    if c == '.'
                        && (prev.len() <= 2 && prev.chars().all(char::is_alphabetic)
                            || prev.contains('.'))
                    {
                        continue;
                    }
                    cut = Some(pos + c.len_utf8());
                    break;
                }
            }
            let Some(cut) = cut else { break };
            let sentence: String = self.buf.drain(..cut).collect();
            let clean = speakable(&sentence);
            if !clean.is_empty() {
                self.emitted += 1;
                out.push(clean);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Option<String> {
        let rest = speakable(&std::mem::take(&mut self.buf));
        (!rest.is_empty()).then_some(rest)
    }
}

/// Strips markdown and URLs so the voice never reads syntax aloud.
pub fn speakable(s: &str) -> String {
    let no_urls: Vec<&str> = s
        .split_whitespace()
        .filter(|w| !w.starts_with("http://") && !w.starts_with("https://"))
        .collect();
    let t = no_urls.join(" ");
    let t: String = t
        .chars()
        .filter(|c| !matches!(c, '*' | '#' | '`' | '_' | '|' | '>'))
        .collect();
    t.trim()
        .trim_start_matches(['-', '•', ' '])
        .trim()
        .to_string()
}

struct Item {
    generation: u64,
    text: String,
    system_voice: &'static str,
    audio: Option<JoinHandle<Option<Vec<u8>>>>,
}

pub struct Speaker {
    /// Runtime captured at construction, so `say`/`stop` work from any thread (e.g. the UI main thread).
    rt: tokio::runtime::Handle,
    tx: mpsc::UnboundedSender<Item>,
    generation: Arc<AtomicU64>,
    current: Arc<tokio::sync::Mutex<Option<Child>>>,
    mode: Arc<Mutex<TtsMode>>,
    voice: Arc<Mutex<Voice>>,
    /// Caps concurrent synthesis requests (free voice tiers rate-limit bursts).
    limit: Arc<tokio::sync::Semaphore>,
    tts: Arc<crate::tts::Tts>,
    /// Items queued or playing; narration only speaks into silence.
    pending: Arc<std::sync::atomic::AtomicUsize>,
    /// What was said lately, to tell the user's words from Darling's own echo.
    said: Arc<Mutex<Vec<(String, std::time::Instant)>>>,
}

/// How long after speaking a transcript can still be Darling's own voice coming back.
const ECHO_WINDOW: Duration = Duration::from_secs(20);

fn speech_words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// True when `heard` is Darling's own `spoken` words picked up by the mic: at least four
/// words, 80% of them in the same order in what was said (isair/jarvis's echo detection).
/// Short answers ("yes", "open it") are never treated as echo.
pub fn is_echo(heard: &str, spoken: &str) -> bool {
    let h = speech_words(heard);
    let s = speech_words(spoken);
    if h.len() < 4 || s.is_empty() {
        return false;
    }
    // Longest common subsequence of words.
    let mut prev = vec![0usize; s.len() + 1];
    for hw in &h {
        let mut cur = vec![0usize; s.len() + 1];
        for (j, sw) in s.iter().enumerate() {
            cur[j + 1] = if hw == sw {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        prev = cur;
    }
    prev[s.len()] * 10 >= h.len() * 8
}

impl Speaker {
    /// `on_speaking` is called with true when audio starts and false when the queue drains.
    /// Must be called inside a Tokio runtime.
    /// `on_notice` receives one-off user-facing messages (e.g. a voice's daily quota ran out).
    pub fn new(
        cfg: &Config,
        http: reqwest::Client,
        on_speaking: impl Fn(bool) + Send + Sync + 'static,
        on_notice: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        let tts = Arc::new(crate::tts::Tts::new(
            http,
            cfg.openrouter_key.clone(),
            cfg.tts_model.clone(),
            cfg.gemini_key.clone(),
            cfg.gemini_tts_model.clone(),
            crate::tts::find_piper(&cfg.data_dir),
            Arc::new(on_notice),
        ));
        let rt = tokio::runtime::Handle::current();
        let (tx, mut rx) = mpsc::unbounded_channel::<Item>();
        let generation = Arc::new(AtomicU64::new(0));
        let current: Arc<tokio::sync::Mutex<Option<Child>>> = Arc::default();
        let pending = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (g, cur, pend) = (generation.clone(), current.clone(), pending.clone());
        rt.spawn(async move {
            let mut speaking = false;
            while let Some(item) = rx.recv().await {
                // Decrements however this item ends (skipped, failed or played).
                struct Done<'a>(&'a std::sync::atomic::AtomicUsize);
                impl Drop for Done<'_> {
                    fn drop(&mut self) {
                        let _ = self
                            .0
                            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
                    }
                }
                let _done = Done(&pend);
                if item.generation != g.load(Ordering::SeqCst) {
                    continue;
                }
                let audio = match item.audio {
                    Some(h) => h.await.ok().flatten(),
                    None => None,
                };
                if item.generation != g.load(Ordering::SeqCst) {
                    continue;
                }
                if !speaking {
                    speaking = true;
                    on_speaking(true);
                }
                let child = match &audio {
                    Some(_) => Command::new("ffplay")
                        .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-i", "-"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn(),
                    #[cfg(windows)]
                    None => Command::new("powershell")
                        .args([
                            "-NoProfile",
                            "-EncodedCommand",
                            &crate::win::encode_command(&crate::win::say_script(
                                &item.text,
                                item.system_voice == "male1",
                            )),
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn(),
                    #[cfg(target_os = "macos")]
                    None => Command::new("say")
                        .args(crate::mac::say_args(
                            &item.text,
                            item.system_voice == "male1",
                        ))
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn(),
                    #[cfg(not(any(windows, target_os = "macos")))]
                    None => Command::new("spd-say")
                        .args(["-w", "-r", "5", "-t", item.system_voice, &item.text])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn(),
                };
                if let Ok(mut child) = child {
                    let stdin = child.stdin.take();
                    *cur.lock().await = Some(child);
                    if let (Some(bytes), Some(mut pipe)) = (audio, stdin) {
                        let _ = pipe.write_all(&bytes).await;
                        drop(pipe);
                    }
                    // Wait without holding the lock, so stop() can kill it.
                    loop {
                        let mut guard = cur.lock().await;
                        match guard.as_mut() {
                            Some(c) => match c.try_wait() {
                                Ok(Some(_)) | Err(_) => {
                                    *guard = None;
                                    break;
                                }
                                Ok(None) => {}
                            },
                            None => break,
                        }
                        drop(guard);
                        tokio::time::sleep(Duration::from_millis(30)).await;
                    }
                }
                if rx.is_empty() && speaking {
                    speaking = false;
                    on_speaking(false);
                }
            }
        });
        Speaker {
            rt,
            tx,
            generation,
            current,
            mode: Arc::new(Mutex::new(cfg.tts_mode)),
            voice: Arc::new(Mutex::new(cfg.prefs().voice)),
            limit: Arc::new(tokio::sync::Semaphore::new(2)),
            tts,
            pending,
            said: Arc::default(),
        }
    }

    /// Whether a transcript is just Darling's own recent speech coming back through the mic.
    pub fn echoes(&self, heard: &str) -> bool {
        let said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        said.iter()
            .any(|(text, at)| at.elapsed() < ECHO_WINDOW && is_echo(heard, text))
    }

    /// True while anything is queued or playing.
    pub fn busy(&self) -> bool {
        self.pending.load(Ordering::SeqCst) > 0
    }

    /// Says a short progress phrase ("Listing files in Desktop") if Darling is silent right
    /// now; otherwise drops it. Uses the free voices only (never Fish Audio's daily quota).
    pub fn narrate(&self, text: &str) {
        let mode = self.mode();
        let text = crate::tts::strip_tags(&speakable(text));
        if mode == TtsMode::Off || text.is_empty() || self.busy() {
            return;
        }
        let audio = (mode == TtsMode::Cloud).then(|| {
            let (tts, text, voice) = (self.tts.clone(), text.clone(), self.voice());
            self.rt
                .spawn(async move { tts.synthesize_light(&text, voice).await.map(|a| a.bytes) })
        });
        self.send(text, audio);
    }

    fn send(&self, text: String, audio: Option<JoinHandle<Option<Vec<u8>>>>) {
        {
            let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
            said.retain(|(_, at)| at.elapsed() < ECHO_WINDOW);
            said.push((text.clone(), std::time::Instant::now()));
        }
        let system_voice = if self.voice() == Voice::Male {
            "male1"
        } else {
            "female1"
        };
        self.pending.fetch_add(1, Ordering::SeqCst);
        if self
            .tx
            .send(Item {
                generation: self.generation.load(Ordering::SeqCst),
                text,
                system_voice,
                audio,
            })
            .is_err()
        {
            self.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn mode(&self) -> TtsMode {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_mode(&self, m: TtsMode) {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner()) = m;
        if m == TtsMode::Off {
            self.stop();
        }
    }

    pub fn voice(&self) -> Voice {
        *self.voice.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_voice(&self, v: Voice) {
        *self.voice.lock().unwrap_or_else(|e| e.into_inner()) = v;
    }

    /// Engines this install can speak with, best first.
    pub fn engines(&self) -> Vec<crate::tts::Engine> {
        self.tts.engines()
    }

    /// Queues text to speak. Synthesis starts immediately so it overlaps with playback. The
    /// engine chain (Fish → Edge → Gemini → Piper) picks the best voice available right now;
    /// the system voice speaks only if every engine failed.
    pub fn say(&self, text: &str) {
        let mode = self.mode();
        let text = speakable(text);
        if mode == TtsMode::Off || crate::tts::strip_tags(&text).is_empty() {
            return;
        }
        let audio = (mode == TtsMode::Cloud).then(|| {
            let (tts, text, voice, limit) = (
                self.tts.clone(),
                text.clone(),
                self.voice(),
                self.limit.clone(),
            );
            self.rt.spawn(async move {
                let _permit = limit.acquire_owned().await.ok()?;
                tts.synthesize(&text, voice).await.map(|a| a.bytes)
            })
        });
        self.send(crate::tts::strip_tags(&text), audio);
    }

    /// Stops speech immediately and drops everything queued.
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let cur = self.current.clone();
        self.rt.spawn(async move {
            if let Some(mut c) = cur.lock().await.take() {
                let _ = c.start_kill();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_segments_whisper_marks_as_silence() {
        let v = serde_json::json!({"text": "Open Firefox. Thank you.", "segments": [
            {"text": " Open Firefox.", "no_speech_prob": 0.02, "avg_logprob": -0.2},
            {"text": " Thank you.", "no_speech_prob": 0.75, "avg_logprob": -1.3}
        ]});
        assert_eq!(speech_text(&v), "Open Firefox.");
        let silence = serde_json::json!({"text": "you", "segments": [{"text": "you", "no_speech_prob": 0.95, "avg_logprob": -0.4}]});
        assert_eq!(speech_text(&silence), "");
        assert_eq!(speech_text(&serde_json::json!({"text": " hi "})), "hi");
        let dead = Captured {
            samples: vec![0; RATE as usize * 2],
            heard_speech: false,
            peak: 0.0,
        };
        assert!(dead.mic_silent());
        let live = Captured {
            samples: vec![300; RATE as usize * 2],
            heard_speech: false,
            peak: 300.0,
        };
        assert!(!live.mic_silent());
    }

    #[test]
    fn lists_only_capture_devices_and_picks_exact_first() {
        let dump = r#"[
            {"info":{"props":{"media.class":"Audio/Sink","node.name":"alsa_output.speakers","node.description":"Speakers"}}},
            {"info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.usb-Blue_Yeti","node.description":"Yeti Stereo Microphone"}}},
            {"info":{"props":{"media.class":"Audio/Source","node.name":"alsa_input.pci-analog","node.description":"Built-in Audio Analog Stereo"}}},
            {"info":{"props":{"media.class":"Stream/Input/Audio","node.name":"zoom"}}}
        ]"#;
        let mics = parse_pw_dump(dump);
        assert_eq!(mics.len(), 2);
        assert_eq!(
            pick_mic(&mics, "Yeti Stereo Microphone").unwrap().id,
            "alsa_input.usb-Blue_Yeti"
        );
        assert_eq!(
            pick_mic(&mics, "built-in").unwrap().id,
            "alsa_input.pci-analog"
        );
        assert!(
            pick_mic(&mics, "AirPods").is_none(),
            "a missing mic is reported, not swapped"
        );
        assert!(pick_mic(&mics, "").is_none());
    }

    #[test]
    fn splits_sentences_incrementally() {
        let mut s = Sentences::default();
        assert!(s.push("Good evening, sir. The").is_empty()); // first sentence < 24 chars stays buffered
        let out = s.push(" weather in London is 14 degrees. Shall I");
        assert_eq!(
            out,
            vec!["Good evening, sir. The weather in London is 14 degrees."]
        );
        assert_eq!(s.push(" continue?").len(), 0);
        assert_eq!(s.finish().as_deref(), Some("Shall I continue?"));
    }

    #[test]
    fn does_not_split_abbreviations_or_decimals() {
        let mut s = Sentences::default();
        let out = s.push("Your CPU is at 3.5 GHz, e.g. quite fast for a laptop. Next ");
        assert_eq!(
            out,
            vec!["Your CPU is at 3.5 GHz, e.g. quite fast for a laptop."]
        );
    }

    #[test]
    fn echo_is_long_and_in_order_but_answers_are_not() {
        let said = "Done. I opened Firefox and set the volume to forty percent. Shall I also open your email?";
        assert!(is_echo("shall I also open your email", said));
        assert!(is_echo("the volume to forty percent shall", said));
        assert!(!is_echo("yes open it", said)); // short answers always pass
        assert!(!is_echo("open my email please", said));
        assert!(!is_echo("no close firefox and mute the volume", said));
        assert!(!is_echo("shall I also open your email", ""));
    }

    #[test]
    fn speakable_strips_markdown_and_urls() {
        assert_eq!(
            speakable("**Done** — see https://x.com `now`"),
            "Done — see now"
        );
        assert_eq!(speakable("- item"), "item");
    }

    #[test]
    fn wav_header() {
        let w = wav(&[0, 1, -1]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes([w[40], w[41], w[42], w[43]]), 6);
    }

    #[test]
    fn vad_detects_speech_then_silence() {
        let mut v = Vad::default();
        for _ in 0..20 {
            v.push(300.0);
        }
        for _ in 0..80 {
            v.push(4000.0);
        }
        assert!(v.heard_speech);
        let mut ended_at = None;
        for i in 1..=200 {
            if matches!(v.push(300.0).1, VadState::EndOfSpeech) {
                ended_at = Some(i);
                break;
            }
        }
        assert_eq!(
            ended_at,
            Some(Vad::END_FRAMES),
            "ends after 1.5 s of silence"
        );
    }

    #[test]
    fn vad_survives_a_thinking_pause() {
        let mut v = Vad::default();
        for _ in 0..20 {
            v.push(300.0);
        }
        for _ in 0..30 {
            v.push(4000.0); // "Hey Darling, open…"
        }
        for _ in 0..90 {
            // a 1.8 s pause while thinking — a short utterance gets the longer window
            assert!(matches!(v.push(300.0).1, VadState::Continue));
        }
        for _ in 0..40 {
            v.push(4000.0); // "…the downloads folder"
        }
        assert!(matches!(v.push(300.0).1, VadState::Continue));
    }

    #[test]
    fn vad_keeps_soft_trailing_speech() {
        let mut v = Vad::default();
        for _ in 0..20 {
            v.push(300.0);
        }
        for _ in 0..40 {
            v.push(4000.0);
        }
        // Softer syllables (2x floor) would not *start* speech but must continue it.
        for _ in 0..200 {
            assert!(matches!(v.push(650.0).1, VadState::Continue));
        }
    }

    #[test]
    fn vad_floor_ignores_speech_level() {
        let mut v = Vad::default();
        for _ in 0..20 {
            v.push(300.0);
        }
        for _ in 0..300 {
            v.push(4000.0);
        }
        assert!(v.floor_db < -38.0, "floor drifted to {} dBFS", v.floor_db);
    }

    #[test]
    fn vad_detects_quiet_laptop_mic() {
        // -72 dBFS noise floor (~8.2 RMS), -54 dBFS speech (~65.4 RMS): old +350 RMS missed it.
        let mut v = Vad::default();
        for _ in 0..20 {
            v.push(8.2);
        }
        for _ in 0..20 {
            v.push(65.4);
        }
        assert!(v.heard_speech, "quiet laptop mic speech should trigger VAD");
    }

    #[test]
    fn trims_leading_and_trailing_silence() {
        let mut samples = vec![0i16; FRAME * 50]; // 1 s silence
        for i in 0..(FRAME * 20) {
            samples.push(((i as f32 * 0.25).sin() * 4000.0) as i16);
        }
        samples.extend(vec![0i16; FRAME * 50]); // 1 s silence
        let trimmed = trim_silence(&samples);
        assert!(trimmed.len() < samples.len());
        assert!(trimmed.len() >= FRAME * 20);
        assert!(trimmed.len() <= FRAME * 35);
    }

    #[test]
    fn the_vocabulary_guides_spelling_and_is_never_heard_as_speech() {
        let words: Vec<String> = ["Ngozi", "Kubernetes", "Node.js", "New York"]
            .iter()
            .map(|w| w.to_string())
            .collect();
        assert_eq!(
            whisper_prompt("", &words).unwrap(),
            "Hey Darling. Ngozi, Kubernetes, Node.js, New York."
        );
        // Another language: only the words (the wake-word sentence is English).
        assert_eq!(whisper_prompt("fr", &words[..1]).unwrap(), "Ngozi.");
        assert_eq!(whisper_prompt("fr", &[]), None);
        assert_eq!(whisper_prompt("en", &[]).unwrap(), "Hey Darling.");
        assert_eq!(
            with_vocabulary(
                "email ngozi about the kubernetes and node.js work in new york",
                &words
            ),
            "email Ngozi about the Kubernetes and Node.js work in New York"
        );
        // Only whole words: "ngozis" is left alone.
        assert_eq!(with_vocabulary("ngozis", &words), "ngozis");
        assert!(is_vocabulary_echo(
            "Ngozi, Kubernetes, Node.js, New York.",
            &words
        ));
        assert!(is_vocabulary_echo("kubernetes. new york", &words));
        assert!(!is_vocabulary_echo("Kubernetes.", &words));
        assert!(!is_vocabulary_echo("Call Ngozi in New York", &words));
        assert!(!is_vocabulary_echo("", &words));
    }

    #[test]
    fn strips_prompt_echoes_and_trailing_credits() {
        assert_eq!(
            strip_prompt_echo("Hey Darling. Hey Darling. What time is it?"),
            "What time is it?"
        );
        assert_eq!(
            strip_prompt_echo("Open Firefox. Hey Darling."),
            "Open Firefox."
        );
        assert_eq!(
            strip_trailing_credits("Open Firefox. Thanks for watching!"),
            "Open Firefox."
        );
        assert_eq!(
            strip_trailing_credits("Check subtitles by opening settings."),
            "Check subtitles by opening settings.",
            "mid-sentence words stay intact"
        );
        assert_eq!(strip_trailing_credits("Thank you for watching."), "");
        assert_eq!(
            strip_trailing_credits("Bonjour. Sous-titrage Société Radio-Canada"),
            "Bonjour."
        );
        assert_eq!(
            strip_trailing_credits("Merhaba. İzlediğiniz için teşekkür ederim."),
            "Merhaba."
        );
        assert_eq!(
            strip_trailing_credits("Привет. Продолжение следует."),
            "Привет."
        );
        assert_eq!(strip_trailing_credits("你好。谢谢观看。"), "你好。");
        assert_eq!(
            strip_trailing_credits("他说谢谢观看然后走了。"),
            "他说谢谢观看然后走了。"
        );
    }

    #[test]
    fn tidies_cjk_spacing_without_touching_korean_or_latin_gaps() {
        assert_eq!(
            tidy_cjk_spacing("今 天 天 气 真 好 , 你 好 !"),
            "今天天气真好，你好！"
        );
        assert_eq!(
            tidy_cjk_spacing("使 用 Rust 开 发 应 用 ."),
            "使用 Rust 开发应用。"
        );
        // Kana present: keep half-width punctuation, still remove kana/Han gaps.
        assert_eq!(tidy_cjk_spacing("今 日 は 晴 れ ,"), "今日は晴れ,");
        // Korean writes spaces between words and is untouched.
        assert_eq!(
            tidy_cjk_spacing("안녕 하세요 반갑습니다"),
            "안녕 하세요 반갑습니다"
        );
        assert_eq!(tidy_cjk_spacing("hello world"), "hello world");
    }

    #[test]
    fn spoken_answers() {
        assert_eq!(parse_answer("Yes."), Answer::Yes(None));
        assert_eq!(parse_answer("Yeah, go ahead please."), Answer::Yes(None));
        assert_eq!(parse_answer("No."), Answer::No(None));
        assert_eq!(parse_answer("Don't do that."), Answer::No(None));
        assert_eq!(
            parse_answer("Yes do that, and text my wife I'd be home soon."),
            Answer::Yes(Some("text my wife i'd be home soon".into()))
        );
        assert_eq!(
            parse_answer("No, open Spotify instead"),
            Answer::No(Some("open spotify instead".into()))
        );
        assert_eq!(parse_answer("What is the weather like?"), Answer::Unclear);
        assert_eq!(
            parse_answer("Nobody asked"),
            Answer::Unclear,
            "\"no\" must be a whole word"
        );
        assert_eq!(parse_answer("okay sir"), Answer::Yes(None));
    }

    #[test]
    fn follow_up_window_closes_on_silence() {
        let mut v = Vad::follow_up(2.0);
        let mut closed = None;
        for i in 1..=500 {
            if matches!(v.push(300.0).1, VadState::NoSpeech) {
                closed = Some(i);
                break;
            }
        }
        assert_eq!(closed, Some(Vad::CALIBRATE + 100));
    }

    #[test]
    fn strips_wake_phrase() {
        assert_eq!(strip_wake("Hey Darling, open Firefox."), "Open Firefox.");
        assert_eq!(strip_wake("Darling what's the time"), "What's the time");
        assert_eq!(
            strip_wake("Open the darling folder"),
            "Open the darling folder"
        );
        assert_eq!(strip_wake("Hey darling."), "");
    }

    #[test]
    fn hallucinations() {
        assert!(is_hallucination("Thank you."));
        assert!(is_hallucination(""));
        assert!(!is_hallucination("Open Firefox"));
    }

    #[test]
    fn conditions_quiet_audio_and_skips_silence() {
        let silent = vec![10i16; 200];
        assert_eq!(condition_audio(&silent), silent);

        // Quiet signal (~1000 peak + 200 DC offset) gets DC removed and boosted toward ~8200.
        let quiet: Vec<i16> = (0..200)
            .map(|i| if i % 2 == 0 { 1200 } else { -800 })
            .collect();
        let out = condition_audio(&quiet);
        let peak = out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        assert!((7_900..=8_500).contains(&peak), "peak={peak}");
        let mean = out.iter().map(|&s| s as f64).sum::<f64>() / out.len() as f64;
        assert!(mean.abs() < 2.0, "mean={mean}");
    }

    #[test]
    fn formats_dictation_fillers_breaks_and_replacements() {
        assert_eq!(
            strip_filler_words("um, so uh we should, erm, ship it.", "en"),
            "So we should, ship it."
        );
        assert_eq!(strip_filler_words("um bonjour", "fr"), "um bonjour");
        assert_eq!(
            apply_spoken_formatting("Hello there new line second line new paragraph next block"),
            "Hello there\nsecond line\n\nnext block"
        );
        let rules = vec![
            ("my email".into(), "alex@example.com".into()),
            ("my email work".into(), "alex@work.example".into()),
        ];
        assert_eq!(
            apply_replacements("Send to My Email Work or my email.", &rules),
            "Send to alex@work.example or alex@example.com."
        );
        assert_eq!(
            format_dictation("uh send to my email new line thanks", "en", &rules, true),
            "Send to alex@example.com\nthanks"
        );
    }
}
