//! API keys the user brings: what each one is for, where to get it, whether it is set, and
//! saving it to `~/.config/darling/.env` (owner-only permissions). Keys are never returned
//! to the UI in full, only a masked tail.
//!
//! Two kinds: AI providers (the brains Darling thinks with) and AI tools (web search and
//! page reading services Darling calls on the brain's behalf).

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, time::Duration};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A brain: a chat model provider.
    Provider,
    /// A service the brain uses (search, page reading).
    Tool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// No content filter. Used only while Uncensored mode is on.
    Uncensored,
    Recommended,
    Optional,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct KeySpec {
    pub env: &'static str,
    pub name: &'static str,
    pub purpose: &'static str,
    pub url: &'static str,
    pub kind: Kind,
    pub tier: Tier,
    /// How real keys start (any one of these); empty when the provider uses no fixed prefix.
    pub prefixes: &'static [&'static str],
    /// Other variable names the same key is often exported under, for importing.
    #[serde(skip)]
    pub aliases: &'static [&'static str],
    /// The length range of a real key, for telling keys from placeholders when importing.
    #[serde(skip)]
    pub len: (usize, usize),
}

/// Every key Darling knows, in the order the key sheet lists them: uncensored brains, the
/// recommended free brains (Groq, NVIDIA, OpenRouter, Gemini), paid brains, then AI tools.
pub const CATALOG: &[KeySpec] = &[
    KeySpec {
        env: "OPENUNCENSORED_API_KEY",
        name: "OpenUncensored",
        purpose: "70+ uncensored models (DeepSeek V4.1 Flash, Kimi K3.1 Pro, Ergo, GLM 5.3/5.4) plus uncensored image generation, image editing and image-to-video behind one key. Paid per use. Used while Uncensored mode is on.",
        url: "https://openuncensored.com/credits",
        kind: Kind::Provider,
        tier: Tier::Uncensored,
        prefixes: &["ou-"],
        aliases: &["OU_API_KEY", "OPENUNCENSORED_KEY"],
        len: (20, 200),
    },
    KeySpec {
        env: "VENICE_API_KEY",
        name: "Venice AI",
        purpose: "Uncensored and private: no content filter, models with up to 1M tokens, image and video generation. Paid per use. Used while Uncensored mode is on.",
        url: "https://venice.ai/settings/api",
        kind: Kind::Provider,
        tier: Tier::Uncensored,
        prefixes: &[],
        aliases: &["VENICE_KEY", "VENICE_INFERENCE_KEY"],
        len: (20, 200),
    },
    KeySpec {
        env: "NOTRACK_API_KEY",
        name: "NoTrack",
        purpose: "A second uncensored brain: no content filter, prompts never written to disk, tools supported, 100K tokens. Paid per use, with a small free credit to start.",
        url: "https://notrack.ai/api-keys",
        kind: Kind::Provider,
        tier: Tier::Uncensored,
        prefixes: &["sk-notrack-"],
        aliases: &["NOTRACK_KEY"],
        len: (30, 120),
    },
    KeySpec {
        env: "GROQ_API_KEY",
        name: "Groq",
        purpose: "The fastest brain, and voice transcription. Free tier.",
        url: "https://console.groq.com/keys",
        kind: Kind::Provider,
        tier: Tier::Recommended,
        prefixes: &["gsk_"],
        aliases: &["GROQ_KEY"],
        len: (40, 100),
    },
    KeySpec {
        env: "NVIDIA_API_KEY",
        name: "NVIDIA",
        purpose: "Free endpoints for dozens of large models, many with a 1M-token context: coding, reasoning, video and picture understanding, image generation, translation and predictions from tables.",
        url: "https://build.nvidia.com/settings/api-keys",
        kind: Kind::Provider,
        tier: Tier::Recommended,
        prefixes: &["nvapi-"],
        aliases: &["NVIDIA_NIM_API_KEY", "NGC_API_KEY", "NIM_API_KEY"],
        len: (50, 110),
    },
    KeySpec {
        env: "OPENROUTER_API_KEY",
        name: "OpenRouter",
        purpose: "Hundreds of models behind one key, free ones included, and the Fish Audio voice. Free models slow down or refuse requests when they're busy.",
        url: "https://openrouter.ai/settings/keys",
        kind: Kind::Provider,
        tier: Tier::Recommended,
        prefixes: &["sk-or-"],
        aliases: &["OPENROUTER_KEY"],
        len: (40, 120),
    },
    KeySpec {
        env: "GEMINI_API_KEY",
        name: "Google Gemini",
        purpose: "Long-context brain (1M tokens), screen reading and a backup voice. Free tier.",
        url: "https://aistudio.google.com/apikey",
        kind: Kind::Provider,
        tier: Tier::Recommended,
        prefixes: &["AIza", "AQ."],
        aliases: &[
            "GOOGLE_API_KEY",
            "GOOGLE_GENERATIVE_AI_API_KEY",
            "GOOGLE_AI_API_KEY",
            "GEMINI_KEY",
        ],
        len: (30, 120),
    },
    KeySpec {
        env: "OPENAI_API_KEY",
        name: "OpenAI",
        purpose: "ChatGPT's models as a brain and for screen reading. Paid, billed to your OpenAI account.",
        url: "https://platform.openai.com/api-keys",
        kind: Kind::Provider,
        tier: Tier::Optional,
        prefixes: &["sk-"],
        aliases: &[],
        len: (40, 250),
    },
    KeySpec {
        env: "ANTHROPIC_API_KEY",
        name: "Anthropic Claude",
        purpose: "Claude as a brain and for screen reading. Paid, billed to your Anthropic account.",
        url: "https://console.anthropic.com/settings/keys",
        kind: Kind::Provider,
        tier: Tier::Optional,
        prefixes: &["sk-ant-"],
        aliases: &["CLAUDE_API_KEY"],
        len: (60, 250),
    },
    KeySpec {
        env: "TAVILY_API_KEY",
        name: "Tavily",
        purpose: "Web search with sourced answers. 1,000 free searches a month.",
        url: "https://app.tavily.com/home",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &["tvly-"],
        aliases: &[],
        len: (30, 90),
    },
    KeySpec {
        env: "FIRECRAWL_API_KEY",
        name: "Firecrawl",
        purpose: "Search with full page text, and reading pages that only work in a browser. Free credits every month.",
        url: "https://www.firecrawl.dev/app/api-keys",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &["fc-"],
        aliases: &[],
        len: (30, 70),
    },
    KeySpec {
        env: "EXA_API_KEY",
        name: "Exa",
        purpose: "Search by meaning: finds papers, companies and pages keyword search misses. Free credits to start.",
        url: "https://dashboard.exa.ai/api-keys",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &[],
        aliases: &["EXA_KEY"],
        len: (30, 90),
    },
    KeySpec {
        env: "JINA_API_KEY",
        name: "Jina",
        purpose: "Reads any page or PDF as clean text, and searches with each result's text. Free tokens to start.",
        url: "https://jina.ai/api-dashboard/key-manager",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &["jina_"],
        aliases: &["JINA_AI_API_KEY"],
        len: (40, 110),
    },
    KeySpec {
        env: "YOU_API_KEY",
        name: "You.com",
        purpose: "Web and news search with long snippets, and page reading. Free credits to start.",
        url: "https://you.com/platform/api-keys",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &["ydc-"],
        aliases: &["YDC_API_KEY", "YOUCOM_API_KEY"],
        len: (30, 110),
    },
    KeySpec {
        env: "TINYFISH_API_KEY",
        name: "TinyFish",
        purpose: "Fast web search and page reading made for AI agents. Free tier.",
        url: "https://agent.tinyfish.ai/api-keys",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &["sk-tinyfish-"],
        aliases: &[],
        len: (30, 90),
    },
    KeySpec {
        env: "ZENROWS_API_KEY",
        name: "ZenRows",
        purpose: "Reads JavaScript-rendered and anti-bot protected pages as Markdown. Free trial credits.",
        url: "https://app.zenrows.com/builder",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &[],
        aliases: &["ZENROWS_KEY"],
        len: (30, 80),
    },
    KeySpec {
        env: "OCR_API_KEY",
        name: "OCR.space",
        purpose: "Built-in free OCR works out of the box for text-only models and scanned PDFs. Get a Pro or Premium key at ocr.space/ocrapi to override the built-in key and unlock higher limits.",
        url: "https://ocr.space/ocrapi",
        kind: Kind::Tool,
        tier: Tier::Optional,
        prefixes: &[],
        aliases: &["OCRSPACE_API_KEY", "OCR_SPACE_API_KEY"],
        len: (10, 64),
    },
];

