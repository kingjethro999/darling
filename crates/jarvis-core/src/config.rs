//! Settings and LLM providers, loaded from `.env` files and the environment,
//! plus user preferences persisted in `~/.config/darling/prefs.json`.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{RwLock, RwLockReadGuard},
};

pub const NAME: &str = "Darling";

#[derive(Clone, Debug)]
pub struct Provider {
    pub name: &'static str,
    pub base: String,
    pub key: String,
    pub model: String,
    pub vision: Option<String>,
    /// Max prompt tokens per request (free tiers have small per-minute limits).
    pub budget: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsMode {
    Cloud,
    System,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    #[default]
    Female,
    Male,
    Friendly,
}

impl Voice {
    /// Fish Audio reference voice IDs.
    pub fn fish_id(self) -> &'static str {
        match self {
            Voice::Female => "65324498cd4c4b91b7bfd092a7c44532",
            Voice::Male => "14129c3e320149449d6bada6862f7338",
            Voice::Friendly => "565d0341895f44e9bedb54b5bdc39e85",
        }
    }

    pub fn parse(s: &str) -> Option<Voice> {
        match s.trim().to_lowercase().as_str() {
            "female" | "woman" | "girl" => Some(Voice::Female),
            "male" | "man" | "guy" | "boy" => Some(Voice::Male),
            "friendly" => Some(Voice::Friendly),
            _ => None,
        }
    }
}

/// How eagerly "Hey Darling" triggers. Higher sensitivity catches quiet or noisy-mic speech
/// at the cost of occasional false wakes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WakeSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

impl WakeSensitivity {
    pub fn threshold(self) -> f32 {
        match self {
            WakeSensitivity::Low => 0.75,
            WakeSensitivity::Medium => 0.6,
            WakeSensitivity::High => 0.45,
        }
    }
}

/// Preferences the user sets in the app. Never contains secrets.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// How Darling addresses the user.
    pub name: String,
    pub voice: Voice,
    pub wake_word: bool,
    pub wake_sensitivity: WakeSensitivity,
    /// With admin access unlocked, run reversible actions without asking.
    pub autopilot: bool,
    /// After a spoken reply, keep listening briefly so the user can answer without the wake word.
    pub follow_up: bool,
    pub spoken: bool,
    pub onboarded: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            name: String::new(),
            voice: Voice::Female,
            wake_word: true,
            wake_sensitivity: WakeSensitivity::Medium,
            autopilot: true,
            follow_up: true,
            spoken: true,
            onboarded: false,
        }
    }
}

impl Prefs {
    pub fn load(path: &Path) -> Prefs {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Atomic write (temp file + rename) so a crash never leaves a half-written file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn title(&self) -> &str {
        if self.name.trim().is_empty() {
            "the user"
        } else {
            self.name.trim()
        }
    }
}

#[derive(Debug)]
pub struct Config {
    pub providers: Vec<Provider>,
    pub groq_key: Option<String>,
    pub transcription_model: String,
    pub openrouter_key: Option<String>,
    pub tts_model: String,
    pub tts_mode: TtsMode,
    pub gemini_key: Option<String>,
    /// Gemini native-audio model used as a fallback voice.
    pub gemini_tts_model: String,
    pub tavily_key: Option<String>,
    /// `DARLING_WAKE_THRESHOLD` (0.3–0.99), which overrides the sensitivity setting.
    wake_threshold_override: Option<f32>,
    pub data_dir: PathBuf,
    /// Which provider keys are set (masked; the values themselves are never kept here).
    pub keys: Vec<crate::keys::KeyStatus>,
    pub prefs_path: PathBuf,
    prefs: RwLock<Prefs>,
}

fn parse_env_file(text: &str, out: &mut HashMap<String, String>) {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let mut v = v.trim();
        if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"'))
                || (v.starts_with('\'') && v.ends_with('\'')))
        {
            v = &v[1..v.len() - 1];
        }
        out.entry(k.to_string()).or_insert_with(|| v.to_string());
    }
}

