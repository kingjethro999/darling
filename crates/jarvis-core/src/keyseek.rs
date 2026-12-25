//! Finding the user's API keys already on this computer ("auto seeking"), so they don't
//! have to paste each one. Looked at, in order: Darling's own environment, shell startup
//! files, other AI agents' settings and `.env` files, and `.env` files in the folders
//! projects usually live in. Only plain-text settings files are read; key stores,
//! browser profiles, SSH keys, other agents' login files and databases never are.
//!
//! A line counts when its variable name is one Darling knows (or a known alias, such as
//! `GOOGLE_API_KEY` for Gemini) or its value starts the way only one provider's keys start
//! (`nvapi-`, `gsk_`, `sk-or-`…), and the value looks like a real key: the right length,
//! no spaces, no `${VAR}` reference, no placeholder ("your-key-here").
//!
//! Values never leave this module except to be saved to the user's own key file: what the
//! HUD and the terminal see is [`Found`] without its value (name, where it was, the last
//! four characters and the length). The AI never sees any of it.

use crate::keys::{self, CATALOG, KeySpec};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

/// One key found on this computer.
#[derive(Clone, Serialize)]
pub struct Found {
    pub id: usize,
    /// The variable Darling saves it as (`GEMINI_API_KEY`).
    pub env: &'static str,
    /// The provider or tool ("Google Gemini").
    pub name: &'static str,
    /// The name it was found under, when different (`GOOGLE_API_KEY`).
    pub var: String,
    /// Where it was found: "environment" or a path with the home folder as `~`.
    pub source: String,
    /// More places holding the same key.
    pub also: usize,
    /// "…ABCD".
    pub hint: String,
    pub len: usize,
    /// Darling already uses this exact key.
    pub saved: bool,
    /// When the file was last changed (seconds since 1970); newer keys are usually current.
    pub modified: Option<u64>,
    #[serde(skip)]
    pub value: Zeroizing<String>,
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Found({} {} at {})", self.env, self.hint, self.source)
    }
}

/// What a scan found, and how much it looked at.
#[derive(Debug, Default, Serialize)]
pub struct Scan {
    pub found: Vec<Found>,
    pub files: usize,
}

/// Files and folders never read: key stores, login files, browser data, SSH, databases.
const NEVER: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".password-store",
    "keyrings",
    ".pki",
    ".mozilla",
    "google-chrome",
    "chromium",
    "BraveSoftware",
    "microsoft-edge",
    "auth.json",
    "credentials",
    "credentials.json",
    "token.json",
    "tokens.json",
    "oauth",
    "Cookies",
    "Login Data",
];

/// Folders skipped while walking for project `.env` files.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".hg",
    "venv",
    ".venv",
    "env",
    "__pycache__",
    "dist",
    "build",
    "vendor",
    ".cache",
    ".next",
    ".nuxt",
    ".gradle",
    "Pods",
    "DerivedData",
    "site-packages",
];

/// Shell startup files (Linux, macOS) and PowerShell profiles (Windows).
const SHELL_FILES: &[&str] = &[
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".envrc",
    ".env",
    ".config/fish/config.fish",
    "Documents/PowerShell/Microsoft.PowerShell_profile.ps1",
    "Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1",
];

/// Other AI agents' settings folders: their `.env` and settings files are read (their
/// login files never are, see [`NEVER`]).
const AGENT_DIRS: &[&str] = &[
    ".hermes",
    ".openclaw",
    ".clawdbot",
    ".codex",
    ".claude",
    ".gemini",
    ".continue",
    ".cursor",
    ".aider",
    ".config/opencode",
    ".config/aichat",
    ".config/fabric",
    ".config/goose",
    ".config/llm",
    ".config/crush",
    ".config/zed",
];

/// Settings files read inside an agent folder, besides `.env` files.
const AGENT_FILES: &[&str] = &[
    "config.yaml",
    "config.yml",
    "config.toml",
    "config.json",
    "settings.json",
    ".aider.conf.yml",
];

