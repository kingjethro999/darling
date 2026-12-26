//! Settings and LLM providers, loaded from `.env` files and the environment,
//! plus user preferences persisted in `~/.config/darling/prefs.json`.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{RwLock, RwLockReadGuard},
};

pub const NAME: &str = "Darling";

#[derive(Clone, Debug, Default)]
pub struct Provider {
    pub name: &'static str,
    pub base: String,
    pub key: String,
    pub model: String,
    pub vision: Option<String>,
    /// Max prompt tokens per request (free tiers have small per-minute limits).
    pub budget: usize,
    /// OpenRouter `models` fallbacks tried server-side, in order, when `model` errors.
    pub fallbacks: Vec<String>,
    /// Runs on this computer or LAN (Ollama, LM Studio, llama.cpp…): works offline.
    pub local: bool,
    /// Ask the model to reason before answering (team roles); quick replies switch it off.
    pub deep: bool,
    /// Provider-specific request fields merged into every request (Venice's and NoTrack's
    /// switches that keep their own system prompts out).
    pub extra: serde_json::Value,
}

/// Local model servers Darling can find on this computer: (name, OpenAI-compatible base,
/// model-list URL). Any other OpenAI-compatible server can be entered by hand.
pub const LOCAL_SERVERS: &[(&str, &str, &str)] = &[
    (
        "Ollama",
        "http://127.0.0.1:11434/v1",
        "http://127.0.0.1:11434/api/tags",
    ),
    (
        "LM Studio",
        "http://127.0.0.1:1234/v1",
        "http://127.0.0.1:1234/v1/models",
    ),
    (
        "llama.cpp",
        "http://127.0.0.1:8080/v1",
        "http://127.0.0.1:8080/v1/models",
    ),
];

/// Prompt budget for a local model when `LOCAL_LLM_CONTEXT` isn't set. Ollama's default
/// context window is small; tool routing keeps the quick brain's prompt inside this.
pub const LOCAL_BUDGET: usize = 8_000;

/// Which brain a request runs on. `Quick` is the low-latency voice loop; the rest form the
/// deep team that plans, carries out and reviews long or technical tasks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Quick,
    Planner,
    Worker,
    Coder,
}

/// Provider chains for the deep team: a large-context OpenRouter model per role first, then
/// every other configured provider as cross-provider fallback.
#[derive(Clone, Debug, Default)]
pub struct Team {
    pub planner: Vec<Provider>,
    pub worker: Vec<Provider>,
    pub coder: Vec<Provider>,
}

/// Free OpenRouter models that call tools reliably (checked December 2026); each role's
/// own model comes first and the others are server-side fallbacks. Override with
/// `DARLING_PLANNER_MODEL`, `DARLING_WORKER_MODEL` and `DARLING_CODER_MODEL`.
pub const PLANNER_MODEL: &str = "meta/muse-ember-1.1:free";
pub const WORKER_MODEL: &str = "scaledown/toolcall:free";
pub const CODER_MODEL: &str = "recursive/flint-v1.1:free";
const TEAM_FALLBACKS: [&str; 3] = [
    "z-ai/glm-5.3:free",
    "nvidia/nemotron-3.5-lightning:free",
    "meta/muse-ember-1.1:free",
];
/// Prompt budget for the 256k-1M context team models: plenty for files and long plans,
/// small enough that one request stays quick.
const TEAM_BUDGET: usize = 120_000;

impl Team {
    pub fn chain(&self, role: Role) -> &[Provider] {
        match role {
            Role::Planner => &self.planner,
            Role::Worker => &self.worker,
            Role::Coder => &self.coder,
            Role::Quick => &[],
        }
    }

    fn build(
        nvidia: Option<&str>,
        openrouter: Option<&str>,
        get: &dyn Fn(&str) -> Option<String>,
        rest: &[Provider],
    ) -> Team {
        let make = |role: Role, name: &'static str, env: &str, default: &str| -> Vec<Provider> {
            let mut chain = vec![];
            // NVIDIA first: large free models with 256k-1M contexts that stay up when
            // OpenRouter's free tier is busy.
            if let Some(key) = nvidia {
                for (model, deep) in crate::nvidia::team(role) {
                    chain.push(Provider {
                        name: "nvidia",
                        base: crate::nvidia::CHAT_BASE.into(),
                        key: key.into(),
                        model: model.to_string(),
                        budget: TEAM_BUDGET,
                        deep: *deep,
                        ..Provider::default()
                    });
                }
            }
            if let Some(key) = openrouter {
                let model = get(env).unwrap_or_else(|| default.into());
                let fallbacks = TEAM_FALLBACKS
                    .iter()
                    .filter(|m| **m != model)
                    .take(2)
                    .map(|m| m.to_string())
                    .collect();
                chain.push(Provider {
                    name,
                    base: "https://openrouter.ai/api/v1".into(),
                    key: key.into(),
                    model,
                    budget: TEAM_BUDGET,
                    fallbacks,
                    deep: true,
                    ..Provider::default()
                });
            }
            // Bigger budgets first: they hold long tasks better than Groq.
            let mut others: Vec<Provider> = rest
                .iter()
                .filter(|p| !chain.iter().any(|c| c.base == p.base && c.model == p.model))
                .cloned()
                .collect();
            others.sort_by_key(|p| std::cmp::Reverse(p.budget));
            chain.extend(others);
            chain
        };
        Team {
            planner: make(
                Role::Planner,
                "team-planner",
                "DARLING_PLANNER_MODEL",
                PLANNER_MODEL,
            ),
            worker: make(
                Role::Worker,
                "team-worker",
                "DARLING_WORKER_MODEL",
                WORKER_MODEL,
            ),
            coder: make(
                Role::Coder,
                "team-coder",
                "DARLING_CODER_MODEL",
                CODER_MODEL,
            ),
        }
    }
}

