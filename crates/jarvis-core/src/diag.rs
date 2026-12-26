//! A diagnostics report for bug reports: the setup and recent logs, with keys and personal
//! details removed. EricTechPro's issue template asks for exactly this file, so reports
//! arrive with evidence; isair's in-app reporter showed that reports without it are noise.
//! Redaction follows isair's `redact.py`, plus the key shapes Darling's providers use.

use crate::config::Config;
use regex::Regex;
use std::sync::LazyLock;

static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    let r = |p: &str| Regex::new(p).expect("redaction regex");
    vec![
        // Credentials inside URLs: keep the scheme and host.
        (
            r(r"(?i)\b([a-z][a-z0-9+.-]*://)[^\s/?#@]+@"),
            "${1}[REDACTED]@",
        ),
        (
            r(r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}"),
            "[REDACTED_EMAIL]",
        ),
        (r(r"\bgsk_[A-Za-z0-9]{20,}"), "[REDACTED_GROQ_KEY]"),
        (
            r(r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
            "[REDACTED_ANTHROPIC_KEY]",
        ),
        (
            r(r"\bsk-or-[A-Za-z0-9_-]{20,}"),
            "[REDACTED_OPENROUTER_KEY]",
        ),
        (
            r(r"\bsk-(?:proj-)?[A-Za-z0-9_-]{20,}"),
            "[REDACTED_OPENAI_KEY]",
        ),
        (r(r"\bnvapi-[A-Za-z0-9_-]{20,}"), "[REDACTED_NVIDIA_KEY]"),
        (r(r"\btvly-[A-Za-z0-9_-]{16,}"), "[REDACTED_TAVILY_KEY]"),
        (r(r"\bK[0-9]{10,24}\b"), "[REDACTED_OCR_KEY]"),
        (r(r"(?i)\bapikey\s*[:=]\s*\S+"), "apikey=[REDACTED]"),
        (r(r"\bAIza[0-9A-Za-z_-]{35}"), "[REDACTED_GOOGLE_KEY]"),
        (r(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"), "[REDACTED_AWS_KEY]"),
        (r(r"\bgh[pousr]_[A-Za-z0-9]{36,}"), "[REDACTED_GH_TOKEN]"),
        (
            r(r"\b(?:sk|pk|rk)_(?:live|test)_[A-Za-z0-9]{16,}"),
            "[REDACTED_STRIPE_KEY]",
        ),
        (
            r(r"(?i)authorization:\s*(bearer|basic)\s+\S+"),
            "Authorization: $1 [REDACTED]",
        ),
        (r(r"\beyJ[0-9A-Za-z._-]{20,}"), "[REDACTED_JWT]"),
        (
            r(
                r"(?i)\b(pass(?:word)?|passwd|secret|token|api[_-]?key|(?:refresh|access|id|oauth)_?token|session(?:_?id)?)\s*[:=]\s*\S+",
            ),
            "$1=[REDACTED]",
        ),
        (r(r"\b(?:\d[ -]?){13,19}\b"), "[REDACTED_NUMBER]"),
        (r(r"\b[0-9A-Fa-f]{32,}\b"), "[REDACTED_HEX]"),
    ]
});

/// Masks keys, tokens, emails, card-like numbers and credentials, and replaces the home
/// folder (which carries the user's name) with `~`.
pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    if let Some(home) = dirs::home_dir().map(|h| h.to_string_lossy().into_owned())
        && home.len() > 1
    {
        out = out.replace(&home, "~");
    }
    for (re, with) in RULES.iter() {
        out = re.replace_all(&out, *with).into_owned();
    }
    out
}