/// Folders where projects (and their `.env` files) usually live, walked a few levels deep.
const PROJECT_ROOTS: &[&str] = &[
    "Desktop",
    "Documents",
    "Projects",
    "projects",
    "Code",
    "code",
    "dev",
    "Dev",
    "Developer",
    "src",
    "repos",
    "workspace",
    "work",
    "git",
    "github",
    "sites",
];
const PROJECT_DEPTH: usize = 4;
/// Most directory entries looked at while walking, so a huge home folder stays quick.
const WALK_BUDGET: usize = 40_000;
/// Larger files aren't settings files.
const MAX_FILE: u64 = 256 * 1024;

/// Placeholder text that marks an example value, not a key.
const PLACEHOLDERS: &[&str] = &[
    "your",
    "xxxx",
    "example",
    "placeholder",
    "changeme",
    "replace",
    "insert",
    "dummy",
    "fake",
    "sample",
    "redacted",
    "...",
    "…",
    "<",
    ">",
    "${",
    "$(",
    "%",
];

/// Prefixes other services share: every Google API key (Maps, Firebase, YouTube) starts
/// `AIza`, and many services' keys start `sk-`. They count only under a known name.
const SHARED_PREFIXES: &[&str] = &["AIza", "sk-"];

/// Values starting like this belong to exactly one provider, whatever they're named.
/// The longest match wins, so `sk-or-` beats a shorter prefix.
fn by_prefix(value: &str) -> Option<&'static KeySpec> {
    let mut best: Option<(&'static KeySpec, usize)> = None;
    for s in CATALOG {
        for p in s.prefixes.iter().filter(|p| !SHARED_PREFIXES.contains(p)) {
            if value.starts_with(p) && best.is_none_or(|(_, l)| p.len() > l) {
                best = Some((s, p.len()));
            }
        }
    }
    best.map(|(s, _)| s)
}

fn by_name(name: &str) -> Option<&'static KeySpec> {
    CATALOG
        .iter()
        .find(|s| s.env == name || s.aliases.contains(&name))
}

/// A value that looks like a real key for `spec`.
pub fn plausible(spec: &KeySpec, value: &str) -> bool {
    let (min, max) = spec.len;
    let lower = value.to_ascii_lowercase();
    let distinct = {
        let mut c: Vec<char> = value.chars().collect();
        c.sort_unstable();
        c.dedup();
        c.len()
    };
    (min..=max).contains(&value.len())
        && spec.prefix_ok(value)
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:+/=".contains(c))
        && !PLACEHOLDERS.iter().any(|p| lower.contains(p))
        && distinct >= 10
}

/// Splits a settings line into (name, value) for every assignment style Darling reads:
/// `NAME=v`, `export NAME="v"`, fish `set -gx NAME v`, PowerShell `$env:NAME = "v"`,
/// YAML `NAME: v` and JSON `"NAME": "v"`.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let l = line.trim();
    if l.starts_with('#') || l.starts_with("//") {
        return None;
    }
    let l = l
        .strip_prefix("export ")
        .or_else(|| l.strip_prefix("setx "))
        .unwrap_or(l)
        .trim_start();
    // fish: set [-gx|-Ux|…] NAME value
    if let Some(rest) = l.strip_prefix("set ") {
        let mut parts = rest.split_whitespace().skip_while(|p| p.starts_with('-'));
        let name = parts.next()?;
        let value = parts.next()?;
        return Some((name, unquote(value)));
    }
    let l = l.strip_prefix("$env:").unwrap_or(l);
    let (name, value) = match (l.find('='), l.find(':')) {
        (Some(e), Some(c)) if c < e => l.split_at(c),
        (Some(e), _) => l.split_at(e),
        (None, Some(c)) => l.split_at(c),
        (None, None) => return None,
    };
    let name = name.trim().trim_matches('"').trim_matches('\'');
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let mut value = value[1..].trim().trim_end_matches(',').trim();
    // An unquoted value ends at a comment.
    if !value.starts_with(['"', '\''])
        && let Some(i) = value.find(" #")
    {
        value = value[..i].trim();
    }
    Some((name, unquote(value)))
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