/// The brains used while Uncensored mode is on, and nothing else: all Venice uncensored
/// models, NoTrack, free keyless APIsFreeLLM (unless disabled), and finally any local model
/// so Uncensored mode still works offline.
#[derive(Clone, Debug, Default)]
pub struct Uncensored {
    pub quick: Vec<Provider>,
    pub deep: Vec<Provider>,
}

/// OpenUncensored's OpenAI-compatible endpoint and leaderboard models.
pub const OPENUNCENSORED_BASE: &str = "https://api.openuncensored.com/v1";
pub const OPENUNCENSORED_FAST_MODEL: &str = "deepseek-v4.1-flash-1214-uncensored";
pub const OPENUNCENSORED_GLM_FLASH_MODEL: &str = "glm-5.3-flash-uncensored";
pub const OPENUNCENSORED_QWEN_MODEL: &str = "qwen4-35b-a3b-uncensored";
pub const OPENUNCENSORED_MUSE_MODEL: &str = "muse-glimmer-1.5-30b-uncensored";
pub const OPENUNCENSORED_DEEP_MODEL: &str = "kimi-k3.1-pro-uncensored";
pub const OPENUNCENSORED_ERGO_MODEL: &str = "ergo-uncensored";
pub const OPENUNCENSORED_THINK_MODEL: &str = "deepseek-v4.1-flash-1214-uncensored-thinking";
pub const OPENUNCENSORED_GLM54_MODEL: &str = "glm-5.4-uncensored";

/// Venice's uncensored models (checked in curl.txt): fast chat, 1M tool-calling default,
/// 1M coding/agentic reasoning, 1M Qwen 3.6 Plus Uncensored, and 64K E2EE TEE.
pub const VENICE_MODEL: &str = "venice-uncensored-1-2";
pub const VENICE_TOOL_MODEL: &str = "deepseek-v4-1-flash-1017-uncensored";
pub const VENICE_DEEP_MODEL: &str = "glm-5-3-flash-uncensored";
pub const VENICE_QWEN_MODEL: &str = "qwen-3-6-plus";
pub const VENICE_E2EE_MODEL: &str = "e2ee-gemma-4-26b-a4b-uncensored-p";
/// Keyless free uncensored endpoint — used strictly inside Uncensored mode, never in the
/// normal provider chain.
pub const APISFREELLM_BASE: &str = "https://api.apisfreellm.com/v1";
pub const APISFREELLM_MODEL: &str = "free-ai";

impl Uncensored {
    /// True when the user has supplied at least one keyed uncensored provider.
    pub fn has_keyed(&self) -> bool {
        self.quick
            .iter()
            .any(|p| matches!(p.name, "openuncensored" | "venice" | "notrack"))
    }

