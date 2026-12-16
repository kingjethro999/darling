//! Where speech becomes text. Groq's Whisper first (fast, free), then OpenAI's, then a
//! Whisper server on this computer or the user's network: anything that speaks the
//! OpenAI `/audio/transcriptions` API (speaches / faster-whisper-server, whisper.cpp's
//! server, LocalAI). With `DARLING_PREFER_LOCAL` the local one goes first, and with no
//! internet it is the one that answers, so voice keeps working offline (isair/jarvis runs
//! Whisper locally; EricTechPro/jarvis ships an on-device speech model).

use zeroize::Zeroizing;

pub struct Endpoint {
    pub name: &'static str,
    pub base: String,
    key: Option<Zeroizing<String>>,
    pub model: String,
    pub local: bool,
}

impl std::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoint")
            .field("name", &self.name)
            .field("base", &self.base)
            .field("model", &self.model)
            .finish()
    }
}

impl Endpoint {
    pub fn url(&self) -> String {
        format!("{}/audio/transcriptions", self.base.trim_end_matches('/'))
    }
    pub fn key(&self) -> Option<&str> {
        self.key.as_ref().map(|k| k.as_str())
    }
}

/// The transcription services the user has, in the order to try them.
pub fn endpoints(get: &dyn Fn(&str) -> Option<String>) -> Vec<Endpoint> {
    let mut out = vec![];
    if let Some(key) = get("GROQ_API_KEY") {
        out.push(Endpoint {
            name: "groq",
            base: "https://api.groq.com/openai/v1".into(),
            key: Some(Zeroizing::new(key)),
            model: get("GROQ_TRANSCRIPTION_MODEL")
                .unwrap_or_else(|| "whisper-large-v3-turbo".into()),
            local: false,
        });
    }
    // OpenAI's own endpoint only: OPENAI_BASE_URL may point at a chat-only service.
    let openai_base = get("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into());
    if let Some(key) = get("OPENAI_API_KEY")
        && openai_base.contains("api.openai.com")
    {
        out.push(Endpoint {
            name: "openai",
            base: openai_base,
            key: Some(Zeroizing::new(key)),
            model: "whisper-1".into(),
            local: false,
        });
    }
    if let Some(base) = get("LOCAL_STT_BASE_URL") {
        let local = Endpoint {
            name: "local-stt",
            base,
            key: get("LOCAL_STT_API_KEY").map(Zeroizing::new),
            model: get("LOCAL_STT_MODEL").unwrap_or_else(|| "whisper-1".into()),
            local: true,
        };
        if get("DARLING_PREFER_LOCAL").is_some_and(|v| v == "1" || v == "true") {
            out.insert(0, local);
        } else {
            out.push(local);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn eps(vars: &[(&str, &str)]) -> Vec<Endpoint> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        endpoints(&|k| m.get(k).cloned())
    }

    #[test]
    fn order_groq_openai_local_unless_local_preferred() {
        let names = |e: &[Endpoint]| e.iter().map(|x| x.name).collect::<Vec<_>>();
        let all = [
            ("GROQ_API_KEY", "g"),
            ("OPENAI_API_KEY", "o"),
            ("LOCAL_STT_BASE_URL", "http://127.0.0.1:8000/v1/"),
        ];
        let e = eps(&all);
        assert_eq!(names(&e), ["groq", "openai", "local-stt"]);
        assert_eq!(e[2].url(), "http://127.0.0.1:8000/v1/audio/transcriptions");
        assert!(e[2].key().is_none() && e[2].local);
        let mut pref = all.to_vec();
        pref.push(("DARLING_PREFER_LOCAL", "1"));
        assert_eq!(names(&eps(&pref)), ["local-stt", "groq", "openai"]);
        // A non-OpenAI base URL is a chat service; don't send audio there.
        assert!(
            eps(&[
                ("OPENAI_API_KEY", "o"),
                ("OPENAI_BASE_URL", "https://x.ai/v1")
            ])
            .is_empty()
        );
        assert!(!format!("{:?}", e[0]).contains("\"g\""));
    }
}