fn tail(path: &std::path::Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

fn section(title: &str) -> String {
    format!(
        "\n-------- {title} {}\n",
        "-".repeat(60usize.saturating_sub(title.len()))
    )
}

/// The log file the shell writes (`darling.log` in the data folder).
pub fn log_path(cfg: &Config) -> std::path::PathBuf {
    cfg.data_dir.join("darling.log")
}

async fn cmd(prog: &str, args: &[&str]) -> String {
    let o = crate::sys::run(prog, args, crate::sys::SHORT).await;
    if o.ok {
        o.stdout.trim().to_string()
    } else {
        format!(
            "(unavailable: {})",
            o.stderr.lines().next().unwrap_or("not found")
        )
    }
}

/// The whole report, redacted. `online` and `wake_ready` come from the shell.
pub async fn report(cfg: &Config, online: bool, wake_ready: bool) -> String {
    let p = cfg.prefs().clone();
    let mut out = format!(
        "Darling diagnostics\nVersion: {}\nCreated: {}\n",
        env!("CARGO_PKG_VERSION"),
        chrono::Local::now().format("%Y-%m-%d %H:%M %Z")
    );

    out.push_str(&section("System"));
    if cfg!(windows) {
        out.push_str(&format!(
            "OS: {}\n",
            crate::win::ps("(Get-CimInstance Win32_OperatingSystem).Caption + ' ' + (Get-CimInstance Win32_OperatingSystem).Version", crate::sys::SHORT)
                .await
                .stdout
                .trim()
        ));
    } else if cfg!(target_os = "macos") {
        out.push_str(&format!(
            "OS: macOS {} ({})\n",
            cmd("sw_vers", &["-productVersion"]).await.trim(),
            cmd("uname", &["-m"]).await.trim()
        ));
        #[cfg(target_os = "macos")]
        {
            let tcc = crate::mac::tcc_status().await;
            out.push_str(&format!(
                "TCC permissions: accessibility={} screen_recording={}\n",
                tcc["accessibility"].as_bool().unwrap_or(false),
                tcc["screen_recording"].as_bool().unwrap_or(false)
            ));
        }
    } else {
        out.push_str(&format!("OS: {}\n", cmd("uname", &["-srmo"]).await));
        let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        if let Some(name) = os_release.lines().find(|l| l.starts_with("PRETTY_NAME=")) {
            out.push_str(&format!(
                "Distribution: {}\n",
                name.trim_start_matches("PRETTY_NAME=").trim_matches('"')
            ));
        }
        for var in [
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
            "WAYLAND_DISPLAY",
            "DISPLAY",
        ] {
            out.push_str(&format!(
                "{var}: {}\n",
                std::env::var(var).unwrap_or_else(|_| "-".into())
            ));
        }
        let a11y = cmd(
            "gsettings",
            &[
                "get",
                "org.gnome.desktop.interface",
                "toolkit-accessibility",
            ],
        )
        .await;
        out.push_str(&format!("GNOME toolkit-accessibility: {a11y}\n"));
        let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        if let Some(m) = cpu.lines().find(|l| l.starts_with("model name")) {
            out.push_str(&format!(
                "CPU: {}\n",
                m.split(':').nth(1).unwrap_or("").trim()
            ));
        }
        let flags = cpu.lines().find(|l| l.starts_with("flags")).unwrap_or("");
        out.push_str(&format!(
            "CPU features: avx={} avx2={} sse4_1={}\n",
            flags.contains(" avx "),
            flags.contains(" avx2 "),
            flags.contains(" sse4_1 ")
        ));
    }
    let st = crate::sys::stats().await;
    out.push_str(&format!(
        "RAM: {:.1} / {:.1} GB\n",
        st.ram_used_gb, st.ram_total_gb
    ));
    out.push_str(&format!(
        "Internet: {}\n",
        if online { "online" } else { "offline" }
    ));

    out.push_str(&section("AI providers (names only)"));
    for prov in &cfg.providers {
        out.push_str(&format!(
            "- {}: {}{}\n",
            prov.name,
            prov.model,
            if prov.local { " (local)" } else { "" }
        ));
    }
    if cfg.providers.is_empty() {
        out.push_str("none\n");
    }
    let keys: Vec<&str> = cfg
        .keys
        .iter()
        .filter(|k| k.set)
        .map(|k| k.spec.env)
        .collect();
    out.push_str(&format!(
        "Keys set: {}\n",
        if keys.is_empty() {
            "none".into()
        } else {
            keys.join(", ")
        }
    ));

    out.push_str(&section("Settings"));
    out.push_str(&format!(
        "wake word: {} (ready: {wake_ready}, sensitivity {:?})\nspoken replies: {} ({:?} voice)\nmicrophone: {}\nlanguage: {}\nlearning: {}, proactive: {}, autopilot: {}\n",
        p.wake_word,
        p.wake_sensitivity,
        p.spoken,
        p.voice,
        if p.mic.is_empty() { "system default" } else { &p.mic },
        if p.language.is_empty() { "detect" } else { &p.language },
        p.learning,
        p.proactive,
        p.autopilot
    ));

    out.push_str(&section("Audio and desktop tools"));
    let mics = crate::voice::microphones().await;
    out.push_str(&format!(
        "Microphones: {}\n",
        if mics.is_empty() {
            "none found".to_string()
        } else {
            mics.iter()
                .map(|m| m.name.clone())
                .collect::<Vec<_>>()
                .join("; ")
        }
    ));
    if cfg!(target_os = "macos") {
        for (name, prog, args) in [
            ("ffmpeg", "ffmpeg", &["-version"][..]),
            ("brightness", "brightness", &["-l"][..]),
            ("blueutil", "blueutil", &["--version"][..]),
        ] {
            let v = cmd(prog, args).await;
            out.push_str(&format!("{name}: {}\n", v.lines().next().unwrap_or("")));
        }
    } else if !cfg!(windows) {
        for (name, prog, args) in [
            ("pw-record", "pw-record", &["--version"][..]),
            ("xdotool", "xdotool", &["version"][..]),
            ("wmctrl", "wmctrl", &["-m"][..]),
            ("ffmpeg", "ffmpeg", &["-version"][..]),
        ] {
            let v = cmd(prog, args).await;
            out.push_str(&format!("{name}: {}\n", v.lines().next().unwrap_or("")));
        }
        let gi = cmd(
            "python3",
            &["-c", "import gi; gi.require_version('Atspi','2.0'); from gi.repository import Atspi; print('ok')"],
        )
        .await;
        out.push_str(&format!("AT-SPI for app control: {gi}\n"));
    } else {
        out.push_str(&format!(
            "ffmpeg: {}\n",
            cmd("ffmpeg", &["-version"])
                .await
                .lines()
                .next()
                .unwrap_or("")
        ));
    }

    out.push_str(&section("Recent log"));
    out.push_str(&tail(&log_path(cfg), 300));
    out.push_str(&section("Recent actions"));
    out.push_str(&tail(&cfg.data_dir.join("actions.log"), 80));
    out.push('\n');
    redact(&out)
}

/// A new GitHub issue, pre-filled with the version, the system and a short template.
/// Nothing personal goes in the address; the user attaches the saved report themselves,
/// after reading it (isair/jarvis's issue report, EricTechPro/jarvis's bug template).
pub fn issue_url(report_file: &str) -> String {
    let body = format!(
        "**What happened**\n\n\n**What I expected**\n\n\n**Steps to make it happen again**\n1. \n\n\
         ---\nDarling {} on {} ({}).\n\n\
         Diagnostics: please attach `{report_file}` from your Downloads folder (drag it into this box). \
         Keys, emails and your home folder are already removed; have a look before you attach it.",
        env!("CARGO_PKG_VERSION"),
        crate::agent::os_brief(),
        std::env::consts::ARCH,
    );
    reqwest::Url::parse_with_params(
        &format!("https://github.com/{}/issues/new", crate::update::REPO),
        &[
            ("title", "Problem: "),
            ("body", body.as_str()),
            ("labels", "bug"),
        ],
    )
    .map(String::from)
    .unwrap_or_else(|_| format!("https://github.com/{}/issues/new", crate::update::REPO))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_link_is_prefilled_and_private() {
        let u = issue_url("darling-diagnostics-20261216-1400.log");
        assert!(u.starts_with("https://github.com/kingjethro999/darling/issues/new?title=Problem"));
        assert!(u.contains("darling-diagnostics-20261216-1400.log"));
        assert!(u.contains(env!("CARGO_PKG_VERSION")));
        if let Some(home) = dirs::home_dir() {
            assert!(!u.contains(&*home.to_string_lossy()));
        }
    }

    #[test]
    fn keys_and_personal_details_are_removed() {
        let raw = "GROQ_API_KEY=gsk_abcdefghijklmnopqrstuvwx1234 mail me at someone@example.com \
                   Authorization: Bearer abc.def https://user:pw@host.example/x card 4111 1111 1111 1111 \
                   sk-or-v1-0123456789abcdefghijklmn AIzaSyA0123456789abcdefghijklmnopqrstuv password: hunter2";
        let r = redact(raw);
        for secret in [
            "gsk_abc",
            "someone@example.com",
            "abc.def",
            "user:pw",
            "4111 1111",
            "sk-or-v1",
            "AIzaSy",
            "hunter2",
        ] {
            assert!(!r.contains(secret), "{secret} leaked: {r}");
        }
        assert!(r.contains("https://[REDACTED]@host.example/x"));
        assert!(r.contains("[REDACTED_GROQ_KEY]") || r.contains("GROQ_API_KEY=[REDACTED]"));
        let ocr_redacted = redact("apikey: K1234567890123456789");
        assert!(!ocr_redacted.contains("K1234567890123456789"));
        assert!(ocr_redacted.contains("[REDACTED"));
    }

    #[test]
    fn home_folder_becomes_tilde() {
        if let Some(home) = dirs::home_dir() {
            let p = format!("{}/Desktop/notes.txt", home.display());
            assert_eq!(redact(&p), "~/Desktop/notes.txt");
        }
    }
}

/// Live: `cargo test -p jarvis-core --lib diag::live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    #[tokio::test]
    #[ignore]
    async fn builds_a_report_on_this_machine() {
        let cfg = crate::config::Config::load(None);
        let r = super::report(&cfg, true, true).await;
        println!("{}", r.lines().take(40).collect::<Vec<_>>().join("\n"));
        assert!(r.contains("Darling diagnostics") && r.contains("AI providers"));
    }
}