    /// Human-readable provider names in order (deduped), for Settings and status text.
    pub fn labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for p in &self.quick {
            let label = match p.name {
                "openuncensored" => "OpenUncensored",
                "venice" => "Venice",
                "notrack" => "NoTrack",
                "apisfreellm" => "APIsFreeLLM (free)",
                "local-model" => "Local model",
                _ => p.name,
            };
            if !out.iter().any(|x: &String| x == label) {
                out.push(label.to_string());
            }
        }
        out
    }

    fn openuncensored_key(get: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        get("OPENUNCENSORED_API_KEY").or_else(|| get("OU_API_KEY"))
    }

    fn openuncensored_provider(
        get: &dyn Fn(&str) -> Option<String>,
        key: &str,
        model: String,
        budget: usize,
        vision: Option<String>,
        strategy: &str,
        deep: bool,
    ) -> Provider {
        Provider {
            name: "openuncensored",
            base: get("OPENUNCENSORED_BASE_URL")
                .unwrap_or_else(|| OPENUNCENSORED_BASE.into())
                .trim_end_matches('/')
                .to_string(),
            key: key.to_string(),
            vision,
            model,
            budget,
            deep,
            extra: serde_json::json!({ "routing": { "strategy": strategy } }),
            ..Provider::default()
        }
    }

    /// Keyed uncensored providers only (OpenUncensored + Venice + NoTrack) — safe to append
    /// as a last resort in the regular provider chain. Never includes keyless `apisfreellm`
    /// or `local-model`.
    pub fn keyed(get: &dyn Fn(&str) -> Option<String>) -> Vec<Provider> {
        let mut out = vec![];
        if let Some(key) = Self::openuncensored_key(get) {
            let fast =
                get("OPENUNCENSORED_MODEL").unwrap_or_else(|| OPENUNCENSORED_FAST_MODEL.into());
            out.push(Self::openuncensored_provider(
                get,
                &key,
                fast.clone(),
                TEAM_BUDGET,
                Some(fast),
                "speed",
                false,
            ));
        }
        if let Some(fast) = Self::venice_fast(get) {
            out.push(fast);
        }
        if let Some(notrack) = Self::notrack(get) {
            out.push(notrack);
        }
        out
    }

    fn venice_provider(
        get: &dyn Fn(&str) -> Option<String>,
        model: String,
        budget: usize,
        vision: Option<String>,
        extra: serde_json::Value,
        deep: bool,
    ) -> Provider {
        Provider {
            name: "venice",
            base: get("VENICE_BASE_URL").unwrap_or_else(|| "https://api.venice.ai/api/v1".into()),
            key: get("VENICE_API_KEY").unwrap_or_default(),
            vision,
            model,
            budget,
            deep,
            extra,
            ..Provider::default()
        }
    }

    fn venice_fast(get: &dyn Fn(&str) -> Option<String>) -> Option<Provider> {
        get("VENICE_API_KEY")?;
        let model = get("VENICE_MODEL").unwrap_or_else(|| VENICE_MODEL.into());
        Some(Self::venice_provider(
            get,
            model.clone(),
            60_000,
            Some(model),
            // Venice adds its own system prompt unless told not to; Darling has its own.
            serde_json::json!({
                "venice_parameters": { "include_venice_system_prompt": false }
            }),
            false,
        ))
    }

    fn notrack(get: &dyn Fn(&str) -> Option<String>) -> Option<Provider> {
        let key = get("NOTRACK_API_KEY")?;
        Some(Provider {
            name: "notrack",
            base: "https://api.notrack.ai/v1".into(),
            key,
            model: "notrack-uncensored".into(),
            // A 100k window shared by prompt and answer.
            budget: 70_000,
            // The bare model: Darling's own system prompt decides the persona.
            extra: serde_json::json!({ "notrack": { "persona": "bare" } }),
            ..Provider::default()
        })
    }

    fn push_unique(list: &mut Vec<Provider>, p: Provider) {
        if !list.iter().any(|x| x.name == p.name && x.model == p.model) {
            list.push(p);
        }
    }

    fn build(get: &dyn Fn(&str) -> Option<String>) -> Uncensored {
        let mut quick = vec![];
        let mut deep = vec![];
        if let Some(key) = Self::openuncensored_key(get) {
            let fast_model =
                get("OPENUNCENSORED_MODEL").unwrap_or_else(|| OPENUNCENSORED_FAST_MODEL.into());
            let deep_model = get("OPENUNCENSORED_DEEP_MODEL")
                .unwrap_or_else(|| OPENUNCENSORED_DEEP_MODEL.into());
            let ou_quick = [
                Self::openuncensored_provider(
                    get,
                    &key,
                    fast_model.clone(),
                    TEAM_BUDGET,
                    Some(fast_model.clone()),
                    "speed",
                    false,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_GLM_FLASH_MODEL.into(),
                    TEAM_BUDGET,
                    None,
                    "speed",
                    false,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_QWEN_MODEL.into(),
                    TEAM_BUDGET,
                    Some(OPENUNCENSORED_QWEN_MODEL.into()),
                    "speed",
                    false,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_MUSE_MODEL.into(),
                    TEAM_BUDGET,
                    None,
                    "speed",
                    false,
                ),
            ];
            for p in ou_quick {
                Self::push_unique(&mut quick, p);
            }
            let ou_deep = [
                Self::openuncensored_provider(
                    get,
                    &key,
                    deep_model,
                    TEAM_BUDGET,
                    None,
                    "default",
                    true,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_ERGO_MODEL.into(),
                    TEAM_BUDGET,
                    None,
                    "default",
                    true,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_THINK_MODEL.into(),
                    TEAM_BUDGET,
                    Some(OPENUNCENSORED_THINK_MODEL.into()),
                    "default",
                    true,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    fast_model.clone(),
                    TEAM_BUDGET,
                    Some(fast_model),
                    "default",
                    true,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_GLM54_MODEL.into(),
                    96_000,
                    None,
                    "default",
                    true,
                ),
                Self::openuncensored_provider(
                    get,
                    &key,
                    OPENUNCENSORED_GLM_FLASH_MODEL.into(),
                    TEAM_BUDGET,
                    None,
                    "default",
                    true,
                ),
            ];
            for p in ou_deep {
                Self::push_unique(&mut deep, p);
            }
        }
        if get("VENICE_API_KEY").is_some() {
            let venice_extra = serde_json::json!({
                "venice_parameters": { "include_venice_system_prompt": false }
            });
            let fast_model = get("VENICE_MODEL").unwrap_or_else(|| VENICE_MODEL.into());
            let deep_model = get("VENICE_DEEP_MODEL").unwrap_or_else(|| VENICE_DEEP_MODEL.into());

            let fast = Self::venice_provider(
                get,
                fast_model.clone(),
                60_000,
                Some(fast_model.clone()),
                venice_extra.clone(),
                false,
            );
            let tool = Self::venice_provider(
                get,
                VENICE_TOOL_MODEL.into(),
                TEAM_BUDGET,
                Some(VENICE_TOOL_MODEL.into()),
                venice_extra.clone(),
                false,
            );
            let long = Self::venice_provider(
                get,
                deep_model.clone(),
                TEAM_BUDGET,
                Some(deep_model.clone()),
                venice_extra.clone(),
                true,
            );
            let qwen = Self::venice_provider(
                get,
                VENICE_QWEN_MODEL.into(),
                TEAM_BUDGET,
                Some(VENICE_QWEN_MODEL.into()),
                venice_extra.clone(),
                false,
            );
            // E2EE runs in a TEE with Venice system prompt & web search disabled — omit extra.
            let e2ee = Self::venice_provider(
                get,
                VENICE_E2EE_MODEL.into(),
                48_000,
                None,
                serde_json::Value::Null,
                false,
            );

            for p in [
                fast.clone(),
                tool.clone(),
                long.clone(),
                qwen.clone(),
                e2ee.clone(),
            ] {
                Self::push_unique(&mut quick, p);
            }
            for p in [
                long,
                Provider { deep: true, ..tool },
                Provider { deep: true, ..qwen },
                Provider { deep: true, ..fast },
                Provider { deep: true, ..e2ee },
            ] {
                Self::push_unique(&mut deep, p);
            }
        }
        if let Some(notrack) = Self::notrack(get) {
            Self::push_unique(&mut quick, notrack.clone());
            Self::push_unique(&mut deep, notrack);
        }
        let free_disabled =
            get("DARLING_DISABLE_FREE_UNCENSORED").is_some_and(|v| v == "1" || v == "true");
        if !free_disabled {
            let free = Provider {
                name: "apisfreellm",
                base: get("APISFREELLM_BASE_URL")
                    .unwrap_or_else(|| APISFREELLM_BASE.into())
                    .trim_end_matches('/')
                    .to_string(),
                key: "free".into(),
                model: get("APISFREELLM_MODEL").unwrap_or_else(|| APISFREELLM_MODEL.into()),
                vision: None,
                budget: 24_000,
                ..Provider::default()
            };
            Self::push_unique(&mut quick, free.clone());
            Self::push_unique(&mut deep, free);
        }
        if let Some(local) = local_provider(get) {
            Self::push_unique(&mut quick, local.clone());
            Self::push_unique(&mut deep, local);
        }
        Uncensored { quick, deep }
    }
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

