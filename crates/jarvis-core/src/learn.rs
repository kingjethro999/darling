//! How Darling grows with you — Hermes Agent's closed learning loop, in Rust.
//!
//! * **Background review.** After a turn that carried signal (the user corrected Darling,
//!   said "remember"/"always"/"stop", the work took many tool calls, or enough turns went
//!   by), a quiet reviewer rereads the exchange and updates memory (who you are → USER.md,
//!   how your machine and projects work → MEMORY.md) and the skill library (patch the skill
//!   that was in play, else extend or create a class-level one). It never interrupts and
//!   never asks: it can only touch memory and Darling's own skills folder.
//! * **Session archive + recall.** Every finished exchange is appended to
//!   `sessions.jsonl`; the `recall` tool searches it, so "what did we decide about X last
//!   week?" works across restarts.
//! * **Rolling summary.** Turns that age out of the live window are folded into a short
//!   summary kept in the system prompt, so long conversations keep their thread.

use crate::{
    agent::{Emit, Event, LoopCfg, run_loop},
    config::Role,
    llm::Llm,
    tools::Tools,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

/// User turns between unprompted reviews (Hermes' memory nudge interval is 10; Darling's
/// turns are shorter, spoken exchanges, so it looks a little sooner).
pub const REVIEW_EVERY_TURNS: u32 = 6;
/// Tool calls in one turn that make it worth reviewing for a skill.
pub const REVIEW_TOOL_CALLS: usize = 6;
const SUMMARY_LIMIT: usize = 1_400;

// ------------------------------------------------------------------ signals

/// Words that mark a lasting preference or a correction: first-class learning signals.
pub fn has_signal(user_text: &str) -> bool {
    let t = user_text.to_lowercase();
    const SIGNALS: &[&str] = &[
        "remember",
        "always",
        "never",
        "from now on",
        "stop ",
        "don't ",
        "do not ",
        "i hate",
        "i prefer",
        "i like",
        "i love",
        "you keep",
        "that's wrong",
        "thats wrong",
        "not like that",
        "call me",
        "my name",
        "too long",
        "too verbose",
        "next time",
        "i told you",
    ];
    SIGNALS.iter().any(|s| t.contains(s))
}

// ------------------------------------------------------------------ archive

pub struct Archive {
    path: PathBuf,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(str::to_string)
        .collect()
}

const ARCHIVE_MAX_LINES: usize = 50_000;
const ARCHIVE_MAX_BYTES: u64 = 50 * 1024 * 1024;
const ARCHIVE_KEEP_LINES: usize = 40_000;

impl Archive {
    pub fn new(dir: &Path) -> Archive {
        Archive {
            path: dir.join("sessions.jsonl"),
        }
    }

    pub fn append(&self, user: &str, reply: &str, tools: &[String]) {
        if user.trim().is_empty() {
            return;
        }
        let line = json!({
            "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            "user": user.chars().take(2_000).collect::<String>(),
            "reply": reply.chars().take(2_000).collect::<String>(),
            "tools": tools,
        });
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(f, "{line}");
        }
        self.maybe_trim();
    }

    /// Bounded retention: when `sessions.jsonl` grows past `ARCHIVE_MAX_LINES` or
    /// `ARCHIVE_MAX_BYTES`, atomically keep the newest `ARCHIVE_KEEP_LINES` entries.
    fn maybe_trim(&self) {
        let Ok(md) = std::fs::metadata(&self.path) else {
            return;
        };
        let oversized = md.len() > ARCHIVE_MAX_BYTES;
        if !oversized && md.len() < (ARCHIVE_MAX_LINES as u64) * 50 {
            return;
        }
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return;
        };
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() <= ARCHIVE_MAX_LINES && !oversized {
            return;
        }
        let mut start = lines.len().saturating_sub(ARCHIVE_KEEP_LINES);
        if oversized && start == 0 {
            start = (lines.len() / 5).max(1).min(lines.len().saturating_sub(1));
        }
        let tmp = self.path.with_extension("jsonl.tmp");
        let body = format!("{}\n", lines[start..].join("\n"));
        if std::fs::write(&tmp, body).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    /// Past exchanges. With a query, ranked by IDF-weighted word overlap (including tool
    /// names) with a smooth 30-day half-life recency multiplier; scheduled background jobs
    /// are weighted 0.75× so interactive turns rank higher. Without a query, newest first.
    pub fn search(
        &self,
        query: &str,
        days: Option<(chrono::NaiveDate, chrono::NaiveDate)>,
        limit: usize,
    ) -> Vec<Value> {
        let text = std::fs::read_to_string(&self.path).unwrap_or_default();
        let today = chrono::Local::now().date_naive();
        let docs: Vec<(Value, Vec<String>, f64)> = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| {
                let Some((from, to)) = days else { return true };
                v["at"]
                    .as_str()
                    .and_then(|at| at.get(..10))
                    .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .is_some_and(|d| from <= d && d <= to)
            })
            .map(|v| {
                let user_text = v["user"].as_str().unwrap_or("");
                let tools_text = v["tools"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let hay = words(&format!(
                    "{user_text} {} {tools_text}",
                    v["reply"].as_str().unwrap_or("")
                ));
                let age_days = v["at"]
                    .as_str()
                    .and_then(|at| at.get(..10))
                    .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .map(|d| (today - d).num_days().max(0) as f64)
                    .unwrap_or(0.0);
                let recency = 0.5 + 0.5 * 0.5_f64.powf(age_days / 30.0);
                let kind_weight = if user_text.starts_with("[Scheduled job") {
                    0.75
                } else {
                    1.0
                };
                (v, hay, recency * kind_weight)
            })
            .collect();
        let q = words(query);
        let mut picked: Vec<(f64, usize)> = if q.is_empty() {
            (0..docs.len()).map(|i| (0.0, i)).collect()
        } else {
            let n = docs.len() as f64;
            let has = |hay: &[String], w: &str| hay.iter().any(|d| matches_word(d, w));
            let weights: Vec<(String, f64)> = q
                .iter()
                .map(|w| {
                    let df = docs.iter().filter(|(_, h, _)| has(h, w)).count() as f64;
                    (w.clone(), (1.0 + n / df.max(1.0)).ln())
                })
                .collect();
            docs.iter()
                .enumerate()
                .filter_map(|(i, (_, hay, mult))| {
                    let score: f64 = weights
                        .iter()
                        .filter(|(w, _)| has(hay, w))
                        .map(|(_, idf)| idf)
                        .sum();
                    (score > 0.0).then_some((score * mult, i))
                })
                .collect()
        };
        picked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        picked
            .into_iter()
            .take(limit)
            .map(|(_, i)| {
                let v = &docs[i].0;
                json!({
                    "at": v["at"],
                    "user": v["user"].as_str().unwrap_or("").chars().take(300).collect::<String>(),
                    "reply": v["reply"].as_str().unwrap_or("").chars().take(400).collect::<String>(),
                })
            })
            .collect()
    }
}

