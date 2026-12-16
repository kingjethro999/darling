//! Voice shortcuts the user defines: a phrase ("work mode", "movie night") and the steps it
//! runs: open apps, sites or folders, set the volume, control media, press keys, run a
//! command, say something, or hand a request to Darling. A matching phrase runs at once,
//! with no model call, so it works offline too (Priler/jarvis's command packs with fuzzy
//! phrase matching; sukeesh/Jarvis's routines). Kept in `~/.config/darling/shortcuts.json`.
//! Every step goes through the normal tools, so approvals and blocks still apply.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Mutex};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// An app name, a web address or a file/folder path.
    Open(String),
    Say(String),
    Keys(String),
    Volume(u32),
    /// play, pause, toggle, next, previous.
    Media(String),
    /// A shell command (asks first unless read-only, as always).
    Run(String),
    /// Seconds to wait before the next step (at most 10).
    Wait(u32),
    /// A request for Darling itself, run after the other steps.
    Ask(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub phrases: Vec<String>,
    pub steps: Vec<Step>,
}

impl Step {
    /// The tool and arguments a step runs as, or None for say/wait/ask.
    pub fn tool_call(&self, shortcut: &str) -> Option<(&'static str, Value)> {
        Some(match self {
            Step::Open(t) => {
                let t = t.trim();
                if t.starts_with("http://") || t.starts_with("https://") {
                    ("open_url", json!({ "url": t }))
                } else if t.starts_with('/') || t.starts_with('~') || t.contains(":\\") {
                    ("open_path", json!({ "path": t }))
                } else if !t.contains(' ') && t.contains('.') && !t.ends_with('.') {
                    ("open_url", json!({ "url": format!("https://{t}") }))
                } else {
                    ("open_app", json!({ "name": t }))
                }
            }
            Step::Keys(k) => ("press_keys", json!({ "keys": k })),
            Step::Volume(p) => ("set_volume", json!({ "percent": (*p).min(100) })),
            Step::Media(a) => ("media", json!({ "action": a })),
            Step::Run(c) => (
                "run_shell",
                json!({ "command": c, "reason": format!("Shortcut \"{shortcut}\"") }),
            ),
            Step::Say(_) | Step::Wait(_) | Step::Ask(_) => return None,
        })
    }
}

/// Lower case, no punctuation, no "hey darling"/"please" around it, single spaces.
pub fn normalize(text: &str) -> String {
    let t: String = text
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let mut words: Vec<&str> = t.split_whitespace().collect();
    for lead in [
        ["hey", "darling"].as_slice(),
        &["darling"],
        &["ok", "darling"],
        &["please"],
    ] {
        if words.starts_with(lead) {
            words.drain(..lead.len());
        }
    }
    while words.last() == Some(&"please") || words.last() == Some(&"darling") {
        words.pop();
    }
    words.join(" ")
}

/// Character-level similarity, 0.0–1.0 (1 − normalised Levenshtein distance).
pub fn similarity(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    1.0 - prev[b.len()] as f64 / a.len().max(b.len()) as f64
}

/// How close a phrase must be: exact for short ones (so "lights" doesn't fire on
/// "rights"), a few misheard letters for longer ones.
fn threshold(phrase: &str) -> f64 {
    match phrase.chars().count() {
        0..=6 => 1.0,
        7..=14 => 0.86,
        _ => 0.82,
    }
}

pub struct Shortcuts {
    path: PathBuf,
    list: Mutex<Vec<Shortcut>>,
}

impl Shortcuts {
    pub fn load(path: PathBuf) -> Self {
        let list = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Shortcuts {
            path,
            list: Mutex::new(list),
        }
    }