/// How the HUD's side panels (telemetry, activity) behave. Either way Darling folds them
/// away to show a picture or a video.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Panels {
    /// Open or closed until the user changes it.
    #[default]
    Collapsible,
    /// Out of sight until the pointer reaches the window's edge (progressive disclosure).
    Hover,
}

/// Active seasonal theme resolved from the user's preference and local calendar date.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    #[default]
    None,
    Christmas,
    NewYear,
    Valentines,
    Halloween,
}

/// How Darling chooses its HUD theme and app icon.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    /// Switch automatically on seasonal windows (Christmas: Dec 10–30, New Year: Dec 31–Jan 5,
    /// Valentine's: Feb 10–16, Halloween: Oct 24–Nov 1).
    #[default]
    Auto,
    /// Always use Darling's classic cyan HUD and icon.
    Default,
    /// Force the Christmas seasonal theme and icon.
    Christmas,
    /// Force the New Year seasonal theme and icon.
    NewYear,
    /// Force the Valentine's seasonal theme and icon.
    Valentines,
    /// Force the Halloween seasonal theme and icon.
    Halloween,
}

/// Which seasonal theme is active on the given 1-based `(month, day)`.
pub fn active_season_on(month: u32, day: u32) -> Season {
    if month == 12 && (10..=30).contains(&day) {
        Season::Christmas
    } else if (month == 12 && day == 31) || (month == 1 && day <= 5) {
        Season::NewYear
    } else if month == 2 && (10..=16).contains(&day) {
        Season::Valentines
    } else if (month == 10 && day >= 24) || (month == 11 && day == 1) {
        Season::Halloween
    } else {
        Season::None
    }
}

/// Resolves `pref` against a calendar `(month, day)`.
pub fn resolve_season(pref: ThemePref, month: u32, day: u32) -> Season {
    match pref {
        ThemePref::Auto => active_season_on(month, day),
        ThemePref::Default => Season::None,
        ThemePref::Christmas => Season::Christmas,
        ThemePref::NewYear => Season::NewYear,
        ThemePref::Valentines => Season::Valentines,
        ThemePref::Halloween => Season::Halloween,
    }
}

/// Resolves `pref` against today's local date.
pub fn current_season(pref: ThemePref) -> Season {
    use chrono::Datelike;
    let now = chrono::Local::now();
    resolve_season(pref, now.month(), now.day())
}

fn yes() -> bool {
    true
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
    /// Lower system output volume while listening or dictating, then restore it afterward.
    #[serde(default = "yes")]
    pub duck_audio: bool,
    pub spoken: bool,
    pub onboarded: bool,
    /// Learn from conversations in the background (memory and skills), like Hermes.
    pub learning: bool,
    /// Speak up unprompted about things that need attention (battery, disk, memory, heat).
    pub proactive: bool,
    /// The chosen microphone (a device id or name); empty for the system default.
    pub mic: String,
    /// The language the user speaks (ISO 639-1, e.g. "fr"); empty to detect it.
    pub language: String,
    /// Names and terms the user says, so speech-to-text spells them right (Hex's
    /// vocabulary): sent as the Whisper prompt and used to fix their capitals.
    pub vocabulary: Vec<String>,
    /// Start Darling (hidden, in the tray) when the user logs in. Off until they choose it.
    pub start_at_login: bool,
    /// Think only with the uncensored providers (Venice, NoTrack). Off until chosen, and
    /// without effect unless one of them has a key. Darling's own safety checks still apply.
    pub uncensored: bool,
    pub panels: Panels,
    #[serde(default)]
    pub theme: ThemePref,
    /// Check for updates on launch and every 5 hours, install automatically, and restart.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// Strip English filler words (`um`, `uh`, `erm`) from dictation output.
    #[serde(default = "yes")]
    pub strip_fillers: bool,
    /// Whole-phrase text replacements/snippets for dictation: `(spoken, replacement)`.
    #[serde(default)]
    pub replacements: Vec<(String, String)>,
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
            duck_audio: true,
            spoken: true,
            onboarded: false,
            learning: true,
            proactive: true,
            mic: String::new(),
            language: String::new(),
            vocabulary: vec![],
            start_at_login: false,
            uncensored: false,
            panels: Panels::Collapsible,
            theme: ThemePref::Auto,
            auto_update: true,
            strip_fillers: true,
            replacements: vec![],
        }
    }
}