impl Config {
    /// Process env wins, then `~/.config/darling/.env`, then `<project>/.env`.
    pub fn load(project_dir: Option<PathBuf>) -> Self {
        let mut vars: HashMap<String, String> = std::env::vars().collect();
        let config_dir = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("darling");
        let mut files = vec![config_dir.join(".env")];
        if let Some(p) = project_dir {
            files.push(p.join(".env"));
        }
        for f in files {
            if let Ok(text) = std::fs::read_to_string(&f) {
                parse_env_file(&text, &mut vars);
            }
        }
        let get = |k: &str| vars.get(k).filter(|v| !v.is_empty()).cloned();

        let mut providers = vec![];
        if let Some(key) = get("GROQ_API_KEY") {
            providers.push(Provider {
                name: "groq",
                base: "https://api.groq.com/openai/v1".into(),
                key: key.clone(),
                model: get("GROQ_MODEL").unwrap_or_else(|| "openai/gpt-oss-120b".into()),
                vision: get("GROQ_VISION_MODEL"),
                budget: 5_500,
            });
            // A second Groq model has its own rate-limit bucket and is very fast.
            let fast = get("GROQ_FALLBACK_MODEL").unwrap_or_else(|| "openai/gpt-oss-20b".into());
            if providers.last().is_some_and(|p| p.model != fast) {
                providers.push(Provider {
                    name: "groq-fast",
                    base: "https://api.groq.com/openai/v1".into(),
                    key,
                    model: fast,
                    vision: None,
                    budget: 5_500,
                });
            }
        }
        if let Some(key) = get("GEMINI_API_KEY") {
            let model = get("GEMINI_MODEL").unwrap_or_else(|| "gemini-2.5-flash".into());
            providers.push(Provider {
                name: "gemini",
                base: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
                key,
                vision: Some(model.clone()),
                model,
                budget: 60_000,
            });
        }
        if let Some(key) = get("NVIDIA_API_KEY") {
            let model = get("NVIDIA_MODEL")
                .unwrap_or_else(|| "nvidia/nemotron-3.5-super-vl-120b-a12b".into());
            providers.push(Provider {
                name: "nvidia",
                base: get("NVIDIA_BASE_URL")
                    .unwrap_or_else(|| "https://integrate.api.nvidia.com/v1".into()),
                key,
                vision: get("NVIDIA_VISION_MODEL").or_else(|| Some(model.clone())),
                model,
                budget: 30_000,
            });
        }
        if let Some(key) = get("OPENROUTER_API_KEY") {
            providers.push(Provider {
                name: "openrouter",
                base: "https://openrouter.ai/api/v1".into(),
                key,
                model: get("OPENROUTER_MODEL").unwrap_or_else(|| "openai/gpt-oss-120b".into()),
                vision: get("OPENROUTER_VISION_MODEL"),
                budget: 30_000,
            });
        }

        let openrouter_key = get("OPENROUTER_API_KEY");
        let tts_mode = match get("DARLING_TTS").as_deref() {
            Some("off") => TtsMode::Off,
            Some("system") => TtsMode::System,
            Some("cloud") => TtsMode::Cloud,
            _ if openrouter_key.is_some() => TtsMode::Cloud,
            _ => TtsMode::System,
        };

        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("darling");
        let _ = std::fs::create_dir_all(&data_dir);
        let prefs_path = config_dir.join("prefs.json");
        let prefs = Prefs::load(&prefs_path);

        Config {
            providers,
            groq_key: get("GROQ_API_KEY"),
            transcription_model: get("GROQ_TRANSCRIPTION_MODEL")
                .unwrap_or_else(|| "whisper-large-v3-turbo".into()),
            openrouter_key,
            tts_model: get("DARLING_TTS_MODEL").unwrap_or_else(|| "fish-audio/s3-pro:free".into()),
            tts_mode,
            gemini_key: get("GEMINI_API_KEY"),
            gemini_tts_model: get("DARLING_GEMINI_TTS_MODEL")
                .unwrap_or_else(|| "gemini-2.5-flash-preview-tts".into()),
            tavily_key: get("TAVILY_API_KEY"),
            wake_threshold_override: get("DARLING_WAKE_THRESHOLD")
                .and_then(|v| v.parse::<f32>().ok())
                .map(|t| t.clamp(0.3, 0.99)),
            keys: crate::keys::status(&vars),
            data_dir,
            prefs_path,
            prefs: RwLock::new(prefs),
        }
    }

    /// Wake-word score needed to trigger: the env override, else the user's sensitivity.
    pub fn wake_threshold(&self) -> f32 {
        self.wake_threshold_override
            .unwrap_or_else(|| self.prefs().wake_sensitivity.threshold())
    }

    pub fn prefs(&self) -> RwLockReadGuard<'_, Prefs> {
        self.prefs.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies a change and persists it.
    pub fn update_prefs(&self, f: impl FnOnce(&mut Prefs)) -> std::io::Result<Prefs> {
        let mut p = self.prefs.write().unwrap_or_else(|e| e.into_inner());
        f(&mut p);
        p.save(&self.prefs_path)?;
        Ok(p.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_env_lines() {
        let mut m = HashMap::new();
        parse_env_file(
            "# c\nA=1\nexport B=\"two words\"\nC='x'\nbad line\n D = 4 \n",
            &mut m,
        );
        assert_eq!(m["A"], "1");
        assert_eq!(m["B"], "two words");
        assert_eq!(m["C"], "x");
        assert_eq!(m["D"], "4");
        assert_eq!(m.len(), 4);
    }

    #[test]
    fn earlier_source_wins() {
        let mut m = HashMap::from([("A".to_string(), "env".to_string())]);
        parse_env_file("A=file", &mut m);
        assert_eq!(m["A"], "env");
    }

    #[test]
    fn prefs_roundtrip_and_defaults() {
        let dir = std::env::temp_dir().join(format!("darling-test-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let p = Prefs {
            name: "Japheth".into(),
            voice: Voice::Male,
            ..Prefs::default()
        };
        p.save(&path).unwrap();
        let back = Prefs::load(&path);
        assert_eq!(back.name, "Japheth");
        assert_eq!(back.voice, Voice::Male);
        assert!(back.wake_word);
        std::fs::write(&path, "{\"name\":\"X\"}").unwrap(); // missing fields fall back to defaults
        assert_eq!(Prefs::load(&path).voice, Voice::Female);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn voice_parse() {
        assert_eq!(Voice::parse("Male"), Some(Voice::Male));
        assert_eq!(Voice::parse("woman"), Some(Voice::Female));
        assert_eq!(Voice::parse("robot"), None);
    }
}
