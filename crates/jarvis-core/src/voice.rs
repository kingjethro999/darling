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

/// Adaptive voice-activity detector working on 20 ms frames.
pub struct Vad {
    floor: f32,
    frames: usize,
    speech_run: usize,
    silence_run: usize,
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
            floor: 0.0,
            frames: 0,
            speech_run: 0,
            silence_run: 0,
            heard_speech: false,
        }
    }
}

impl Vad {
    const CALIBRATE: usize = 12; // 240 ms
    const START_FRAMES: usize = 4; // 80 ms of speech to start
    const END_FRAMES: usize = 45; // 900 ms of silence to stop
    const NO_SPEECH_FRAMES: usize = 400; // 8 s

    /// A detector that already knows the background level (e.g. measured by the wake-word
    /// listener), so it can start mid-speech without calibrating on the user's voice.
    pub fn with_floor(floor: f32) -> Self {
        Vad {
            floor,
            frames: Self::CALIBRATE,
            ..Vad::default()
        }
    }

    /// Returns (level 0..1 for the HUD, state).
    pub fn push(&mut self, rms: f32) -> (f32, VadState) {
        self.frames += 1;
        if self.frames <= Self::CALIBRATE {
            self.floor = if self.frames == 1 {
                rms
            } else {
                self.floor * 0.7 + rms * 0.3
            };
            return (0.0, VadState::Continue);
        }
        let floor = self.floor.max(80.0);
        let speaking = rms > floor * 1.9 && rms > floor + 350.0;
        if speaking {
            self.speech_run += 1;
            self.silence_run = 0;
            if self.speech_run >= Self::START_FRAMES {
                self.heard_speech = true;
            }
        } else {
            self.speech_run = 0;
            self.silence_run += 1;
            // Track slow changes in background noise only while not speaking.
            self.floor = self.floor * 0.97 + rms * 0.03;
        }
        let level = ((rms / floor - 1.0) / 5.0).clamp(0.0, 1.0);
        let state = if self.heard_speech && self.silence_run >= Self::END_FRAMES {
            VadState::EndOfSpeech
        } else if !self.heard_speech && self.frames >= Self::NO_SPEECH_FRAMES {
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

/// Live 16 kHz mono microphone stream from PipeWire, read in 20 ms frames.
pub struct Mic {
    child: Child,
    out: tokio::process::ChildStdout,
    pending: Vec<u8>,
    buf: Vec<u8>,
}

impl Mic {
    pub fn open() -> Result<Mic> {
        let mut child = Command::new("pw-record")
            .args([
                "--rate",
                &RATE.to_string(),
                "--channels",
                "1",
                "--format",
                "s16",
                "--media-role",
                "Communication",
                "-",
            ])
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
}

/// Captures one utterance from an open mic: until `stop` fires, speech ends (if `auto_stop`),
/// or 30 s pass. `prefix` is audio already heard (e.g. the wake word and what followed it).
/// `on_level` receives a 0..1 level every 20 ms.
pub async fn capture(
    mic: &mut Mic,
    mut stop: oneshot::Receiver<()>,
    mut vad: Vad,
    prefix: Vec<i16>,
    auto_stop: bool,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    let mut samples = prefix;
    samples.reserve(RATE as usize * 10);
    let max = RATE as usize * 30;
    loop {
        let frame = tokio::select! {
            _ = &mut stop => break,
            f = mic.frame() => f?,
        };
        let Some(frame) = frame else { break };
        let (level, state) = vad.push(frame_rms(&frame));
        on_level(level);
        samples.extend_from_slice(&frame);
        if (auto_stop && !matches!(state, VadState::Continue)) || samples.len() >= max {
            break;
        }
    }
    Ok(Captured {
        samples,
        heard_speech: vad.heard_speech,
    })
}

/// Opens the mic and captures one utterance (push-to-talk).
pub async fn record(
    stop: oneshot::Receiver<()>,
    auto_stop: bool,
    on_level: impl Fn(f32) + Send,
) -> Result<Captured> {
    let mut mic = Mic::open()?;
    let cap = capture(&mut mic, stop, Vad::default(), vec![], auto_stop, on_level).await;
    mic.close().await;
    cap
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

/// Whisper (Groq) transcription. Returns an empty string for silence/hallucinations.
pub async fn transcribe(http: &reqwest::Client, cfg: &Config, cap: &Captured) -> Result<String> {
    let Some(key) = &cfg.groq_key else {
        bail!("Voice input needs GROQ_API_KEY for transcription.")
    };
    if cap.samples.len() < RATE as usize / 3 {
        return Ok(String::new());
    }
    let part = reqwest::multipart::Part::bytes(wav(&cap.samples))
        .file_name("speech.wav")
        .mime_str("audio/wav")?;
    let form = reqwest::multipart::Form::new()
        .text("model", cfg.transcription_model.clone())
        .text("response_format", "json")
        .text("temperature", "0")
        .text("prompt", "Hey Darling.")
        .part("file", part);
    let res = http
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(key)
        .multipart(form)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("transcription request failed")?;
    if !res.status().is_success() {
        bail!(
            "transcription HTTP {}: {}",
            res.status(),
            res.text()
                .await
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
    let v: serde_json::Value = res.json().await?;
    let text = v["text"].as_str().unwrap_or("").trim().to_string();
    let text = strip_wake(&text);
    Ok(if is_hallucination(&text) {
        String::new()
    } else {
        text
    })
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
        .filter(|c| !matches!(c, '*' | '#' | '`' | '_' | '|' | '>' | '[' | ']'))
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
    /// Caps concurrent voice requests (the free TTS tier rate-limits bursts).
    limit: Arc<tokio::sync::Semaphore>,
    /// Set when the cloud voice hit its daily quota: (until, notice already shown).
    cloud_blocked: Arc<Mutex<Option<std::time::SystemTime>>>,
    on_notice: Arc<dyn Fn(String) + Send + Sync>,
    http: reqwest::Client,
    key: Option<String>,
    model: String,
}

impl Speaker {
    /// `on_speaking` is called with true when audio starts and false when the queue drains.
    /// Must be called inside a Tokio runtime.
    /// `on_notice` receives one-off user-facing messages (e.g. the cloud voice quota ran out).
    pub fn new(
        cfg: &Config,
        http: reqwest::Client,
        on_speaking: impl Fn(bool) + Send + Sync + 'static,
        on_notice: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        let rt = tokio::runtime::Handle::current();
        let (tx, mut rx) = mpsc::unbounded_channel::<Item>();
        let generation = Arc::new(AtomicU64::new(0));
        let current: Arc<tokio::sync::Mutex<Option<Child>>> = Arc::default();
        let (g, cur) = (generation.clone(), current.clone());
        rt.spawn(async move {
            let mut speaking = false;
            while let Some(item) = rx.recv().await {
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
            cloud_blocked: Arc::default(),
            on_notice: Arc::new(on_notice),
            http,
            key: cfg.openrouter_key.clone(),
            model: cfg.tts_model.clone(),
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

    fn cloud_available(&self) -> bool {
        let mut b = self.cloud_blocked.lock().unwrap_or_else(|e| e.into_inner());
        match *b {
            Some(until) if std::time::SystemTime::now() < until => false,
            Some(_) => {
                *b = None;
                true
            }
            None => true,
        }
    }

    /// Queues text to speak. Cloud audio is fetched immediately so it overlaps with playback;
    /// if the cloud voice is unavailable the system voice speaks instead.
    pub fn say(&self, text: &str) {
        let mode = self.mode();
        let text = speakable(text);
        if mode == TtsMode::Off || text.is_empty() {
            return;
        }
        let audio = match (mode, &self.key) {
            (TtsMode::Cloud, Some(key)) if self.cloud_available() => {
                let (http, key, model, text, voice, limit) = (
                    self.http.clone(),
                    key.clone(),
                    self.model.clone(),
                    text.clone(),
                    self.voice(),
                    self.limit.clone(),
                );
                let (blocked, notice) = (self.cloud_blocked.clone(), self.on_notice.clone());
                Some(self.rt.spawn(async move {
                    let _permit = limit.acquire_owned().await.ok()?;
                    match fetch_tts(&http, &key, &model, voice, &text).await {
                        Ok(a) => Some(a),
                        Err(TtsError::DailyLimit(until)) => {
                            let first = blocked.lock().unwrap_or_else(|e| e.into_inner()).replace(until).is_none();
                            if first {
                                notice("Cloud voice limit reached for today. Using the system voice until it resets.".into());
                            }
                            None
                        }
                        Err(TtsError::Other(e)) => {
                            tracing::warn!("tts: {e}");
                            None
                        }
                    }
                }))
            }
            _ => None,
        };
        let system_voice = if self.voice() == Voice::Male {
            "male1"
        } else {
            "female1"
        };
        let _ = self.tx.send(Item {
            generation: self.generation.load(Ordering::SeqCst),
            text,
            system_voice,
            audio,
        });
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

enum TtsError {
    /// The provider's daily quota is used up; retry after this time.
    DailyLimit(std::time::SystemTime),
    Other(String),
}

/// When a daily-quota 429 resets: the `X-RateLimit-Reset` header (epoch ms), else 6 hours.
fn daily_reset(headers: &reqwest::header::HeaderMap, body: &str) -> Option<std::time::SystemTime> {
    if !body.contains("per-day") && !body.contains("per_day") && !body.contains("daily") {
        return None;
    }
    let from_header = headers
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        .or_else(|| {
            body.split("\"X-RateLimit-Reset\":\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
        })
        .and_then(|v| v.parse::<u64>().ok())
        .map(|ms| std::time::UNIX_EPOCH + Duration::from_millis(ms));
    Some(
        from_header.unwrap_or_else(|| std::time::SystemTime::now() + Duration::from_secs(6 * 3600)),
    )
}

async fn fetch_tts(
    http: &reqwest::Client,
    key: &str,
    model: &str,
    voice: Voice,
    text: &str,
) -> std::result::Result<Vec<u8>, TtsError> {
    let mut body = serde_json::json!({ "model": model, "input": text, "response_format": "mp3" });
    if model.starts_with("fish-audio/") {
        body["provider"] = serde_json::json!({ "only": ["fish-audio"] });
        body["voice"] = serde_json::json!(voice.fish_id());
    }
    let mut last = String::new();
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(700 * attempt)).await;
        }
        let res = match http
            .post("https://openrouter.ai/api/v1/audio/speech")
            .bearer_auth(key)
            .json(&body)
            .timeout(Duration::from_secs(20))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last = e.to_string();
                continue;
            }
        };
        let status = res.status();
        if status.as_u16() == 429 {
            let headers = res.headers().clone();
            let text = res.text().await.unwrap_or_default();
            if let Some(until) = daily_reset(&headers, &text) {
                return Err(TtsError::DailyLimit(until)); // retrying can't help
            }
            last = format!("HTTP {status}");
            continue;
        }
        if status.is_server_error() {
            last = format!("HTTP {status}");
            continue;
        }
        if !status.is_success() {
            return Err(TtsError::Other(format!("HTTP {status}")));
        }
        match res.bytes().await {
            Ok(b) if b.len() >= 512 => return Ok(b.to_vec()),
            Ok(_) => return Err(TtsError::Other("audio too short".into())),
            Err(e) => last = e.to_string(),
        }
    }
    Err(TtsError::Other(format!("gave up after retries: {last}")))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for _ in 0..20 {
            v.push(4000.0);
        }
        assert!(v.heard_speech);
        let mut ended = false;
        for _ in 0..60 {
            if matches!(v.push(300.0).1, VadState::EndOfSpeech) {
                ended = true;
                break;
            }
        }
        assert!(ended);
    }

    #[test]
    fn detects_daily_quota() {
        let body = r#"{"error":{"message":"Rate limit exceeded: free-models-per-day.","metadata":{"headers":{"X-RateLimit-Reset":"1796515200000"}}}}"#;
        let until = daily_reset(&reqwest::header::HeaderMap::new(), body).unwrap();
        assert_eq!(
            until,
            std::time::UNIX_EPOCH + Duration::from_millis(1_796_515_200_000)
        );
        assert!(
            daily_reset(
                &reqwest::header::HeaderMap::new(),
                "Rate limit exceeded: too many requests"
            )
            .is_none()
        );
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
}