/// Words kept in the speech vocabulary, and the longest one.
pub const VOCABULARY_WORDS: usize = 60;
const VOCABULARY_CHARS: usize = 40;

/// The Settings field ("Ngozi, Kubernetes; New York") as vocabulary entries: split on
/// commas, semicolons and new lines, trimmed, repeats (in any case) dropped, capped.
pub fn parse_vocabulary(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in text.split([',', ';', '\n']) {
        let w: String = w.split_whitespace().collect::<Vec<_>>().join(" ");
        if w.is_empty()
            || w.chars().count() > VOCABULARY_CHARS
            || out.iter().any(|x| x.eq_ignore_ascii_case(&w))
        {
            continue;
        }
        out.push(w);
        if out.len() == VOCABULARY_WORDS {
            break;
        }
    }
    out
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
    pub team: Team,
    /// The only brains used while Uncensored mode is on.
    pub uncensored: Uncensored,
    pub groq_key: Option<String>,
    pub transcription_model: String,
    /// Speech-to-text services in the order to try (Groq, OpenAI, a local Whisper server).
    pub stt: Vec<crate::stt::Endpoint>,
    pub openrouter_key: Option<String>,
    pub tts_model: String,
    pub tts_mode: TtsMode,
    pub gemini_key: Option<String>,
    /// For NVIDIA's specialist models (translation, predictions, images, video, decisions).
    pub nvidia_key: Option<String>,
    /// For OpenUncensored chat, images, image editing and image-to-video.
    pub openuncensored_key: Option<String>,
    /// For Venice images in Uncensored mode.
    pub venice_key: Option<String>,
    /// Gemini native-audio model used as a fallback voice.
    pub gemini_tts_model: String,
    /// The user's AI tools for web search and page reading.
    pub web: crate::web::WebKeys,
    /// Optional user override for OCR.space (`OCR_API_KEY`); when unset, Darling uses its
    /// obfuscated built-in free key.
    pub ocr_key: Option<String>,
    /// The user's mail account for `email` (Gmail app password or SMTP_*), if set.
    pub email: Option<crate::email::Account>,
    /// The user's calendars (private iCal addresses), read by `calendar`.
    pub calendars: crate::calendar::Calendars,
    /// The user's notes folder (`DARLING_NOTES_DIR`, else ~/Documents/Darling Notes).
    pub notes_dir: PathBuf,
    /// The user's Cloudinary storage for `cloud`, if set.
    pub cloud: Option<crate::cloud::Account>,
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

/// The user's local model: `LOCAL_LLM_BASE_URL` + `LOCAL_LLM_MODEL` (optional
/// `LOCAL_LLM_API_KEY`, `LOCAL_LLM_VISION_MODEL`, `LOCAL_LLM_CONTEXT` in tokens).
fn local_provider(get: &dyn Fn(&str) -> Option<String>) -> Option<Provider> {
    let base = get("LOCAL_LLM_BASE_URL")?
        .trim()
        .trim_end_matches('/')
        .to_string();
    let model = get("LOCAL_LLM_MODEL")?;
    Some(Provider {
        // Not "local": that name already marks replies from the fast path (no model).
        name: "local-model",
        base,
        key: get("LOCAL_LLM_API_KEY").unwrap_or_else(|| "local".into()),
        vision: get("LOCAL_LLM_VISION_MODEL"),
        model,
        budget: get("LOCAL_LLM_CONTEXT")
            .and_then(|c| c.parse::<usize>().ok())
            .map(|c| c.clamp(2_000, 1_000_000) * 4 / 5)
            .unwrap_or(LOCAL_BUDGET),
        local: true,
        ..Provider::default()
    })
}

/// Settings from Darling's own files, without the process environment: the user's key file
/// (`~/.config/darling/.env`) first, then the project's `.env` in development. These are
/// the keys Darling uses however it is started.
pub fn file_vars(project_dir: Option<&Path>) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    let mut files = vec![crate::keys::user_env_path()];
    if let Some(p) = project_dir {
        files.push(p.join(".env"));
    }
    for f in files {
        if let Ok(text) = std::fs::read_to_string(&f) {
            parse_env_file(&text, &mut vars);
        }
    }
    vars
}

