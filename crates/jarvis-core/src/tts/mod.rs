//! Text-to-speech engine chain: Fish Audio (OpenRouter) → Edge neural → Gemini → Piper (local).
//!
//! Each engine has its own circuit breaker (the pattern from moxie's model router): a failure
//! skips the engine only briefly and it is tried again on a later request, with the pause growing
//! on repeated failures (30 s doubling to 5 min). Only an explicit daily-quota response parks an
//! engine until its reset time. Nothing here ever disables an engine for the rest of the session.

pub mod edge;

use crate::config::Voice;
use regex::Regex;
use serde_json::Value;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Fish,
    Edge,
    Gemini,
    Piper,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Engine::Fish => "Fish Audio",
            Engine::Edge => "Edge neural",
            Engine::Gemini => "Gemini",
            Engine::Piper => "Piper (local)",
        }
    }
}

pub struct Audio {
    pub bytes: Vec<u8>,
    pub engine: Engine,
}

// ------------------------------------------------------------------ emotion tags

/// Delivery tags Fish Audio performs, e.g. `[laugh]`, `[sigh]`, `[whispering]`.
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([a-z][a-z ]{1,24})\]").expect("valid regex"));

/// Text for an engine: Fish keeps delivery tags; every other engine (and the screen) drops them.
pub fn for_engine(text: &str, engine: Engine) -> String {
    let t = if engine == Engine::Fish {
        text.to_string()
    } else {
        strip_tags(text)
    };
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Removes delivery tags so they are never shown or read out literally.
pub fn strip_tags(text: &str) -> String {
    let t = TAG.replace_all(text, "");
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" .", ".")
        .replace(" ,", ",")
}

// ------------------------------------------------------------------ circuit breaker

#[derive(Default, Clone, Copy)]
struct Breaker {
    fails: u32,
    open_until: Option<SystemTime>,
}

const BREAKER_THRESHOLD: u32 = 2;
const BREAKER_BASE: Duration = Duration::from_secs(30);
const BREAKER_MAX: Duration = Duration::from_secs(300);

impl Breaker {
    fn usable(&self, now: SystemTime) -> bool {
        self.open_until.is_none_or(|t| now >= t)
    }

    fn success(&mut self) {
        *self = Breaker::default();
    }

    fn failure(&mut self, now: SystemTime) {
        self.fails += 1;
        if self.fails >= BREAKER_THRESHOLD {
            let factor = 2u32.saturating_pow(self.fails - BREAKER_THRESHOLD);
            self.open_until = Some(now + (BREAKER_BASE * factor).min(BREAKER_MAX));
        }
    }

    /// Explicit quota exhaustion: wait for the provider's reset, at most a day.
    fn quota(&mut self, until: SystemTime, now: SystemTime) {
        self.fails += 1;
        self.open_until = Some(until.min(now + Duration::from_secs(24 * 3600)));
    }
}

enum Failure {
    Quota(SystemTime),
    Other(String),
}

// ------------------------------------------------------------------ chain

pub struct PiperSetup {
    pub binary: PathBuf,
    pub voices: PathBuf,
}

pub struct Tts {
    http: reqwest::Client,
    openrouter_key: Option<String>,
    fish_model: String,
    gemini_key: Option<String>,
    gemini_model: String,
    piper: Option<PiperSetup>,
    breakers: Mutex<HashMap<Engine, Breaker>>,
    on_notice: Arc<dyn Fn(String) + Send + Sync>,
}