/// Key-looking tokens in a line whose name Darling doesn't know (a JSON `"apiKey"` field,
/// a URL parameter): only values with a provider's own prefix count.
fn prefixed_tokens(line: &str) -> impl Iterator<Item = (&'static KeySpec, &str)> + '_ {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
        .filter_map(|t| by_prefix(t).map(|s| (s, t)))
}

/// Candidate keys in one settings file's text, as (spec, name it was under, value).
pub fn candidates(text: &str) -> Vec<(&'static KeySpec, String, String)> {
    let mut out = vec![];
    for line in text.lines().take(5_000) {
        if let Some((name, value)) = assignment(line)
            && let Some(spec) = by_name(name).or_else(|| by_prefix(value))
            && plausible(spec, value)
        {
            out.push((spec, name.to_string(), value.to_string()));
            continue;
        }
        for (spec, token) in prefixed_tokens(line) {
            if plausible(spec, token) {
                out.push((spec, spec.env.to_string(), token.to_string()));
            }
        }
    }
    out
}

fn never(path: &Path) -> bool {
    path.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        NEVER.iter().any(|n| c.eq_ignore_ascii_case(n))
    }) || path
        .extension()
        .is_some_and(|e| matches!(e.to_str(), Some("sqlite" | "db" | "lock" | "jsonl")))
}

/// A `.env`-style file (`.env`, `.env.local`, `.dev.vars`), not an example of one.
fn is_env_file(name: &str) -> bool {
    let example = ["example", "sample", "template", "dist", "defaults"]
        .iter()
        .any(|w| name.to_ascii_lowercase().contains(w));
    !example && (name == ".env" || name.starts_with(".env.") || name == ".dev.vars")
}

struct Seeker<'a> {
    home: &'a Path,
    saved: &'a HashMap<String, String>,
    found: Vec<Found>,
    files: usize,
}

impl Seeker<'_> {
    fn add(
        &mut self,
        spec: &'static KeySpec,
        var: String,
        value: String,
        source: String,
        modified: Option<u64>,
    ) {
        if let Some(f) = self
            .found
            .iter_mut()
            .find(|f| f.env == spec.env && *f.value == value)
        {
            f.also += 1;
            return;
        }
        self.found.push(Found {
            id: self.found.len(),
            env: spec.env,
            name: spec.name,
            var: if var == spec.env { String::new() } else { var },
            source,
            also: 0,
            hint: keys::mask(&value),
            len: value.len(),
            saved: self.saved.get(spec.env).is_some_and(|s| *s == value),
            modified,
            value: Zeroizing::new(value),
        });
    }

    fn read(&mut self, path: &Path) {
        if never(path) {
            return;
        }
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        if !meta.is_file() || meta.len() > MAX_FILE {
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        self.files += 1;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        let source = match path.strip_prefix(self.home) {
            Ok(rel) => format!("~/{}", rel.to_string_lossy().replace('\\', "/")),
            Err(_) => path.display().to_string(),
        };
        let text = Zeroizing::new(text);
        for (spec, var, value) in candidates(&text) {
            self.add(spec, var, value, source.clone(), modified);
        }
    }

    /// `.env` files under `dir`, up to `depth` levels, within the walk budget.
    fn walk(&mut self, dir: &Path, depth: usize, budget: &mut usize) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut subdirs = vec![];
        for e in entries.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if depth > 0 && !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                    subdirs.push(e.path());
                }
            } else if kind.is_file() && is_env_file(&name) {
                self.read(&e.path());
            }
        }
        for d in subdirs {
            self.walk(&d, depth - 1, budget);
        }
    }
}

