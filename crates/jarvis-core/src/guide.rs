//! Darling's own manual, built in: `docs/GUIDE.md` compiled into the binary, so "how do I
//! set up email?" or "what can you do?" is answered from the real guide, not from the
//! model's guesses (EricTechPro's about_jarvis, isair's onboarding issue #5).

/// The setup and usage guide, as shipped with this version.
pub const GUIDE: &str = include_str!("../../../docs/GUIDE.md");

/// Most characters returned for one question: enough for two sections.
const MAX_CHARS: usize = 7_000;

/// The guide split at its `## ` headings: (heading, body including sub-headings).
pub fn sections() -> Vec<(&'static str, &'static str)> {
    let mut out = vec![];
    let mut current: Option<(&'static str, usize)> = None;
    let mut pos = 0;
    for line in GUIDE.split_inclusive('\n') {
        if let Some(h) = line.strip_prefix("## ") {
            if let Some((title, start)) = current {
                out.push((title, GUIDE[start..pos].trim()));
            }
            current = Some((h.trim(), pos + line.len()));
        }
        pos += line.len();
    }
    if let Some((title, start)) = current {
        out.push((title, GUIDE[start..].trim()));
    }
    out
}

fn words(text: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "you", "your", "how", "what", "can", "does", "with", "that", "this",
        "darling", "use", "using", "about", "tell", "there", "have", "into",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !STOP.contains(w))
        .map(str::to_string)
        .collect()
}

/// The sections that best answer `topic`, best first. Headings count three times a body
/// mention; an empty topic or no match returns the table of contents plus "What you can ask".
pub fn lookup(topic: &str) -> Vec<(&'static str, &'static str)> {
    let all = sections();
    let q = words(topic);
    let mut scored: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .map(|(i, (title, body))| {
            let t = title.to_lowercase();
            let b = body.to_lowercase();
            let score = q
                .iter()
                .map(|w| {
                    // Prefix match so "install" finds "installing", "email" finds "emails".
                    let stem = &w[..w.len().min(6)];
                    3 * usize::from(t.contains(stem)) + b.matches(stem).count().min(5)
                })
                .sum();
            (score, i)
        })
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let picked: Vec<usize> = if scored.is_empty() {
        all.iter()
            .position(|(t, _)| t.starts_with("What you can ask"))
            .into_iter()
            .collect()
    } else {
        scored.iter().take(2).map(|(_, i)| *i).collect()
    };
    let mut out = vec![];
    let mut used = 0;
    for i in picked {
        let (t, b) = all[i];
        if used + b.len() > MAX_CHARS && !out.is_empty() {
            break;
        }
        used += b.len();
        out.push((t, b));
    }
    out
}

/// Section headings, for the model to know what else it can look up.
pub fn contents() -> Vec<&'static str> {
    sections().into_iter().map(|(t, _)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_has_the_sections_users_ask_about() {
        let c = contents();
        for want in [
            "Install",
            "First run",
            "Talking to Darling",
            "What you can ask",
            "Settings",
            "Troubleshooting",
        ] {
            assert!(
                c.iter().any(|t| t.starts_with(want)),
                "missing section {want}"
            );
        }
    }

    #[test]
    fn lookup_finds_the_right_section() {
        assert_eq!(
            lookup("how do I set up email with gmail")[0].0,
            "Email and cloud storage"
        );
        assert_eq!(lookup("install on windows")[0].0, "Install");
        assert!(
            lookup("it doesn't hear the wake word, mic problem")
                .iter()
                .any(|(t, _)| *t == "Troubleshooting")
        );
        // Nothing specific: the capabilities tour.
        assert_eq!(lookup("")[0].0, "What you can ask");
        assert!(lookup("zzqx")[0].1.contains("Open Firefox"));
        let total: usize = lookup("settings microphone wake")
            .iter()
            .map(|(_, b)| b.len())
            .sum();
        assert!(total <= MAX_CHARS + 4_000);
    }
}