impl Tts {
    pub fn new(
        http: reqwest::Client,
        openrouter_key: Option<String>,
        fish_model: String,
        gemini_key: Option<String>,
        gemini_model: String,
        piper: Option<PiperSetup>,
        on_notice: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Self {
        Tts {
            http,
            openrouter_key,
            fish_model,
            gemini_key,
            gemini_model,
            piper,
            breakers: Mutex::default(),
            on_notice,
        }
    }

    /// The engines this install can use, in order of preference.
    pub fn engines(&self) -> Vec<Engine> {
        let mut e = vec![];
        if self.openrouter_key.is_some() {
            e.push(Engine::Fish);
        }
        e.push(Engine::Edge);
        if self.gemini_key.is_some() {
            e.push(Engine::Gemini);
        }
        if self.piper.is_some() {
            e.push(Engine::Piper);
        }
        e
    }

    fn usable(&self, engine: Engine) -> bool {
        let b = self.breakers.lock().unwrap_or_else(|e| e.into_inner());
        b.get(&engine).is_none_or(|x| x.usable(SystemTime::now()))
    }

    fn record(&self, engine: Engine, outcome: Result<(), &Failure>) {
        let now = SystemTime::now();
        let mut b = self.breakers.lock().unwrap_or_else(|e| e.into_inner());
        let entry = b.entry(engine).or_default();
        match outcome {
            Ok(()) => entry.success(),
            Err(Failure::Quota(until)) => {
                let first = entry.open_until.is_none_or(|t| now >= t);
                entry.quota(*until, now);
                if first {
                    let when = chrono::DateTime::<chrono::Local>::from(*until).format("%H:%M");
                    (self.on_notice)(format!(
                        "{} daily voice limit reached (resets {when}). Using the next voice until then.",
                        engine.label()
                    ));
                }
            }
            Err(Failure::Other(_)) => entry.failure(now),
        }
    }

    /// Synthesizes `text` with the best engine available right now. Tags like `[laugh]` reach
    /// only engines that perform them. Returns None only if every engine failed.
    pub async fn synthesize(&self, text: &str, voice: Voice) -> Option<Audio> {
        self.synthesize_with(text, voice, false).await
    }

    /// Like [`Tts::synthesize`] but never uses Fish Audio: for short progress phrases, so
    /// they don't spend the small daily cloud-voice quota that replies need.
    pub async fn synthesize_light(&self, text: &str, voice: Voice) -> Option<Audio> {
        self.synthesize_with(text, voice, true).await
    }

    async fn synthesize_with(&self, text: &str, voice: Voice, light: bool) -> Option<Audio> {
        for engine in self.engines() {
            if light && engine == Engine::Fish {
                continue;
            }
            if !self.usable(engine) {
                continue;
            }
            let input = for_engine(text, engine);
            if input.is_empty() {
                return None;
            }
            let started = Instant::now();
            let result = match engine {
                Engine::Fish => self.fish(&input, voice).await,
                Engine::Edge => {
                    edge::synthesize(&input, edge_voice(voice), Duration::from_secs(12))
                        .await
                        .map_err(|e| Failure::Other(format!("{e:#}")))
                }
                Engine::Gemini => self.gemini(&input, voice).await,
                Engine::Piper => self.piper_speak(&input, voice).await,
            };
            match result {
                Ok(bytes) => {
                    self.record(engine, Ok(()));
                    tracing::debug!("tts {:?} {} ms", engine, started.elapsed().as_millis());
                    return Some(Audio { bytes, engine });
                }
                Err(f) => {
                    if let Failure::Other(e) = &f {
                        tracing::warn!("tts {:?} failed: {e}", engine);
                    }
                    self.record(engine, Err(&f));
                }
            }
        }
        None
    }

    async fn fish(&self, text: &str, voice: Voice) -> Result<Vec<u8>, Failure> {
        let key = self
            .openrouter_key
            .as_deref()
            .ok_or_else(|| Failure::Other("no key".into()))?;
        let mut body = serde_json::json!({ "model": self.fish_model, "input": text, "response_format": "mp3" });
        if self.fish_model.starts_with("fish-audio/") {
            body["provider"] = serde_json::json!({ "only": ["fish-audio"] });
            body["voice"] = serde_json::json!(voice.fish_id());
        }
        let res = self
            .http
            .post("https://openrouter.ai/api/v1/audio/speech")
            .bearer_auth(key)
            .json(&body)
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        let status = res.status();
        if !status.is_success() {
            let headers = res.headers().clone();
            let text = res.text().await.unwrap_or_default();
            if status.as_u16() == 429
                && let Some(until) = daily_quota_reset(&headers, &text)
            {
                return Err(Failure::Quota(until));
            }
            return Err(Failure::Other(format!(
                "HTTP {status}: {}",
                text.chars().take(160).collect::<String>()
            )));
        }
        let bytes = res
            .bytes()
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        if bytes.len() < 512 {
            return Err(Failure::Other("audio too short".into()));
        }
        Ok(bytes.to_vec())
    }

    async fn gemini(&self, text: &str, voice: Voice) -> Result<Vec<u8>, Failure> {
        let key = self
            .gemini_key
            .as_deref()
            .ok_or_else(|| Failure::Other("no key".into()))?;
        let body = serde_json::json!({
            "contents": [{ "parts": [{ "text": text }] }],
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": gemini_voice(voice) } } }
            }
        });
        let res = self
            .http
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                self.gemini_model
            ))
            .header("x-goog-api-key", key)
            .json(&body)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Failure::Other(format!("HTTP {status}")));
        }
        let v: Value = res
            .json()
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
        let data = v
            .pointer("/candidates/0/content/parts/0/inlineData/data")
            .and_then(Value::as_str)
            .ok_or_else(|| Failure::Other("no audio in response".into()))?;
        use base64::Engine as _;
        let pcm = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| Failure::Other(e.to_string()))?;
        if pcm.len() < 1024 {
            return Err(Failure::Other("audio too short".into()));
        }
        Ok(wav_s16_mono(&pcm, 24_000))
    }

    async fn piper_speak(&self, text: &str, voice: Voice) -> Result<Vec<u8>, Failure> {
        let p = self
            .piper
            .as_ref()
            .ok_or_else(|| Failure::Other("not installed".into()))?;
        let model = p.voices.join(format!("{}.onnx", piper_voice(voice)));
        if !model.exists() {
            return Err(Failure::Other(format!("missing voice {}", model.display())));
        }
        let out = std::env::temp_dir().join(format!("darling-piper-{}.wav", std::process::id()));
        let mut cmd = tokio::process::Command::new(&p.binary);
        cmd.arg("--model")
            .arg(&model)
            .arg("--output_file")
            .arg(&out)
            .kill_on_drop(true);
        if let Some(dir) = p.binary.parent() {
            cmd.current_dir(dir);
        }
        let o =
            crate::sys::run_cmd(cmd, Duration::from_secs(15), None, Some(text.as_bytes())).await;
        let bytes =
            std::fs::read(&out).map_err(|e| Failure::Other(format!("piper: {} {e}", o.stderr)))?;
        let _ = std::fs::remove_file(&out);
        if bytes.len() < 1024 {
            return Err(Failure::Other("audio too short".into()));
        }
        Ok(bytes)
    }
}