/// The quick brain's providers in fallback order: Groq (fastest), NVIDIA, OpenRouter, Gemini,
/// then the paid ones (OpenAI, Claude), the uncensored ones (Venice, NoTrack) as a last
/// resort, and a local model (first instead when the user prefers it).
fn providers(get: &dyn Fn(&str) -> Option<String>) -> Vec<Provider> {
    let mut out = vec![];
    if let Some(key) = get("GROQ_API_KEY") {
        let main = get("GROQ_MODEL").unwrap_or_else(|| "openai/gpt-oss-120b".into());
        // A second Groq model has its own rate-limit bucket and is very fast.
        let fast = get("GROQ_FALLBACK_MODEL").unwrap_or_else(|| "openai/gpt-oss-20b".into());
        let groq = |name: &'static str, model: String, vision: Option<String>| Provider {
            name,
            base: "https://api.groq.com/openai/v1".into(),
            key: key.clone(),
            model,
            vision,
            budget: 5_500,
            ..Provider::default()
        };
        let second = (fast != main).then(|| groq("groq-fast", fast, None));
        out.push(groq("groq", main, get("GROQ_VISION_MODEL")));
        out.extend(second);
    }
    if let Some(key) = get("NVIDIA_API_KEY") {
        let base = get("NVIDIA_BASE_URL").unwrap_or_else(|| crate::nvidia::CHAT_BASE.into());
        let main = get("NVIDIA_MODEL").unwrap_or_else(|| crate::nvidia::LIGHTNING.into());
        out.push(Provider {
            name: "nvidia",
            base: base.clone(),
            key: key.clone(),
            vision: Some(
                get("NVIDIA_VISION_MODEL").unwrap_or_else(|| crate::nvidia::SUPER_VL.into()),
            ),
            model: main.clone(),
            budget: 60_000,
            ..Provider::default()
        });
        if main != crate::nvidia::BOLT {
            out.push(Provider {
                name: "nvidia-fast",
                base,
                key,
                model: crate::nvidia::BOLT.into(),
                // A 66k window.
                budget: 40_000,
                ..Provider::default()
            });
        }
    }
    if let Some(key) = get("OPENROUTER_API_KEY") {
        out.push(Provider {
            name: "openrouter",
            base: "https://openrouter.ai/api/v1".into(),
            key,
            model: get("OPENROUTER_MODEL").unwrap_or_else(|| "openai/gpt-oss-120b".into()),
            vision: get("OPENROUTER_VISION_MODEL"),
            budget: 30_000,
            ..Provider::default()
        });
    }
    if let Some(key) = get("GEMINI_API_KEY") {
        let model = get("GEMINI_MODEL").unwrap_or_else(|| "gemini-2.5-flash".into());
        out.push(Provider {
            name: "gemini",
            base: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            key,
            vision: Some(model.clone()),
            model,
            budget: 60_000,
            ..Provider::default()
        });
    }
    if let Some(key) = get("OPENAI_API_KEY") {
        let model = get("OPENAI_MODEL").unwrap_or_else(|| "gpt-5.6-terra".into());
        out.push(Provider {
            name: "openai",
            base: get("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into()),
            key,
            vision: Some(model.clone()),
            model,
            budget: 60_000,
            ..Provider::default()
        });
    }
    if let Some(key) = get("ANTHROPIC_API_KEY") {
        // Claude's OpenAI-compatible endpoint.
        let model = get("ANTHROPIC_MODEL").unwrap_or_else(|| "claude-haiku-5-5".into());
        out.push(Provider {
            name: "claude",
            base: "https://api.anthropic.com/v1".into(),
            key,
            vision: Some(model.clone()),
            model,
            budget: 60_000,
            ..Provider::default()
        });
    }
    out.extend(Uncensored::keyed(get));
    if let Some(local) = local_provider(get) {
        if get("DARLING_PREFER_LOCAL").is_some_and(|v| v == "1" || v == "true") {
            out.insert(0, local);
        } else {
            out.push(local);
        }
    }
    out
}

fn resolve_tts_mode(get: &dyn Fn(&str) -> Option<String>) -> TtsMode {
    match get("DARLING_TTS").as_deref() {
        Some("off") => TtsMode::Off,
        Some("system") => TtsMode::System,
        Some("cloud") => TtsMode::Cloud,
        _ => TtsMode::Cloud,
    }
}