    pub fn all(&self) -> Vec<Shortcut> {
        self.list.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The shortcut a request calls, when the whole request is one of its phrases.
    pub fn matched(&self, text: &str) -> Option<Shortcut> {
        let said = normalize(text);
        if said.is_empty() {
            return None;
        }
        let list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        let mut best: Option<(f64, &Shortcut)> = None;
        for sc in list.iter() {
            for p in &sc.phrases {
                let p = normalize(p);
                if p.is_empty() {
                    continue;
                }
                let score = similarity(&said, &p);
                if score >= threshold(&p) && best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, sc));
                }
            }
        }
        best.map(|(_, sc)| sc.clone())
    }

    fn save(&self, list: &[Shortcut]) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    /// Adds or replaces (by name) a shortcut. Checked: a name, a phrase, a step, and no
    /// phrase already used by another shortcut.
    pub fn put(&self, sc: Shortcut) -> Result<(), String> {
        let sc = Shortcut {
            name: sc.name.trim().to_string(),
            phrases: sc
                .phrases
                .iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !normalize(p).is_empty())
                .collect(),
            steps: sc.steps,
        };
        if sc.name.is_empty() || sc.phrases.is_empty() || sc.steps.is_empty() {
            return Err(
                "A shortcut needs a name, at least one phrase and at least one step.".into(),
            );
        }
        if sc.steps.len() > 20 {
            return Err("At most 20 steps.".into());
        }
        let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        for other in list
            .iter()
            .filter(|o| !o.name.eq_ignore_ascii_case(&sc.name))
        {
            for p in &sc.phrases {
                if other.phrases.iter().any(|q| normalize(q) == normalize(p)) {
                    return Err(format!(
                        "\"{p}\" already runs the shortcut \"{}\".",
                        other.name
                    ));
                }
            }
        }
        let mut next: Vec<Shortcut> = list
            .iter()
            .filter(|o| !o.name.eq_ignore_ascii_case(&sc.name))
            .cloned()
            .collect();
        next.push(sc);
        self.save(&next)?;
        *list = next;
        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<bool, String> {
        let mut list = self.list.lock().unwrap_or_else(|e| e.into_inner());
        let next: Vec<Shortcut> = list
            .iter()
            .filter(|o| !o.name.eq_ignore_ascii_case(name.trim()))
            .cloned()
            .collect();
        if next.len() == list.len() {
            return Ok(false);
        }
        self.save(&next)?;
        *list = next;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "darling-shortcuts-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn work() -> Shortcut {
        Shortcut {
            name: "Work mode".into(),
            phrases: vec!["work mode".into(), "start work".into()],
            steps: vec![
                Step::Open("code".into()),
                Step::Open("github.com".into()),
                Step::Volume(30),
                Step::Say("Work mode on.".into()),
            ],
        }
    }

    #[test]
    fn normalizes_and_matches_fuzzily_but_not_loosely() {
        assert_eq!(normalize("Hey Darling, work mode please!"), "work mode");
        assert!(similarity("kitten", "sitting") > 0.5 && similarity("abc", "abc") == 1.0);
        let path = tmp();
        let s = Shortcuts::load(path.clone());
        s.put(work()).unwrap();
        assert_eq!(s.matched("Work mode.").unwrap().name, "Work mode");
        assert_eq!(
            s.matched("hey darling start work").unwrap().name,
            "Work mode"
        );
        assert_eq!(s.matched("work mod").unwrap().name, "Work mode"); // misheard
        assert!(s.matched("work mode then email Ada").is_none()); // a longer request
        assert!(s.matched("what's the weather").is_none());
        // Survives a restart.
        assert_eq!(Shortcuts::load(path.clone()).all(), vec![work()]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn short_phrases_match_exactly_and_phrases_are_unique() {
        let s = Shortcuts::load(tmp());
        s.put(Shortcut {
            name: "Lights".into(),
            phrases: vec!["lights".into()],
            steps: vec![Step::Run("hue on".into())],
        })
        .unwrap();
        assert!(s.matched("rights").is_none());
        assert!(s.matched("Lights!").is_some());
        let clash = Shortcut {
            name: "Other".into(),
            phrases: vec!["LIGHTS".into()],
            steps: vec![Step::Say("x".into())],
        };
        assert!(s.put(clash).unwrap_err().contains("Lights"));
        assert!(
            s.put(Shortcut {
                name: "x".into(),
                phrases: vec![],
                steps: vec![]
            })
            .is_err()
        );
        assert!(s.remove("lights").unwrap());
        assert!(!s.remove("lights").unwrap());
    }

    #[test]
    fn steps_become_tool_calls() {
        let call = |st: Step| st.tool_call("W").map(|(t, a)| (t, a));
        assert_eq!(call(Step::Open("Firefox".into())).unwrap().0, "open_app");
        assert_eq!(
            call(Step::Open("github.com".into())).unwrap().1["url"],
            "https://github.com"
        );
        assert_eq!(
            call(Step::Open("~/Projects".into())).unwrap().0,
            "open_path"
        );
        assert_eq!(
            call(Step::Open("https://x.org/a".into())).unwrap().0,
            "open_url"
        );
        assert_eq!(call(Step::Volume(150)).unwrap().1["percent"], 100);
        assert_eq!(
            call(Step::Run("ls".into())).unwrap().1["reason"],
            "Shortcut \"W\""
        );
        assert!(call(Step::Say("hi".into())).is_none());
        let v: Vec<Step> =
            serde_json::from_str(r#"[{"open":"slack"},{"wait":2},{"ask":"summarise my email"}]"#)
                .unwrap();
        assert_eq!(v[2], Step::Ask("summarise my email".into()));
    }
}