pub fn edge_voice(voice: Voice) -> &'static str {
    match voice {
        Voice::Female => "en-US-AvaMultilingualNeural",
        Voice::Male => "en-US-AndrewMultilingualNeural",
        Voice::Friendly => "en-US-EmmaMultilingualNeural",
    }
}

fn gemini_voice(voice: Voice) -> &'static str {
    match voice {
        Voice::Female => "Kore",
        Voice::Male => "Charon",
        Voice::Friendly => "Aoede",
    }
}

fn piper_voice(voice: Voice) -> &'static str {
    match voice {
        Voice::Male => "en_US-ryan-medium",
        Voice::Female | Voice::Friendly => "en_US-amy-medium",
    }
}

/// Only an explicit daily-quota 429 counts. OpenRouter marks it in the JSON body
/// (`free-models-per-day` in the message or a `*_daily` limit source) — not merely by the word
/// "daily" appearing in a URL, which also occurs in ordinary per-minute limit responses.
fn daily_quota_reset(headers: &reqwest::header::HeaderMap, body: &str) -> Option<SystemTime> {
    let v: Value = serde_json::from_str(body).ok()?;
    let err = v.get("error")?;
    let message = err.get("message").and_then(Value::as_str).unwrap_or("");
    let source = err
        .pointer("/metadata/limit_source")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !(message.contains("per-day") || source.ends_with("_daily")) {
        return None;
    }
    let reset_ms = headers
        .get("x-ratelimit-reset")
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            err.pointer("/metadata/headers/X-RateLimit-Reset")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .and_then(|s| s.parse::<u64>().ok());
    Some(match reset_ms {
        Some(ms) => UNIX_EPOCH + Duration::from_millis(ms),
        None => SystemTime::now() + Duration::from_secs(3600),
    })
}