impl Config {
    /// Process env wins, then `~/.config/darling/.env`, then `<project>/.env`.
    pub fn load(project_dir: Option<PathBuf>) -> Self {
        let mut vars: HashMap<String, String> = std::env::vars().collect();
        let config_dir = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("darling");
        for (k, v) in file_vars(project_dir.as_deref()) {
            vars.entry(k).or_insert(v);
        }
        let get = |k: &str| vars.get(k).filter(|v| !v.is_empty()).cloned();

        let providers = providers(&get);
        let openrouter_key = get("OPENROUTER_API_KEY");
        let team = Team::build(
            get("NVIDIA_API_KEY").as_deref(),
            openrouter_key.as_deref(),
            &get,
            &providers,
        );
        let uncensored = Uncensored::build(&get);
        let tts_mode = resolve_tts_mode(&get);

        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("darling");
        let _ = std::fs::create_dir_all(&data_dir);
        let prefs_path = config_dir.join("prefs.json");
        let prefs = Prefs::load(&prefs_path);

        Config {
            providers,
            team,
            uncensored,
            groq_key: get("GROQ_API_KEY"),
            stt: crate::stt::endpoints(&get),
            transcription_model: get("GROQ_TRANSCRIPTION_MODEL")
                .unwrap_or_else(|| "whisper-large-v3-turbo".into()),
            openrouter_key,
            tts_model: get("DARLING_TTS_MODEL").unwrap_or_else(|| "fish-audio/s3-pro:free".into()),
            tts_mode,
            gemini_key: get("GEMINI_API_KEY"),
            nvidia_key: get("NVIDIA_API_KEY"),
            openuncensored_key: Uncensored::openuncensored_key(&get),
            venice_key: get("VENICE_API_KEY"),
            gemini_tts_model: get("DARLING_GEMINI_TTS_MODEL")
                .unwrap_or_else(|| "gemini-2.5-flash-preview-tts".into()),
            web: crate::web::WebKeys::from_vars(&get),
            ocr_key: get("OCR_API_KEY")
                .or_else(|| get("OCRSPACE_API_KEY"))
                .or_else(|| get("OCR_SPACE_API_KEY")),
            email: crate::email::Account::from_vars(&get),
            cloud: crate::cloud::Account::from_vars(&get),
            notes_dir: crate::notes::Notes::default_dir(&get),
            calendars: crate::calendar::Calendars(crate::calendar::urls(&get)),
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
    #[test]
    fn vocabulary_text_becomes_clean_entries() {
        assert_eq!(
            super::parse_vocabulary(" Ngozi, kubernetes;\nNew   York,ngozi,, "),
            ["Ngozi", "kubernetes", "New York"]
        );
        assert!(super::parse_vocabulary(&"x".repeat(41)).is_empty());
        let many: String = (0..100).map(|i| format!("w{i},")).collect();
        assert_eq!(
            super::parse_vocabulary(&many).len(),
            super::VOCABULARY_WORDS
        );
    }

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
        assert_eq!(Prefs::load(&path).panels, Panels::Collapsible);
        std::fs::write(&path, "{\"panels\":\"hover\"}").unwrap();
        assert_eq!(Prefs::load(&path).panels, Panels::Hover);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn local_model_is_a_provider_last_unless_preferred() {
        let p = local_provider(&env(&[
            ("LOCAL_LLM_BASE_URL", "http://127.0.0.1:11434/v1/"),
            ("LOCAL_LLM_MODEL", "qwen3:8b"),
            ("LOCAL_LLM_CONTEXT", "16000"),
        ]))
        .unwrap();
        assert!(p.local && p.base == "http://127.0.0.1:11434/v1" && p.budget == 12_800);
        assert!(local_provider(&env(&[("LOCAL_LLM_MODEL", "x")])).is_none());
    }

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn providers_follow_the_recommended_order() {
        let get = env(&[
            ("VENICE_API_KEY", "v"),
            ("GEMINI_API_KEY", "g"),
            ("OPENROUTER_API_KEY", "o"),
            ("NVIDIA_API_KEY", "n"),
            ("GROQ_API_KEY", "q"),
            ("ANTHROPIC_API_KEY", "a"),
            ("NOTRACK_API_KEY", "t"),
        ]);
        let names: Vec<_> = providers(&get).iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "groq",
                "groq-fast",
                "nvidia",
                "nvidia-fast",
                "openrouter",
                "gemini",
                "claude",
                "venice",
                "notrack"
            ]
        );
        let nv = providers(&get)
            .into_iter()
            .find(|p| p.name == "nvidia")
            .unwrap();
        assert_eq!(nv.model, crate::nvidia::LIGHTNING);
        assert_eq!(nv.vision.as_deref(), Some(crate::nvidia::SUPER_VL));
    }

    #[test]
    fn team_leads_with_nvidia_then_openrouter() {
        let get = env(&[("NVIDIA_API_KEY", "n"), ("OPENROUTER_API_KEY", "o")]);
        let quick = providers(&get);
        let team = Team::build(Some("n"), Some("o"), &get, &quick);
        let models: Vec<_> = team.coder.iter().map(|p| p.model.as_str()).collect();
        assert_eq!(
            &models[..4],
            [
                crate::nvidia::LAGUNA,
                crate::nvidia::KIMI,
                crate::nvidia::MINIMAX,
                CODER_MODEL
            ]
        );
        assert!(team.coder[0].deep && team.coder[3].deep);
        // The quick providers follow, without repeating a model already in the chain.
        assert!(team.coder.iter().any(|p| p.name == "nvidia-fast"));
        assert_eq!(team.planner[0].model, crate::nvidia::KIMI);
    }

