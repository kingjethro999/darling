//! Provider API keys the user brings: what each one is for, where to get it free, whether it is
//! set, and saving it to `~/.config/darling/.env` (owner-only permissions). Keys are never
//! returned to the UI in full — only a masked tail.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::{collections::HashMap, path::PathBuf, time::Duration};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// Darling can't think or listen without at least one brain; Groq also transcribes voice.
    Essential,
    Recommended,
    Optional,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct KeySpec {
    pub env: &'static str,
    pub name: &'static str,
    pub purpose: &'static str,
    pub url: &'static str,
    pub tier: Tier,
    /// Expected prefix, used as a quick sanity check.
    pub prefix: Option<&'static str>,
}

pub const CATALOG: &[KeySpec] = &[
    KeySpec {
        env: "GROQ_API_KEY",
        name: "Groq",
        purpose: "Fast main brain and voice transcription. Free tier.",
        url: "https://console.groq.com/keys",
        tier: Tier::Essential,
        prefix: Some("gsk_"),
    },
    KeySpec {
        env: "GEMINI_API_KEY",
        name: "Google Gemini",
        purpose: "Long-context brain (1M tokens), screen reading and a backup voice. Free tier.",
        url: "https://aistudio.google.com/apikey",
        tier: Tier::Recommended,
        prefix: Some("AIza"),
    },
    KeySpec {
        env: "OPENAI_API_KEY",
        name: "OpenAI",
        purpose: "ChatGPT's models as a brain and for screen reading. Paid, billed to your OpenAI account.",
        url: "https://platform.openai.com/api-keys",
        tier: Tier::Optional,
        prefix: Some("sk-"),
    },
    KeySpec {
        env: "ANTHROPIC_API_KEY",
        name: "Anthropic Claude",
        purpose: "Claude as a brain and for screen reading. Paid, billed to your Anthropic account.",
        url: "https://console.anthropic.com/settings/keys",
        tier: Tier::Optional,
        prefix: Some("sk-ant-"),
    },
    KeySpec {
        env: "OPENROUTER_API_KEY",
        name: "OpenRouter",
        purpose: "Powers the deep team (free large-context models for coding and long tasks) and the Fish Audio voice.",
        url: "https://openrouter.ai/settings/keys",
        tier: Tier::Recommended,
        prefix: Some("sk-or-"),
    },
    KeySpec {
        env: "NVIDIA_API_KEY",
        name: "NVIDIA NIM",
        purpose: "Deep-reasoning backup brain (Nemotron). Free credits.",
        url: "https://build.nvidia.com/settings/api-keys",
        tier: Tier::Optional,
        prefix: Some("nvapi-"),
    },
    KeySpec {
        env: "TAVILY_API_KEY",
        name: "Tavily",
        purpose: "Sharper web search with sourced answers (search works without it). 1,000 free searches a month.",
        url: "https://app.tavily.com/home",
        tier: Tier::Optional,
        prefix: Some("tvly-"),
    },
];

pub fn spec(env: &str) -> Option<&'static KeySpec> {
    CATALOG.iter().find(|s| s.env == env)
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

fn mask(value: &str) -> String {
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

/// Saves (or with `None`, removes) a key in the user's key file, owner-readable only.
pub fn save(env: &str, value: Option<&str>) -> Result<()> {
    if spec(env).is_none() {
        bail!("Unknown key {env}");
    }
    if let Some(v) = value
        && (v.trim().is_empty()
            || v.chars()
                .any(|c| c.is_whitespace() || c == '"' || c == '\''))
    {
        bail!("That key contains spaces or quotes. Paste the key itself.");
    }
    write_env(&[(env, value.map(str::trim))])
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

/// Checks a key with the provider where that costs nothing (listing models or key info).
/// Returns Ok(true) when verified, Ok(false) when the provider has no free check.
pub async fn verify(http: &reqwest::Client, env: &str, value: &str) -> Result<bool> {
    let value = value.trim();
    if let Some(p) = spec(env).and_then(|s| s.prefix)
        && !value.starts_with(p)
    {
        bail!(
            "{} keys start with \"{p}\". Check you copied the whole key.",
            spec(env).map_or(env, |s| s.name)
        );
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
        _ => return Ok(false),
    };
    let res = req
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .context("Couldn't reach the provider")?;
    match res.status().as_u16() {
        200..=299 => Ok(true),
        400 | 401 | 403 => bail!("The provider rejected this key."),
        s => bail!("The provider answered HTTP {s}; try again in a moment."),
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
    }

    #[test]
    fn catalog_has_links_and_one_essential() {
        assert!(CATALOG.iter().all(|s| s.url.starts_with("https://")));
        assert_eq!(
            CATALOG.iter().filter(|s| s.tier == Tier::Essential).count(),
            1
        );
    }
}