/// Looks for keys in `env` (Darling's own environment) and under `home`. `saved` is what
/// Darling already uses, to mark keys that need no import. Runs in well under a second on
/// a typical home folder; call it off the UI thread.
pub fn scan(home: &Path, env: &HashMap<String, String>, saved: &HashMap<String, String>) -> Scan {
    let mut s = Seeker {
        home,
        saved,
        found: vec![],
        files: 0,
    };
    let mut names: Vec<&String> = env.keys().collect();
    names.sort();
    for name in names {
        let value = &env[name];
        if let Some(spec) = by_name(name)
            && plausible(spec, value.trim())
        {
            s.add(
                spec,
                name.clone(),
                value.trim().to_string(),
                "environment".into(),
                None,
            );
        }
    }
    for f in SHELL_FILES {
        s.read(&home.join(f));
    }
    if let Ok(entries) = std::fs::read_dir(home.join(".config/fish/conf.d")) {
        for e in entries.flatten() {
            s.read(&e.path());
        }
    }
    for dir in AGENT_DIRS {
        let dir = home.join(dir);
        for f in AGENT_FILES {
            s.read(&dir.join(f));
        }
        let mut budget = 2_000;
        s.walk(&dir, 1, &mut budget);
    }
    let mut budget = WALK_BUDGET;
    for root in PROJECT_ROOTS {
        s.walk(&home.join(root), PROJECT_DEPTH, &mut budget);
    }
    Scan {
        found: s.found,
        files: s.files,
    }
}

/// For each key name, the one to import by default: not already saved, the newest file
/// (the environment counts as newest), and accepted by its provider when that was checked
/// (`rejected` holds the ids a provider refused).
pub fn best(found: &[Found], rejected: &[usize]) -> Vec<usize> {
    let mut pick: HashMap<&str, &Found> = found
        .iter()
        .filter(|f| f.saved)
        .map(|f| (f.env, f))
        .collect();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(u64::MAX);
    for f in found.iter().filter(|f| !rejected.contains(&f.id)) {
        let age = |f: &Found| f.modified.unwrap_or(now);
        match pick.get(f.env) {
            Some(p) if p.saved || age(p) >= age(f) => {}
            _ => {
                pick.insert(f.env, f);
            }
        }
    }
    let mut ids: Vec<usize> = pick.values().filter(|f| !f.saved).map(|f| f.id).collect();
    ids.sort_unstable();
    ids
}

/// The user's home folder.
pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(std::env::temp_dir)
}

/// What a provider said about a found key.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The provider accepted it.
    Active,
    /// The provider refused it (expired, revoked, or not its key).
    Rejected,
    /// The provider has no free check; it's tested on first use.
    Unchecked,
    /// The provider couldn't be reached just now.
    Unreachable,
}

/// Checks each found key with its provider where that costs nothing, four at a time.
/// Keys Darling already uses aren't re-checked.
pub async fn check(http: &reqwest::Client, found: &[Found]) -> Vec<Status> {
    let mut out = Vec::with_capacity(found.len());
    for batch in found.chunks(4) {
        out.extend(futures_util::future::join_all(batch.iter().map(|f| status(http, f))).await);
    }
    out
}

async fn status(http: &reqwest::Client, f: &Found) -> Status {
    if f.saved {
        return Status::Active;
    }
    match keys::check(http, f.env, &f.value).await {
        keys::Check::Works => Status::Active,
        keys::Check::NoFreeCheck => Status::Unchecked,
        keys::Check::Refused(_) => Status::Rejected,
        keys::Check::Unreachable(_) => Status::Unreachable,
    }
}

/// One finished scan: the keys, each provider's verdict and the default picks.
pub async fn seek(
    http: &reqwest::Client,
    project_dir: Option<&Path>,
) -> (Scan, Vec<Status>, Vec<usize>) {
    let env: HashMap<String, String> = std::env::vars().collect();
    let saved = crate::config::file_vars(project_dir);
    let home = home();
    let scan = tokio::task::spawn_blocking(move || scan(&home, &env, &saved))
        .await
        .unwrap_or_default();
    let status = check(http, &scan.found).await;
    let rejected: Vec<usize> = status
        .iter()
        .enumerate()
        .filter(|(_, s)| **s == Status::Rejected)
        .map(|(i, _)| i)
        .collect();
    let picks = best(&scan.found, &rejected);
    (scan, status, picks)
}