/// A word in a past exchange matches a query word when they are equal, or when one starts
/// with the other and the shared start is at least four letters ("deploy" ~ "deployed").
fn matches_word(doc: &str, q: &str) -> bool {
    doc == q || (q.len() >= 4 && doc.starts_with(q)) || (doc.len() >= 4 && q.starts_with(doc))
}

/// A day the user means when looking back: today, yesterday, a weekday (the most recent
/// one before today) or YYYY-MM-DD.
pub fn past_day(text: &str, today: chrono::NaiveDate) -> Option<chrono::NaiveDate> {
    use chrono::Datelike;
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "today" => return Some(today),
        "yesterday" => return Some(today - chrono::Duration::days(1)),
        _ => {}
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d") {
        return Some(d);
    }
    const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let wd = DAYS.iter().position(|d| t.starts_with(d))? as i64;
    let back = (today.weekday().num_days_from_monday() as i64 - wd + 6) % 7 + 1;
    Some(today - chrono::Duration::days(back))
}

// ------------------------------------------------------------------ review

/// Hermes' combined memory + skill review prompt, condensed for Darling.
pub const REVIEW_PROMPT: &str = "You are Darling's background learner. Read the exchange below and update what Darling knows, so every future session starts smarter. You can't talk to the user; only your tool calls matter.