pub fn spec(env: &str) -> Option<&'static KeySpec> {
    CATALOG.iter().find(|s| s.env == env)
}

impl KeySpec {
    /// Whether `value` starts the way this provider's keys do (always true without a prefix).
    pub fn prefix_ok(&self, value: &str) -> bool {
        self.prefixes.is_empty() || self.prefixes.iter().any(|p| value.starts_with(p))
    }
}

/// The user's own key file: `~/.config/darling/.env`.
pub fn user_env_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("darling")
        .join(".env")
}

#[derive(Debug, Serialize)]
pub struct KeyStatus {
    #[serde(flatten)]
    pub spec: KeySpec,
    pub set: bool,
    /// Last four characters, e.g. "…x9Qa".
    pub hint: Option<String>,
}

/// "…" and the last four characters of a key: enough to recognise it, useless to anyone else.
pub fn mask(value: &str) -> String {
    let tail: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

/// Status of every catalog key, given the merged environment Darling loaded at startup.
pub fn status(vars: &HashMap<String, String>) -> Vec<KeyStatus> {
    CATALOG
        .iter()
        .map(|s| {
            let v = vars.get(s.env).filter(|v| !v.trim().is_empty());
            KeyStatus {
                spec: *s,
                set: v.is_some(),
                hint: v.map(|v| mask(v)),
            }
        })
        .collect()
}

/// Rewrites `text` (a .env file) so `env` holds `value` (or is removed when `value` is None),
/// keeping every other line and comment untouched.
pub fn upsert(text: &str, env: &str, value: Option<&str>) -> String {
    let mut out = Vec::new();
    let mut done = false;
    for line in text.lines() {
        let key = line
            .trim_start()
            .strip_prefix("export ")
            .unwrap_or(line.trim_start());
        let is_target = key.split_once('=').is_some_and(|(k, _)| k.trim() == env);
        if is_target {
            if let (Some(v), false) = (value, done) {
                out.push(format!("{env}={v}"));
                done = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if let (Some(v), false) = (value, done) {
        out.push(format!("{env}={v}"));
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// Checks a value is shaped like a key: no spaces or quotes, not empty.
fn clean_key(v: &str) -> Result<&str> {
    let v = v.trim();
    if v.is_empty()
        || v.chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'')
    {
        bail!("That key contains spaces or quotes. Paste the key itself.");
    }
    Ok(v)
}

/// Saves (or with `None`, removes) a key in the user's key file, owner-readable only.
pub fn save(env: &str, value: Option<&str>) -> Result<()> {
    save_many(&[(env, value)])
}

/// Saves several keys in one atomic write (an import from this computer).
pub fn save_many(entries: &[(&str, Option<&str>)]) -> Result<()> {
    let mut clean = Vec::with_capacity(entries.len());
    for (env, value) in entries {
        if spec(env).is_none() {
            bail!("Unknown key {env}");
        }
        clean.push((*env, value.map(clean_key).transpose()?));
    }
    write_env(&clean)
}

/// Rewrites several entries of the user's key file at once (atomic, owner-only).
fn write_env(entries: &[(&str, Option<&str>)]) -> Result<()> {
    let path = user_env_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut next = std::fs::read_to_string(&path).unwrap_or_default();
    for (env, value) in entries {
        next = upsert(&next, env, *value);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, next).context("writing key file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &path).context("saving key file")?;
    Ok(())
}

// ------------------------------------------------------------------ local models

/// A local model server that answered, with the models it has.
#[derive(Debug, Serialize)]
pub struct LocalServer {
    pub name: String,
    pub base: String,
    pub models: Vec<String>,
}

/// Model names from Ollama's `/api/tags` or an OpenAI-style `/v1/models` listing.
pub fn parse_models(body: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = body["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["name"].as_str().or(m["model"].as_str()))
        .chain(
            body["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m["id"].as_str()),
        )
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Asks each known local server (Ollama, LM Studio, llama.cpp) for its models; servers
/// that aren't running are left out. Takes about a second at most.
pub async fn local_servers(http: &reqwest::Client) -> Vec<LocalServer> {
    let probes = crate::config::LOCAL_SERVERS
        .iter()
        .map(|(name, base, list)| async move {
            let r = http
                .get(*list)
                .timeout(Duration::from_millis(1_200))
                .send()
                .await
                .ok()?;
            let body: serde_json::Value = r.error_for_status().ok()?.json().await.ok()?;
            Some(LocalServer {
                name: name.to_string(),
                base: base.to_string(),
                models: parse_models(&body),
            })
        });
    futures_util::future::join_all(probes)
        .await
        .into_iter()
        .flatten()
        .collect()
}

fn clean_setting(what: &str, v: &str) -> Result<String> {
    let v = v.trim();
    if v.is_empty()
        || v.chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '\'')
    {
        bail!("{what} can't be empty or contain spaces or quotes.");
    }
    Ok(v.to_string())
}

/// Saves the user's local model: an OpenAI-compatible server address and a model name,
/// optionally a key, a vision model, the context size and whether to prefer it.
pub fn save_local(
    base: &str,
    model: &str,
    api_key: Option<&str>,
    vision: Option<&str>,
    context: Option<u32>,
    prefer: bool,
) -> Result<()> {
    let base = clean_setting("The server address", base)?;
    let url = reqwest::Url::parse(&base)
        .map_err(|_| anyhow::anyhow!("That server address isn't a URL."))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("The server address must start with http:// or https://.");
    }
    let model = clean_setting("The model name", model)?;
    let key = api_key
        .filter(|k| !k.trim().is_empty())
        .map(|k| clean_setting("The key", k))
        .transpose()?;
    let vision = vision
        .filter(|k| !k.trim().is_empty())
        .map(|k| clean_setting("The vision model", k))
        .transpose()?;
    let context = context.map(|c| c.clamp(2_000, 1_000_000).to_string());
    write_env(&[
        ("LOCAL_LLM_BASE_URL", Some(base.trim_end_matches('/'))),
        ("LOCAL_LLM_MODEL", Some(&model)),
        ("LOCAL_LLM_API_KEY", key.as_deref()),
        ("LOCAL_LLM_VISION_MODEL", vision.as_deref()),
        ("LOCAL_LLM_CONTEXT", context.as_deref()),
        ("DARLING_PREFER_LOCAL", prefer.then_some("1")),
    ])
}

/// Forgets the local model.
pub fn remove_local() -> Result<()> {
    write_env(&[
        ("LOCAL_LLM_BASE_URL", None),
        ("LOCAL_LLM_MODEL", None),
        ("LOCAL_LLM_API_KEY", None),
        ("LOCAL_LLM_VISION_MODEL", None),
        ("LOCAL_LLM_CONTEXT", None),
        ("DARLING_PREFER_LOCAL", None),
    ])
}

/// What a provider said about a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// The provider accepted it.
    Works,
    /// The key can't be right: wrong shape, or the provider refused it. Says why.
    Refused(String),
    /// The provider has no free check; the key is tested on first use.
    NoFreeCheck,
    /// The provider couldn't be asked just now. Says why.
    Unreachable(String),
}

/// Checks a key with the provider where that costs nothing (listing models, key info or
/// usage).
pub async fn check(http: &reqwest::Client, env: &str, value: &str) -> Check {
    let value = value.trim();
    let Some(s) = spec(env) else {
        return Check::Refused(format!("Unknown key {env}"));
    };
    if !s.prefix_ok(value) {
        return Check::Refused(format!(
            "{} keys start with \"{}\". Check you copied the whole key.",
            s.name,
            s.prefixes.join("\" or \"")
        ));
    }
    let req = match env {
        "GROQ_API_KEY" => http
            .get("https://api.groq.com/openai/v1/models")
            .bearer_auth(value),
        "GEMINI_API_KEY" => http
            .get("https://generativelanguage.googleapis.com/v1beta/models")
            .header("x-goog-api-key", value),
        "OPENROUTER_API_KEY" => http
            .get("https://openrouter.ai/api/v1/key")
            .bearer_auth(value),
        "OPENAI_API_KEY" => http
            .get("https://api.openai.com/v1/models")
            .bearer_auth(value),
        "ANTHROPIC_API_KEY" => http
            .get("https://api.anthropic.com/v1/models")
            .header("x-api-key", value)
            .header("anthropic-version", "2023-06-01"),
        // NVIDIA's model list is public; its function list needs a valid key.
        "NVIDIA_API_KEY" => http
            .get("https://api.nvcf.nvidia.com/v2/nvcf/functions?visibility=public")
            .bearer_auth(value),
        "OPENUNCENSORED_API_KEY" => http
            .get("https://api.openuncensored.com/v1/credits")
            .bearer_auth(value),
        "VENICE_API_KEY" => http
            .get("https://api.venice.ai/api/v1/api_keys/rate_limits")
            .bearer_auth(value),
        "NOTRACK_API_KEY" => http
            .get("https://api.notrack.ai/v1/models")
            .bearer_auth(value),
        "TAVILY_API_KEY" => http.get("https://api.tavily.com/usage").bearer_auth(value),
        "FIRECRAWL_API_KEY" => http
            .get("https://api.firecrawl.dev/v2/team/credit-usage")
            .bearer_auth(value),
        _ => return Check::NoFreeCheck,
    };
    let res = match req.timeout(Duration::from_secs(12)).send().await {
        Ok(r) => r,
        Err(e) => return Check::Unreachable(format!("Couldn't reach the provider: {e}")),
    };
    match res.status().as_u16() {
        200..=299 => Check::Works,
        400 | 401 | 403 => Check::Refused("The provider rejected this key.".into()),
        s => Check::Unreachable(format!(
            "The provider answered HTTP {s}; try again in a moment."
        )),
    }
}

/// [`check`] as a result: Ok(true) when verified, Ok(false) when the provider has no free
/// check, and an error saying why otherwise.
pub async fn verify(http: &reqwest::Client, env: &str, value: &str) -> Result<bool> {
    match check(http, env, value).await {
        Check::Works => Ok(true),
        Check::NoFreeCheck => Ok(false),
        Check::Refused(why) | Check::Unreachable(why) => bail!(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_replaces_adds_and_removes() {
        let f = "# my keys\nGROQ_API_KEY=old\nexport OTHER=1\n";
        assert_eq!(
            upsert(f, "GROQ_API_KEY", Some("new")),
            "# my keys\nGROQ_API_KEY=new\nexport OTHER=1\n"
        );
        assert_eq!(
            upsert(f, "TAVILY_API_KEY", Some("t")),
            "# my keys\nGROQ_API_KEY=old\nexport OTHER=1\nTAVILY_API_KEY=t\n"
        );
        assert_eq!(
            upsert(f, "GROQ_API_KEY", None),
            "# my keys\nexport OTHER=1\n"
        );
        assert_eq!(upsert("", "GROQ_API_KEY", Some("k")), "GROQ_API_KEY=k\n");
        // Duplicate entries collapse to one.
        assert_eq!(upsert("A=1\nA=2\n", "A", Some("3")), "A=3\n");
    }

    #[test]
    fn status_masks_values() {
        let vars = HashMap::from([("GROQ_API_KEY".to_string(), "gsk_abcdefWXYZ".to_string())]);
        let s = status(&vars);
        let groq = s.iter().find(|k| k.spec.env == "GROQ_API_KEY").unwrap();
        assert!(groq.set);
        assert_eq!(groq.hint.as_deref(), Some("…WXYZ"));
        assert!(
            !s.iter()
                .find(|k| k.spec.env == "TAVILY_API_KEY")
                .unwrap()
                .set
        );
        assert!(
            !serde_json::to_string(&s).unwrap().contains("gsk_abcdef"),
            "full key must never serialize"
        );
    }

    #[test]
    fn rejects_unknown_and_malformed() {
        assert!(save("NOT_A_KEY", Some("x")).is_err());
        assert!(save("GROQ_API_KEY", Some("two words")).is_err());
        assert!(save_many(&[("GROQ_API_KEY", Some("ok")), ("NOPE", Some("x"))]).is_err());
    }

    #[test]
    fn reads_ollama_and_openai_model_lists() {
        let ollama = serde_json::json!({"models":[{"name":"qwen3:8b"},{"name":"llama3.2:3b"}]});
        assert_eq!(parse_models(&ollama), vec!["llama3.2:3b", "qwen3:8b"]);
        let lms = serde_json::json!({"data":[{"id":"google/gemma-4-12b"}]});
        assert_eq!(parse_models(&lms), vec!["google/gemma-4-12b"]);
        assert!(save_local("ftp://x", "m", None, None, None, false).is_err());
        assert!(
            save_local(
                "http://127.0.0.1:11434/v1",
                "two words",
                None,
                None,
                None,
                false
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn prefix_check_runs_before_network() {
        let http = reqwest::Client::new();
        let e = verify(&http, "GROQ_API_KEY", "sk-wrong").await.unwrap_err();
        assert!(e.to_string().contains("gsk_"));
        let e = verify(&http, "OPENUNCENSORED_API_KEY", "sk-wrong")
            .await
            .unwrap_err();
        assert!(e.to_string().contains("ou-"));
        let e = verify(&http, "GEMINI_API_KEY", "nope").await.unwrap_err();
        assert!(e.to_string().contains("\"AIza\" or \"AQ.\""), "{e}");
    }

    #[test]
    fn catalog_order_and_links() {
        assert!(CATALOG.iter().all(|s| s.url.starts_with("https://")));
        let envs = |tier: Tier, kind: Kind| -> Vec<&str> {
            CATALOG
                .iter()
                .filter(|s| s.tier == tier && s.kind == kind)
                .map(|s| s.env)
                .collect()
        };
        assert_eq!(
            envs(Tier::Uncensored, Kind::Provider),
            [
                "OPENUNCENSORED_API_KEY",
                "VENICE_API_KEY",
                "NOTRACK_API_KEY"
            ]
        );
        assert_eq!(
            envs(Tier::Recommended, Kind::Provider),
            [
                "GROQ_API_KEY",
                "NVIDIA_API_KEY",
                "OPENROUTER_API_KEY",
                "GEMINI_API_KEY"
            ]
        );
        assert_eq!(
            CATALOG.iter().filter(|s| s.kind == Kind::Tool).count(),
            8,
            "Tavily, Firecrawl, Exa, Jina, You.com, TinyFish, ZenRows and OCR.space"
        );
        // Providers come before tools, so the sheet can list them in catalog order.
        let first_tool = CATALOG.iter().position(|s| s.kind == Kind::Tool).unwrap();
        assert!(CATALOG[first_tool..].iter().all(|s| s.kind == Kind::Tool));
        // A key is recognised by its own prefix, not a shorter one shared with another.
        assert!(spec("NOTRACK_API_KEY").unwrap().prefix_ok("sk-notrack-abc"));
        assert!(
            spec("OPENROUTER_API_KEY")
                .unwrap()
                .prefix_ok("sk-or-v1-abc")
        );
        assert!(!spec("GROQ_API_KEY").unwrap().prefix_ok("sk-or-v1-abc"));
        assert!(spec("EXA_API_KEY").unwrap().prefix_ok("anything"));
    }

    #[test]
    fn mask_keeps_only_the_tail() {
        assert_eq!(mask("gsk_secretABCD"), "…ABCD");
        assert_eq!(mask("ab"), "…ab");
    }
}