/// Saves the chosen keys (at most one per key name) to Darling's key file. Returns the
/// names of what was imported.
pub fn import(found: &[Found], ids: &[usize]) -> anyhow::Result<Vec<&'static str>> {
    let mut chosen: Vec<&Found> = vec![];
    for id in ids {
        let Some(f) = found.iter().find(|f| f.id == *id) else {
            anyhow::bail!("That key is no longer available. Look again.");
        };
        if chosen.iter().any(|c| c.env == f.env) {
            anyhow::bail!("Pick one {} key.", f.name);
        }
        chosen.push(f);
    }
    let entries: Vec<(&str, Option<&str>)> = chosen
        .iter()
        .map(|f| (f.env, Some(f.value.as_str())))
        .collect();
    keys::save_many(&entries)?;
    Ok(chosen.iter().map(|f| f.name).collect())
}

/// Exit code of [`import_cli`] when it found keys to import but didn't (no `--yes`, and no
/// terminal to ask in): the installers then ask and run it again with `--yes`.
pub const AWAITING_IMPORT: i32 = 3;

/// `jarvis --import-keys [--yes] [--report FILE]`, for the install scripts: looks for keys,
/// prints what it found (masked), and imports the default picks after asking (or at once
/// with `--yes`). With `--report` the text goes to that file instead of the terminal (a
/// Windows app has no console). Exit codes: 0 done or nothing to import, 1 the keys couldn't
/// be saved, 2 the report couldn't be written, [`AWAITING_IMPORT`].
pub async fn import_cli(args: &[String]) -> i32 {
    use std::io::Write;
    let yes = args.iter().any(|a| a == "--yes");
    let report = args
        .iter()
        .position(|a| a == "--report")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let mut out: Box<dyn Write> = match &report {
        Some(p) => match std::fs::File::create(p) {
            Ok(f) => Box::new(f),
            Err(_) => return 2,
        },
        None => Box::new(std::io::stdout()),
    };
    let http = reqwest::Client::new();
    let (scan, status, picks) = seek(&http, None).await;
    let _ = writeln!(
        out,
        "Looked through {} settings files for AI keys.",
        scan.files
    );
    if scan.found.is_empty() {
        let _ = writeln!(
            out,
            "No keys found. Add them in Darling under Settings > AI Providers."
        );
        return 0;
    }
    for (f, st) in scan.found.iter().zip(&status) {
        let mark = if picks.contains(&f.id) { "+" } else { " " };
        let state = match (f.saved, st) {
            (true, _) => "already in Darling",
            (_, Status::Active) => "works",
            (_, Status::Rejected) => "refused by the provider",
            (_, Status::Unchecked) => "can't be checked for free",
            (_, Status::Unreachable) => "provider unreachable",
        };
        let _ = writeln!(
            out,
            " {mark} {:<17} {} ({} chars)  {:<26} {}",
            f.name, f.hint, f.len, state, f.source
        );
    }
    if picks.is_empty() {
        let _ = writeln!(out, "Nothing new to import.");
        return 0;
    }
    let names: Vec<&str> = picks
        .iter()
        .filter_map(|id| scan.found.iter().find(|f| f.id == *id))
        .map(|f| f.name)
        .collect();
    if !yes {
        use std::io::IsTerminal;
        if !std::io::stdin().is_terminal() {
            let _ = writeln!(out, "Run again with --yes to import: {}.", names.join(", "));
            return AWAITING_IMPORT;
        }
        print!("Import the keys marked + ({})? [Y/n] ", names.join(", "));
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().read_line(&mut answer);
        if answer.trim().to_ascii_lowercase().starts_with('n') {
            let _ = writeln!(out, "Nothing imported.");
            return 0;
        }
    }
    match import(&scan.found, &picks) {
        Ok(done) => {
            let _ = writeln!(
                out,
                "Imported {}. Darling uses them the next time it starts.",
                done.join(", ")
            );
            0
        }
        Err(e) => {
            let _ = writeln!(out, "Couldn't save the keys: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROQ: &str = concat!(
        "gsk",
        "_9fK2mQ7xLp4Rz8Tb1Wc6Yd3Hn5Jv0Ga2Se7Qu4Ix9Ko1Lm6Pn3R"
    );
    const NV: &str = concat!(
        "nvapi",
        "-Ab3dE5gH7jK9mN1pQ3sT5vW7yZ9bC1eF3hJ5kL7nP9qR1tU3wX5zA7cE9gI1"
    );
    const TAVILY: &str = concat!("tvly", "-dev-Q4mZ8kR2xP7vT1nB5wC9yF3h");
    const TAVILY_X: &str = concat!("tvly", "-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx");
    const GOOGLE: &str = concat!("AI", "zaSyB4k9Xq2mR7tP1vN8cW3yZ5hJ6dF0gL1sQ");
    const OPENROUTER: &str = concat!(
        "sk-or",
        "-v1-0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0"
    );
    const OPENAI_PROJ: &str = concat!(
        "sk-proj",
        "-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    );
    const VERTEX: &str = concat!("AQ", ".Ab8RN6Lx2mQ9vT4kP7sW1cY5zH3jF0gD");
    const FIRECRAWL: &str = concat!("fc", "-0a1b2c3d4e5f60718293a4b5c6d7e8f9");
    const JINA: &str = concat!("jina", "_0a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071");

    #[test]
    fn reads_every_assignment_style() {
        let text = format!(
            "# keys\nexport GROQ_API_KEY=\"{GROQ}\"\nset -gx NVIDIA_API_KEY {NV}\n$env:TAVILY_API_KEY = \"{TAVILY}\"\n  \"GOOGLE_API_KEY\": \"{GOOGLE}\",\nOPENROUTER_API_KEY: {OPENROUTER} # mine\n"
        );
        let got: Vec<(&str, String)> = candidates(&text)
            .into_iter()
            .map(|(s, var, _)| (s.env, var))
            .collect();
        assert_eq!(
            got,
            [
                ("GROQ_API_KEY", "GROQ_API_KEY".into()),
                ("NVIDIA_API_KEY", "NVIDIA_API_KEY".into()),
                ("TAVILY_API_KEY", "TAVILY_API_KEY".into()),
                ("GEMINI_API_KEY", "GOOGLE_API_KEY".into()),
                ("OPENROUTER_API_KEY", "OPENROUTER_API_KEY".into()),
            ]
        );
        // The comment after an unquoted value is not part of the key.
        let or = candidates(&text).pop().unwrap().2;
        assert!(or.ends_with("e1f0"), "{or}");
    }

    #[test]
    fn placeholders_references_and_wrong_shapes_are_ignored() {
        let text = format!(
            "GROQ_API_KEY=your-groq-key-here\nNVIDIA_API_KEY=${{NVIDIA}}\nGROQ_API_KEY=gsk_short\nOPENAI_API_KEY=sk-...\nGEMINI_API_KEY=\nTAVILY_API_KEY={TAVILY_X}\n"
        );
        assert!(
            candidates(&text).is_empty(),
            "{:?}",
            candidates(&text).len()
        );
    }

    #[test]
    fn unknown_names_count_only_with_a_providers_own_prefix() {
        let text = format!(
            "MY_THING={GROQ}\napi_key = \"{OPENAI_PROJ}\"\n{{\"apiKey\": \"{NV}\"}}\nNEXT_PUBLIC_FIREBASE_API_KEY={GOOGLE}\n"
        );
        let envs: Vec<&str> = candidates(&text).iter().map(|(s, _, _)| s.env).collect();
        // A bare sk- key or a Firebase AIza key under another name is not claimed.
        assert_eq!(envs, ["GROQ_API_KEY", "NVIDIA_API_KEY"]);
    }

    #[test]
    fn longer_prefixes_win() {
        assert_eq!(by_prefix("sk-or-v1-abc").unwrap().env, "OPENROUTER_API_KEY");
        assert_eq!(by_prefix("sk-notrack-abc").unwrap().env, "NOTRACK_API_KEY");
        assert_eq!(
            by_prefix("sk-tinyfish-abc").unwrap().env,
            "TINYFISH_API_KEY"
        );
        assert!(by_prefix("sk-plain").is_none());
        assert!(by_prefix(GOOGLE).is_none());
        assert!(by_prefix(VERTEX).is_some());
    }

    fn home_with(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "darling-seek-{}-{}",
            std::process::id(),
            files.len()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (rel, text) in files {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        dir
    }

    #[test]
    fn scans_shells_agents_and_projects_but_never_secrets_stores() {
        let home = home_with(&[
            (".zshrc", &format!("export GROQ_API_KEY={GROQ}\n")),
            (".hermes/.env", &format!("NVIDIA_API_KEY={NV}\n")),
            (
                "Desktop/app/.env.local",
                &format!("FIRECRAWL_API_KEY={FIRECRAWL}\n"),
            ),
            (
                "Desktop/app/.env.example",
                &format!("TAVILY_API_KEY={TAVILY}\n"),
            ),
            (
                "Desktop/app/node_modules/x/.env",
                &format!("JINA_API_KEY={JINA}\n"),
            ),
            (".ssh/.env", &format!("GROQ_API_KEY={GROQ}x\n")),
            (".codex/auth.json", &format!("{{\"key\": \"{NV}\"}}")),
        ]);
        let env = HashMap::from([("GROQ_API_KEY".to_string(), GROQ.to_string())]);
        let saved = HashMap::from([("GROQ_API_KEY".to_string(), GROQ.to_string())]);
        let scan = scan(&home, &env, &saved);
        let got: Vec<(&str, &str, usize, bool)> = scan
            .found
            .iter()
            .map(|f| (f.env, f.source.as_str(), f.also, f.saved))
            .collect();
        assert_eq!(
            got,
            [
                ("GROQ_API_KEY", "environment", 1, true),
                ("NVIDIA_API_KEY", "~/.hermes/.env", 0, false),
                ("FIRECRAWL_API_KEY", "~/Desktop/app/.env.local", 0, false),
            ]
        );
        assert_eq!(
            best(&scan.found, &[]),
            [1, 2],
            "the saved Groq key needs no import"
        );
        assert_eq!(best(&scan.found, &[1]), [2], "a rejected key isn't picked");
        let json = serde_json::to_string(&scan).unwrap();
        assert!(
            !json.contains(GROQ) && !json.contains(NV),
            "values never serialize"
        );
        assert!(json.contains("\"hint\":\"…9gI1\""), "{json}");
        let _ = std::fs::remove_dir_all(home);
    }

    /// `cargo test -p jarvis-core scan_this_computer -- --ignored --nocapture`: what a
    /// real scan finds here, masked.
    #[test]
    #[ignore]
    fn scan_this_computer() {
        let t = std::time::Instant::now();
        let env: HashMap<String, String> = std::env::vars().collect();
        let saved = HashMap::new();
        let scan = scan(&home(), &env, &saved);
        println!("{} files read in {:?}", scan.files, t.elapsed());
        for f in &scan.found {
            println!(
                "{:<20} {:>6} len {:>3}  +{} more  {} {}",
                f.env,
                f.hint,
                f.len,
                f.also,
                f.source,
                if f.var.is_empty() {
                    String::new()
                } else {
                    format!("(as {})", f.var)
                }
            );
        }
    }

    #[test]
    fn import_takes_one_key_per_name() {
        let f = |id, env: &'static str, value: &str| Found {
            id,
            env,
            name: "X",
            var: String::new(),
            source: String::new(),
            also: 0,
            hint: String::new(),
            len: value.len(),
            saved: false,
            modified: None,
            value: Zeroizing::new(value.into()),
        };
        let found = [f(0, "GROQ_API_KEY", "a"), f(1, "GROQ_API_KEY", "b")];
        assert!(
            import(&found, &[0, 1])
                .unwrap_err()
                .to_string()
                .contains("Pick one")
        );
        assert!(import(&found, &[7]).is_err());
    }

    #[test]
    fn newest_file_wins_among_different_keys() {
        let older = Found {
            id: 0,
            env: "GROQ_API_KEY",
            name: "Groq",
            var: String::new(),
            source: "~/a/.env".into(),
            also: 0,
            hint: String::new(),
            len: 56,
            saved: false,
            modified: Some(100),
            value: Zeroizing::new("a".into()),
        };
        let newer = Found {
            id: 1,
            modified: Some(200),
            value: Zeroizing::new("b".into()),
            source: "~/b/.env".into(),
            ..older.clone()
        };
        assert_eq!(best(&[older, newer], &[]), [1]);
    }
}