MEMORY (memory tool) has two stores; one fact goes to ONE of them:
- target user: who the user is: name, preferences, communication and work style, personal details they shared, how they want Darling to behave.
- target memory: facts about the environment: machine quirks, project paths and conventions, tools that work, config gotchas.
Before adding, read Current memory below: if an entry already covers the fact, leave it; if the new fact updates or extends an entry, replace that entry (old_text = a few of its words) instead of adding another. Put all changes to one store in one call (operations); never repeat a call. When a store is full, remove or merge stale entries in that same call.
Write entries as plain facts (\"Prefers short replies\"), not instructions to yourself (\"Always reply briefly\"): an instruction gets reread later as an order and can override what the user asks for then.
Save only facts GROUNDED in the exchange (a user message or tool result you can point to). Never guess traits from tone or topic, never turn a one-off request into a standing preference unless the user marked it general (always, from now on, remember, stop doing X, I hate X). Never store secrets.
Hygiene (these keep memory from making Darling worse):
- Never save failures, refusals or deflections (\"Darling couldn't open YouTube\"): a saved failure makes Darling refuse again later. Save the fix instead, only once it worked.
- Don't infer facts from requests: asking for Paris weather doesn't mean the user lives in Paris.
- Attribute claims that weren't verified: \"Darling said the build was fixed\", not \"the build is fixed\". When the user corrects Darling, keep the correction.
- When entries conflict, the newer fact wins: replace the old entry instead of keeping both.
- Write dates as absolute dates (the live-state block gives today), never \"yesterday\" or \"next week\".

SKILLS (skills tool) say how to do a class of task for this user, so a future session gets it right the first time: the steps in order with the commands and tools that work, the user's preferences for the result, and pitfalls. Write them like this:
- Procedure first; each pitfall sits at the step it affects, as a rule plus one clause of why (\"Run the tests from the repo root; the config is only found there\").
- No dates, ticket numbers or quoted chat as content: the rule must stand without the incident behind it.
- The same lesson twice is one rule: strengthen the existing line instead of adding a second.
- When a skill was wrong, fix the sentence that misled in place; never append \"UPDATE: actually...\".
Signals that warrant a skill update: the user corrected Darling's style, tone, length or steps (frustration such as \"stop doing X\" or \"too long\" counts); a non-trivial technique or fix emerged; a skill that was used turned out wrong or incomplete. Preference order:
1. Patch the skill that was in play (skills view it first, then skills patch).
2. Patch an existing class-level skill that covers it (skills search, view, patch).
3. Create a new CLASS-LEVEL skill (skills save), never named after one incident, error or date.
A lesson about how the user wants a kind of task done lives in exactly ONE place: the skill for that task when one exists, the user store only for preferences no skill owns. Never both.
Do NOT capture: missing-software or setup errors (capture the fix instead, once it worked), claims that a tool is broken, transient errors that resolved, one-off task narratives, or attempts that never worked. If the exchange ended without a working method, don't write the attempts up as a workflow.
If you notice two skills that overlap, say so in your reply; never delete one.

'Nothing to save.' is a real answer but not the default: when the user corrected something or a technique emerged, act. If nothing in the exchange is worth keeping, reply 'Nothing to save.' and stop. Otherwise act, then reply with one short line saying what you learned.";

/// Renders the exchange for the reviewer: user and assistant words plus each tool call.
pub fn transcript(history: &[Value]) -> String {
    let mut out = String::new();
    for m in history {
        match m["role"].as_str() {
            Some("user") => {
                out.push_str(&format!("USER: {}\n", m["content"].as_str().unwrap_or("")))
            }
            Some("assistant") => {
                if let Some(c) = m["content"].as_str().filter(|c| !c.trim().is_empty()) {
                    out.push_str(&format!("DARLING: {c}\n"));
                }
                for c in m["tool_calls"].as_array().into_iter().flatten() {
                    let args: String = c["function"]["arguments"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(300)
                        .collect();
                    out.push_str(&format!(
                        "  → {} {args}\n",
                        c["function"]["name"].as_str().unwrap_or("")
                    ));
                }
            }
            Some("tool") => {
                let r: String = m["content"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(400)
                    .collect();
                out.push_str(&format!("  ← {r}\n"));
            }
            _ => {}
        }
    }
    let n = out.chars().count();
    if n > 24_000 {
        out = out.chars().skip(n - 24_000).collect();
    }
    out
}

/// Runs one review in the background. Writes go straight to memory and Darling's own skill
/// folder (audited, never asking); the live conversation is untouched. Returns the line
/// worth showing the user, only when something was actually learned.
pub async fn review(llm: Arc<Llm>, tools: Arc<Tools>, exchange: Vec<Value>) -> Option<String> {
    match review_with(&llm, &tools, &exchange, &|_e: Event| {}).await {
        Ok(out) => learned_line(&out),
        Err(e) => {
            tracing::warn!("background review failed: {e}");
            None
        }
    }
}

/// The review itself, with every tool call reported through `emit` (for probes and tests).
pub async fn review_with(
    llm: &Llm,
    tools: &Arc<Tools>,
    exchange: &[Value],
    emit: Emit<'_>,
) -> Result<crate::agent::LoopOut, String> {
    let schemas = crate::tools::learning_schemas();
    let live = crate::agent::live_state("");
    let system = format!(
        "{REVIEW_PROMPT}\n\nCurrent memory:{}\n\nSkill catalog:\n{}",
        tools.memory.prompt_block(),
        tools.skills.catalog(6_000)
    );
    let cfg = LoopCfg {
        role: Role::Worker,
        system: &system,
        schemas: &schemas,
        max_steps: 8,
        turn: 0,
        stream: false,
        result_limit: 12_000,
        learning: true,
        time_budget: Some(std::time::Duration::from_secs(90)),
        live: Some(&live),
        checklist: None,
        can_ask: false,
    };
    let mut history = vec![
        json!({ "role": "user", "content": format!("THE EXCHANGE:\n{}", transcript(exchange)) }),
    ];
    run_loop(llm, tools, &cfg, &mut history, emit).await
}

/// The weekly tidy of long-term memory (Hermes #10771, "Auto Dream").
pub const CONSOLIDATE_PROMPT: &str = "You are tidying Darling's long-term memory. Below are both stores, entries oldest first. Use only the memory tool, putting the changes to each store in one call (operations):
- Entries that say the same thing: keep one (replace it with the merged wording) and remove the others.
- Entries that contradict each other: the later one is the user's current view; remove the earlier one.
- Remove entries that record Darling failing, refusing or being unable to do something, and entries that guess a fact from a single request.
- Relative dates (\"yesterday\", \"next week\") whose day you can't know: remove the date part, keep the fact.
Never add facts, never reword an entry that needs no change, never touch secrets. If nothing needs tidying, reply 'Nothing to tidy.' Otherwise act, then reply with one short line saying what you tidied.";

/// Entries needed before a tidy is worth a model call.
const CONSOLIDATE_MIN_ENTRIES: usize = 6;

/// Runs [`CONSOLIDATE_PROMPT`] at most once a week, when memory is big enough. Returns the
/// line worth showing the user when something changed.
pub async fn maybe_consolidate(llm: Arc<Llm>, tools: Arc<Tools>) -> Option<String> {
    let marker = tools.memory.dir().join(".consolidated");
    let now = chrono::Local::now();
    let last = std::fs::read_to_string(&marker)
        .ok()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t.trim()).ok());
    if last.is_some_and(|t| (now - t.with_timezone(&chrono::Local)).num_days() < 7) {
        return None;
    }
    let count = tools.memory.entries(crate::memory::Target::User).len()
        + tools.memory.entries(crate::memory::Target::Memory).len();
    if count < CONSOLIDATE_MIN_ENTRIES {
        return None;
    }
    let _ = std::fs::write(&marker, now.to_rfc3339());
    let schemas = json!([crate::tools::learning_schemas()[0].clone()]);
    let live = crate::agent::live_state("");
    let system = format!(
        "{CONSOLIDATE_PROMPT}\n\nMemory:{}",
        tools.memory.prompt_block()
    );
    let cfg = LoopCfg {
        role: Role::Worker,
        system: &system,
        schemas: &schemas,
        max_steps: 10,
        turn: 0,
        stream: false,
        result_limit: 8_000,
        learning: true,
        time_budget: Some(std::time::Duration::from_secs(120)),
        live: Some(&live),
        checklist: None,
        can_ask: false,
    };
    let mut history = vec![json!({ "role": "user", "content": "Tidy the memory above." })];
    match run_loop(&llm, &tools, &cfg, &mut history, &|_e: Event| {}).await {
        Ok(out) => learned_line(&out),
        Err(e) => {
            tracing::warn!("memory tidy failed: {e}");
            None
        }
    }
}

/// What to tell the user, if the review changed memory or skills.
pub fn learned_line(out: &crate::agent::LoopOut) -> Option<String> {
    let wrote = out.actions.iter().any(|a| {
        a.ok && matches!(a.name.as_str(), "memory" | "skills")
            && a.args["action"]
                .as_str()
                .is_some_and(|x| !matches!(x, "view" | "search" | "list"))
            && a.summary != "Already remembered."
    });
    let line = out.text.trim();
    if !wrote || line.is_empty() || line.to_lowercase().contains("nothing to save") {
        return None;
    }
    // One plain sentence for the activity feed: no markdown, no report headings.
    let plain: String = line
        .chars()
        .filter(|c| !matches!(c, '*' | '#' | '`' | '_'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let plain = plain
        .trim_start_matches("What I did:")
        .trim_start_matches("Learned:")
        .trim();
    let first = plain
        .split_inclusive(['.', '!', '?'])
        .next()
        .unwrap_or(plain)
        .trim();
    Some(first.chars().take(140).collect())
}

// ------------------------------------------------------------------ rolling summary

/// Folds turns that left the live window into the running summary.
pub async fn summarize(llm: &Llm, previous: &str, dropped: &[Value]) -> Option<String> {
    let text = transcript(dropped);
    if text.trim().is_empty() {
        return None;
    }
    let messages = [
        json!({ "role": "system", "content": format!("You keep the running summary of a conversation between the user and Darling, their desktop AI. Merge the earlier summary with the new excerpt into one summary under {SUMMARY_LIMIT} characters: decisions made, facts learned, tasks done or pending, names, numbers and paths that may matter later. Attribute claims (\"Darling said…\", \"the user said…\"); when the excerpt contradicts the earlier summary, keep the newer version. Leave out failed attempts that were later fixed and anything Darling only refused or couldn't do. Plain prose, past tense, no preamble.") }),
        json!({ "role": "user", "content": format!("EARLIER SUMMARY:\n{}\n\nNEW EXCERPT:\n{text}", if previous.is_empty() { "(none)" } else { previous }) }),
    ];
    let r = llm.complete(Role::Worker, &messages).await.ok()?;
    let s: String = r.content.trim().chars().take(SUMMARY_LIMIT).collect();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consolidation_only_touches_memory() {
        let schemas = json!([crate::tools::learning_schemas()[0].clone()]);
        assert_eq!(schemas[0]["function"]["name"], "memory");
        assert!(
            CONSOLIDATE_PROMPT.contains("later one")
                && CONSOLIDATE_PROMPT.contains("Never add facts")
        );
    }

    #[test]
    fn review_prompt_carries_hygiene_rules() {
        for rule in [
            "Never save failures",
            "Don't infer facts",
            "newer fact wins",
            "absolute dates",
            "exactly ONE place",
            "in place",
            "plain facts",
            "operations",
        ] {
            assert!(REVIEW_PROMPT.contains(rule), "{rule}");
        }
    }

    #[test]
    fn announces_only_real_lessons_in_one_plain_sentence() {
        use crate::agent::{Action, LoopOut};
        let out = |text: &str, summary: &str| LoopOut {
            text: text.into(),
            provider: String::new(),
            finished: true,
            actions: vec![Action {
                name: "memory".into(),
                args: json!({"action":"add"}),
                ok: true,
                summary: summary.into(),
            }],
        };
        assert_eq!(
            learned_line(&out(
                "**What I did:** Saved that you prefer names, not paths. Verified.",
                "Done"
            ))
            .unwrap(),
            "Saved that you prefer names, not paths."
        );
        assert!(learned_line(&out("Saved it.", "Already remembered.")).is_none());
        assert!(learned_line(&out("Nothing to save.", "Done")).is_none());
    }

    #[test]
    fn detects_learning_signals() {
        assert!(has_signal("Remember that my sister is Ada"));
        assert!(has_signal("stop reading out file paths"));
        assert!(has_signal("From now on call me boss"));
        assert!(!has_signal("what's the time in London"));
    }

    #[test]
    fn archive_round_trip_and_ranking() {
        let dir = std::env::temp_dir().join(format!("darling-arch-{}", std::process::id()));
        let a = Archive::new(&dir);
        a.append(
            "plan the zelthia funding application",
            "Found two grant files",
            &["search_files".into()],
        );
        a.append("what's the weather", "Sunny", &[]);
        a.append("zelthia investor deck", "Opened the deck", &[]);
        let hits = a.search("zelthia funding", None, 5);
        assert_eq!(hits.len(), 2);
        assert!(hits[0]["user"].as_str().unwrap().contains("funding"));
        // Words match by their start: "grants" finds "grant".
        assert_eq!(a.search("grants", None, 5).len(), 1);
        // No query: the newest exchanges, newest first.
        let recent = a.search("", None, 2);
        assert_eq!(recent.len(), 2);
        assert!(recent[0]["user"].as_str().unwrap().contains("investor"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rare_words_outrank_common_ones_and_dates_filter() {
        let dir = std::env::temp_dir().join(format!("darling-arch2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lines = [
            r#"{"at":"2026-12-14 09:00","user":"open the report file","reply":"Opened it"}"#,
            r#"{"at":"2026-12-15 10:00","user":"read that file again","reply":"Done"}"#,
            r#"{"at":"2026-12-15 11:00","user":"email the kestrel file to Ada","reply":"Sent"}"#,
            r#"{"at":"2026-12-16 12:00","user":"what about the file","reply":"Here"}"#,
        ];
        std::fs::write(dir.join("sessions.jsonl"), lines.join("\n")).unwrap();
        let a = Archive::new(&dir);
        let hits = a.search("kestrel file", None, 5);
        assert!(hits[0]["user"].as_str().unwrap().contains("kestrel"));
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let on = a.search("", Some((day, day)), 5);
        assert_eq!(on.len(), 2);
        assert!(
            on.iter()
                .all(|h| h["at"].as_str().unwrap().starts_with("2026-12-15"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn looking_back_names_past_days() {
        // 2026-12-17 is a Thursday.
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        let d = |y, m, dd| chrono::NaiveDate::from_ymd_opt(y, m, dd);
        assert_eq!(past_day("yesterday", today), d(2026, 12, 16));
        assert_eq!(past_day("Monday", today), d(2026, 12, 14));
        assert_eq!(past_day("thursday", today), d(2026, 12, 10)); // a week ago, not today
        assert_eq!(past_day("2026-11-30", today), d(2026, 11, 30));
        assert_eq!(past_day("someday", today), None);
    }

    #[test]
    fn transcript_shows_words_and_tools() {
        let h = vec![
            json!({"role":"user","content":"list my desktop"}),
            json!({"role":"assistant","content":"","tool_calls":[{"id":"1","type":"function","function":{"name":"list_dir","arguments":"{\"path\":\"~/Desktop\"}"}}]}),
            json!({"role":"tool","tool_call_id":"1","content":"{\"ok\":true}"}),
            json!({"role":"assistant","content":"Three folders."}),
        ];
        let t = transcript(&h);
        assert!(t.contains("USER: list my desktop"));
        assert!(t.contains("→ list_dir"));
        assert!(t.contains("DARLING: Three folders."));
    }

    #[test]
    fn archive_indexes_tools_decays_old_and_demotes_scheduled_jobs() {
        let dir = std::env::temp_dir().join(format!("darling-arch3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let today = chrono::Local::now().date_naive();
        let old = (today - chrono::Duration::days(120)).format("%Y-%m-%d");
        let now = today.format("%Y-%m-%d");
        let lines = [
            format!(
                r#"{{"at":"{old} 09:00","user":"deploy rocket","reply":"done","tools":["run_shell"]}}"#
            ),
            format!(
                r#"{{"at":"{now} 09:00","user":"[Scheduled job j1] deploy rocket","reply":"done","tools":["run_shell"]}}"#
            ),
            format!(
                r#"{{"at":"{now} 10:00","user":"deploy rocket","reply":"done","tools":["frobnitz_tool"]}}"#
            ),
        ];
        std::fs::write(dir.join("sessions.jsonl"), lines.join("\n")).unwrap();
        let a = Archive::new(&dir);
        let hits = a.search("deploy rocket", None, 5);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0]["user"], "deploy rocket");
        assert!(
            hits[0]["at"]
                .as_str()
                .unwrap()
                .starts_with(&now.to_string())
        );
        assert!(
            hits[1]["user"]
                .as_str()
                .unwrap()
                .starts_with("[Scheduled job")
        );
        // Tool names are searchable too.
        assert_eq!(a.search("frobnitz_tool", None, 5).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