    #[test]
    fn uncensored_chains_include_all_venice_notrack_free_and_local() {
        let u = Uncensored::build(&env(&[
            ("VENICE_API_KEY", "v"),
            ("NOTRACK_API_KEY", "t"),
            ("LOCAL_LLM_BASE_URL", "http://127.0.0.1:11434/v1"),
            ("LOCAL_LLM_MODEL", "dolphin3"),
        ]));
        let quick: Vec<_> = u.quick.iter().map(|p| p.model.as_str()).collect();
        assert_eq!(
            quick,
            [
                VENICE_MODEL,
                VENICE_TOOL_MODEL,
                VENICE_DEEP_MODEL,
                VENICE_QWEN_MODEL,
                VENICE_E2EE_MODEL,
                "notrack-uncensored",
                APISFREELLM_MODEL,
                "dolphin3",
            ]
        );
        let deep: Vec<_> = u.deep.iter().map(|p| p.model.as_str()).collect();
        assert_eq!(
            deep,
            [
                VENICE_DEEP_MODEL,
                VENICE_TOOL_MODEL,
                VENICE_QWEN_MODEL,
                VENICE_MODEL,
                VENICE_E2EE_MODEL,
                "notrack-uncensored",
                APISFREELLM_MODEL,
                "dolphin3",
            ]
        );
        assert_eq!(
            u.quick[0].extra["venice_parameters"]["include_venice_system_prompt"],
            false
        );
        assert!(u.quick[4].extra.is_null(), "E2EE disables extra params");
        assert_eq!(u.quick[5].extra["notrack"]["persona"], "bare");
        assert!(u.has_keyed());
        assert_eq!(
            u.labels(),
            ["Venice", "NoTrack", "APIsFreeLLM (free)", "Local model"]
        );

        // With zero keys, keyless APIsFreeLLM is still available in Uncensored mode only.
        let free_only = Uncensored::build(&env(&[]));
        assert!(!free_only.has_keyed());
        assert_eq!(free_only.quick.len(), 1);
        assert_eq!(free_only.quick[0].name, "apisfreellm");
        assert!(
            providers(&env(&[])).iter().all(|p| p.name != "apisfreellm"),
            "apisfreellm must never enter the regular provider chain"
        );
        assert!(
            providers(&env(&[("VENICE_API_KEY", "v"), ("NOTRACK_API_KEY", "t")]))
                .iter()
                .all(|p| p.name != "apisfreellm")
        );

        // Opt-out disables the free endpoint.
        assert!(
            Uncensored::build(&env(&[("DARLING_DISABLE_FREE_UNCENSORED", "1")]))
                .quick
                .is_empty()
        );

        // OpenUncensored leads both quick and deep chains when keyed (also via OU_API_KEY alias).
        let ou = Uncensored::build(&env(&[("OU_API_KEY", "k"), ("VENICE_API_KEY", "v")]));
        assert_eq!(ou.quick[0].name, "openuncensored");
        assert_eq!(ou.quick[0].model, OPENUNCENSORED_FAST_MODEL);
        assert_eq!(ou.quick[0].extra["routing"]["strategy"], "speed");
        assert_eq!(ou.deep[0].name, "openuncensored");
        assert_eq!(ou.deep[0].model, OPENUNCENSORED_DEEP_MODEL);
        assert_eq!(ou.deep[1].model, OPENUNCENSORED_ERGO_MODEL);
        assert_eq!(ou.deep[0].extra["routing"]["strategy"], "default");
        assert!(
            ou.labels()
                .starts_with(&["OpenUncensored".to_string(), "Venice".to_string()])
        );
        assert!(ou.has_keyed());
        let keyed = Uncensored::keyed(&env(&[("OU_API_KEY", "k")]));
        assert_eq!(keyed.len(), 1);
        assert_eq!(keyed[0].name, "openuncensored");
    }

    #[test]
    fn tts_mode_defaults_to_cloud_chain_without_openrouter() {
        assert_eq!(resolve_tts_mode(&env(&[])), TtsMode::Cloud);
        assert_eq!(
            resolve_tts_mode(&env(&[("DARLING_TTS", "system")])),
            TtsMode::System
        );
        assert_eq!(
            resolve_tts_mode(&env(&[("DARLING_TTS", "off")])),
            TtsMode::Off
        );
    }

    #[test]
    fn voice_parse() {
        assert_eq!(Voice::parse("Male"), Some(Voice::Male));
        assert_eq!(Voice::parse("woman"), Some(Voice::Female));
        assert_eq!(Voice::parse("robot"), None);
    }

    #[test]
    fn seasonal_dates_and_overrides() {
        // Christmas: Dec 10 - Dec 30
        assert_eq!(active_season_on(12, 9), Season::None);
        assert_eq!(active_season_on(12, 10), Season::Christmas);
        assert_eq!(active_season_on(12, 25), Season::Christmas);
        assert_eq!(active_season_on(12, 30), Season::Christmas);
        // New Year: Dec 31 - Jan 5
        assert_eq!(active_season_on(12, 31), Season::NewYear);
        assert_eq!(active_season_on(1, 1), Season::NewYear);
        assert_eq!(active_season_on(1, 5), Season::NewYear);
        assert_eq!(active_season_on(1, 6), Season::None);
        // Valentine's: Feb 10 - Feb 16
        assert_eq!(active_season_on(2, 9), Season::None);
        assert_eq!(active_season_on(2, 10), Season::Valentines);
        assert_eq!(active_season_on(2, 14), Season::Valentines);
        assert_eq!(active_season_on(2, 16), Season::Valentines);
        assert_eq!(active_season_on(2, 17), Season::None);
        // Halloween: Oct 24 - Nov 1
        assert_eq!(active_season_on(10, 23), Season::None);
        assert_eq!(active_season_on(10, 24), Season::Halloween);
        assert_eq!(active_season_on(10, 31), Season::Halloween);
        assert_eq!(active_season_on(11, 1), Season::Halloween);
        assert_eq!(active_season_on(11, 2), Season::None);
        // Explicit overrides
        assert_eq!(resolve_season(ThemePref::Default, 12, 25), Season::None);
        assert_eq!(
            resolve_season(ThemePref::Christmas, 7, 4),
            Season::Christmas
        );
        assert_eq!(resolve_season(ThemePref::NewYear, 7, 4), Season::NewYear);
        assert_eq!(
            resolve_season(ThemePref::Valentines, 7, 4),
            Season::Valentines
        );
        assert_eq!(
            resolve_season(ThemePref::Halloween, 7, 4),
            Season::Halloween
        );
        let legacy: Prefs = serde_json::from_str(r#"{"name":"Alex"}"#).unwrap();
        assert_eq!(legacy.theme, ThemePref::Auto);
        assert!(legacy.auto_update);
    }
}