/// Wraps raw little-endian 16-bit mono PCM in a WAV header.
pub fn wav_s16_mono(pcm: &[u8], rate: u32) -> Vec<u8> {
    let len = pcm.len() as u32;
    let mut v = Vec::with_capacity(44 + pcm.len());
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&len.to_le_bytes());
    v.extend_from_slice(pcm);
    v
}

/// Piper installed by the installer under the data dir, if present.
pub fn find_piper(data_dir: &std::path::Path) -> Option<PiperSetup> {
    let root = data_dir.join("piper");
    let binary = root.join("piper").join("piper");
    let voices = root.join("voices");
    (binary.exists() && voices.is_dir()).then_some(PiperSetup { binary, voices })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_reach_fish_only() {
        let t = "Of course [laugh] that one was easy. [sigh] Next?";
        assert_eq!(for_engine(t, Engine::Fish), t);
        assert_eq!(
            for_engine(t, Engine::Edge),
            "Of course that one was easy. Next?"
        );
        assert_eq!(strip_tags("Done [giggles]."), "Done.");
        // Not a tag: uppercase / punctuation inside brackets stays.
        assert_eq!(strip_tags("See [Section 4]"), "See [Section 4]");
    }

    #[test]
    fn breaker_recovers_and_backs_off() {
        let now = SystemTime::now();
        let mut b = Breaker::default();
        b.failure(now);
        assert!(b.usable(now), "one failure must not skip the engine");
        b.failure(now);
        assert!(!b.usable(now));
        assert!(
            b.usable(now + Duration::from_secs(31)),
            "open only ~30 s after two failures"
        );
        b.failure(now);
        assert!(!b.usable(now + Duration::from_secs(31)));
        assert!(b.usable(now + Duration::from_secs(61)));
        b.success();
        assert!(b.usable(now));
        for _ in 0..20 {
            b.failure(now);
        }
        assert!(
            b.usable(now + BREAKER_MAX + Duration::from_secs(1)),
            "never longer than the cap"
        );
    }

    #[test]
    fn only_explicit_daily_quota_parks_fish() {
        let h = reqwest::header::HeaderMap::new();
        let daily = r#"{"error":{"message":"Rate limit exceeded: free-models-per-day. Add 10 credits","code":429,"metadata":{"headers":{"X-RateLimit-Reset":"1796515200000"},"limit_source":"openrouter_free_tier_daily"}}}"#;
        assert_eq!(
            daily_quota_reset(&h, daily),
            Some(UNIX_EPOCH + Duration::from_millis(1_796_515_200_000))
        );
        // A per-minute limit whose upgrade link happens to mention "daily" is transient.
        let per_minute = r#"{"error":{"message":"Rate limit exceeded: free-models-per-min. https://openrouter.ai/settings/credits?utm_campaign=free_daily_limit","code":429}}"#;
        assert_eq!(daily_quota_reset(&h, per_minute), None);
        assert_eq!(daily_quota_reset(&h, "not json, daily"), None);
    }

    #[test]
    fn wav_header_is_valid() {
        let w = wav_s16_mono(&[0, 0, 1, 0], 24_000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([w[24], w[25], w[26], w[27]]), 24_000);
        assert_eq!(w.len(), 48);
    }
}
