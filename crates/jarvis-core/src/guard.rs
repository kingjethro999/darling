//! Per-turn tool-call guardrails, after Hermes' `tool_guardrails`. A model that is stuck
//! repeats itself: the same failing call, the same lookup that keeps returning the same
//! thing, an action that already worked done again (a second reminder, the same text typed
//! twice), or a short cycle of calls going round. The guard watches each call of one turn
//! and either adds a note to the result ("this has failed twice the same way, change
//! approach") or refuses the call with a message that says why. It never ends the turn
//! itself: the step limit and the team's wrap-up stay the backstop.

use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

/// A repeated identical failure gets a note from this attempt on...
const EXACT_FAILURE_WARN: usize = 2;
/// ...and is refused from this one.
const EXACT_FAILURE_REFUSE: usize = 3;
/// Distinct failing calls to one tool before a recovery hint.
const SAME_TOOL_FAILURE_WARN: usize = 3;
/// A lookup returning the same result: note, then refusal.
const NO_PROGRESS_WARN: usize = 2;
const NO_PROGRESS_REFUSE: usize = 4;
/// Laps of the same short cycle of calls: note, then refusal.
const CYCLE_WARN: usize = 3;
const CYCLE_REFUSE: usize = 4;
const MAX_CYCLE: usize = 4;

/// Tools that only look; repeating them changes nothing on the machine.
const READ_ONLY: &[&str] = &[
    "system_status",
    "find_apps",
    "list_windows",
    "web_search",
    "read_page",
    "look_at_screen",
    "list_dir",
    "read_file",
    "search_files",
    "find_files",
    "processes",
    "recall",
    "guide",
    "weather",
    "calendar",
];

/// `action` values that only read, on tools that can also change things.
const READ_ONLY_ACTIONS: &[&str] = &[
    "read",
    "list",
    "status",
    "search",
    "view",
    "servers",
    "tools",
    "wifi_list",
];

/// Tools whose identical repeat after a success is legitimate: live controls (the same key
/// press, scroll or "next track" while what is under it moves), shell commands and MCP
/// calls (polling a build or a job repeats the same call until its output changes), and
/// re-reading the checklist or a background process.
const REPEATABLE: &[&str] = &[
    "checklist",
    "process",
    "ui",
    "press_keys",
    "media",
    "set_volume",
    "set_brightness",
    "focus_window",
    "run_shell",
    "mcp",
];

fn hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// One call's identity: tool name plus its arguments (serde_json sorts object keys, so
/// the same arguments in another order are the same call).
type Sig = String;

fn signature(tool: &str, args: &Value) -> Sig {
    format!("{tool} {args}")
}

pub fn is_read_only(tool: &str, args: &Value) -> bool {
    READ_ONLY.contains(&tool)
        || args["action"]
            .as_str()
            .is_some_and(|a| READ_ONLY_ACTIONS.contains(&a))
        || (tool == "clipboard" && args["action"] != "write")
}

fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

const CHANGE_COURSE: &str = "Change your approach (different arguments, another tool), or tell the user plainly what is blocking you.";

#[derive(Default, Clone)]
pub struct ToolGuard {
    /// Identical failing calls, counted until something changes on the machine.
    exact_failures: HashMap<Sig, usize>,
    /// Calls the user declined this turn.
    declined: HashSet<Sig>,
    /// Distinct failing calls per tool.
    failing: HashMap<String, HashSet<Sig>>,
    /// Read-only calls: last result and how many times in a row it came back unchanged.
    no_progress: HashMap<Sig, (u64, usize)>,
    /// The last call, when it was a side effect that succeeded.
    last_success: Option<Sig>,
    /// Every call this turn with its result, for cycle detection.
    calls: VecDeque<(Sig, u64)>,
}

impl ToolGuard {
    /// Before running a call: `Some(reason)` means don't run it; the reason is its result.
    pub fn before(&mut self, tool: &str, args: &Value) -> Option<String> {
        let sig = signature(tool, args);
        if self.declined.contains(&sig) {
            return Some(format!(
                "Not run: the user declined this exact {tool} call a moment ago. Don't retry it unless they ask again."
            ));
        }
        let failures = self.exact_failures.get(&sig).copied().unwrap_or(0);
        if failures + 1 >= EXACT_FAILURE_REFUSE {
            self.exact_failures.insert(sig, failures + 1);
            return Some(format!(
                "Not run again: this is the {} identical {tool} call, and every run failed the same way. {CHANGE_COURSE}",
                ordinal(failures + 1)
            ));
        }
        if let Some((_, n)) = self.no_progress.get(&sig)
            && n + 1 >= NO_PROGRESS_REFUSE
        {
            return Some(format!(
                "Not run again: {tool} with these exact arguments already returned the same result {n} times (it is above). Use it, or change the query."
            ));
        }
        if !REPEATABLE.contains(&tool)
            && !is_read_only(tool, args)
            && self.last_success.as_ref() == Some(&sig)
        {
            return Some(format!(
                "Not run again: this exact {tool} call already succeeded just before, so it is done; running it again would do it twice. Take the next step or answer the user."
            ));
        }
        if let Some(laps) = self.cycle_laps_with(&sig)
            && laps >= CYCLE_REFUSE
        {
            return Some(format!(
                "Not run: you have repeated the same cycle of calls {laps} times with the same results. {CHANGE_COURSE}"
            ));
        }
        None
    }

    /// After a call ran: `Some(note)` is added to its result for the model to read.
    pub fn after(&mut self, tool: &str, args: &Value, result: &Value) -> Option<String> {
        let sig = signature(tool, args);
        let read_only = is_read_only(tool, args);
        let result_hash = hash(&result.to_string());
        self.calls.push_back((sig.clone(), result_hash));
        if self.calls.len() > MAX_CYCLE * (CYCLE_REFUSE + 1) {
            self.calls.pop_front();
        }
        if result.get("denied").is_some() {
            self.declined.insert(sig);
            self.last_success = None;
            return None;
        }
        if result["ok"] != Value::Bool(true) {
            self.last_success = None;
            self.no_progress.remove(&sig);
            let n = self.exact_failures.entry(sig.clone()).or_default();
            *n += 1;
            let n = *n;
            let distinct = {
                let set = self.failing.entry(tool.to_string()).or_default();
                set.insert(sig);
                set.len()
            };
            if n >= EXACT_FAILURE_WARN {
                return Some(format!(
                    "{tool} has now failed {n} times with identical arguments. Read the error and change strategy instead of retrying it unchanged."
                ));
            }
            if distinct >= SAME_TOOL_FAILURE_WARN {
                return Some(format!(
                    "{tool} has failed {distinct} times this turn. Diagnose before retrying: check the latest error and your assumptions (the path, the window, the name), then try a narrower or different approach, or another tool. If the blocker is outside your control, tell the user."
                ));
            }
            return self.cycle_note();
        }
        self.exact_failures.remove(&sig);
        self.failing.remove(tool);
        if !read_only {
            // Something changed on the machine: earlier failures and lookups may now differ.
            self.exact_failures.clear();
            self.failing.clear();
            self.no_progress.clear();
            self.last_success = Some(sig);
            return self.cycle_note();
        }
        self.last_success = None;
        let streak = match self.no_progress.get(&sig) {
            Some((h, n)) if *h == result_hash => n + 1,
            _ => 1,
        };
        self.no_progress.insert(sig, (result_hash, streak));
        if streak >= NO_PROGRESS_WARN {
            return Some(format!(
                "{tool} returned the same result {streak} times. Use the result you already have, or change the query instead of repeating it."
            ));
        }
        self.cycle_note()
    }

    fn cycle_note(&self) -> Option<String> {
        let laps = self.cycle_laps()?;
        (laps >= CYCLE_WARN).then(|| {
            format!(
                "You have now gone round the same cycle of calls {laps} times with the same results. {CHANGE_COURSE}"
            )
        })
    }

    /// Complete laps of a cycle of `period` calls (each lap the same calls with the same
    /// results) at the end of this turn's calls; 1 when there is no repeat.
    fn laps(&self, period: usize) -> usize {
        let calls: Vec<&(Sig, u64)> = self.calls.iter().collect();
        let n = calls.len();
        if n < period * 2 {
            return 1;
        }
        let unit = &calls[n - period..];
        // One call repeated on its own is the identical-call rules' job.
        if unit.iter().all(|c| c.0 == unit[0].0) {
            return 1;
        }
        let mut laps = 1;
        while n >= period * (laps + 1) && calls[n - period * (laps + 1)..n - period * laps] == *unit
        {
            laps += 1;
        }
        laps
    }

    fn cycle_laps(&self) -> Option<usize> {
        (2..=MAX_CYCLE)
            .map(|p| self.laps(p))
            .filter(|&l| l >= 2)
            .max()
    }

    /// The lap that `sig` would start: a call that opens one more round of a cycle.
    fn cycle_laps_with(&self, sig: &Sig) -> Option<usize> {
        let n = self.calls.len();
        (2..=MAX_CYCLE)
            .filter(|&p| n >= p && self.calls[n - p].0 == *sig)
            .map(|p| self.laps(p))
            .filter(|&l| l >= 2)
            .max()
            .map(|l| l + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fail() -> Value {
        json!({"ok": false, "error": "No such file"})
    }

    #[test]
    fn an_identical_failure_is_noted_then_refused() {
        let mut g = ToolGuard::default();
        let a = json!({"path": "~/missing.txt"});
        assert!(g.before("read_file", &a).is_none());
        assert!(g.after("read_file", &a, &fail()).is_none());
        assert!(g.before("read_file", &a).is_none());
        assert!(
            g.after("read_file", &a, &fail())
                .unwrap()
                .contains("2 times")
        );
        let refusal = g.before("read_file", &a).unwrap();
        assert!(refusal.contains("3rd") && refusal.contains("Not run"));
    }

    #[test]
    fn a_change_on_the_machine_lets_a_failed_call_run_again() {
        let mut g = ToolGuard::default();
        let read = json!({"path": "~/a.txt"});
        g.after("read_file", &read, &fail());
        g.after("read_file", &read, &fail());
        g.after(
            "write_file",
            &json!({"path":"~/a.txt","content":"x"}),
            &json!({"ok":true}),
        );
        assert!(g.before("read_file", &read).is_none());
    }

    #[test]
    fn the_same_lookup_with_the_same_answer_is_noted_then_refused() {
        let mut g = ToolGuard::default();
        let q = json!({"query": "lagos weather"});
        let r = json!({"ok": true, "answer": "Sunny"});
        assert!(g.after("web_search", &q, &r).is_none());
        assert!(
            g.after("web_search", &q, &r)
                .unwrap()
                .contains("same result 2 times")
        );
        assert!(g.before("web_search", &q).is_none());
        g.after("web_search", &q, &r);
        assert!(
            g.before("web_search", &q)
                .unwrap()
                .contains("Not run again")
        );
        // A different answer is progress.
        let mut g = ToolGuard::default();
        g.after("web_search", &q, &r);
        assert!(
            g.after("web_search", &q, &json!({"ok":true,"answer":"Rain"}))
                .is_none()
        );
    }

    #[test]
    fn an_action_that_worked_is_not_done_twice() {
        let mut g = ToolGuard::default();
        let add = json!({"action":"add","kind":"reminder","text":"call mum","due":"in 10m"});
        assert!(g.before("remind", &add).is_none());
        g.after(
            "remind",
            &add,
            &json!({"ok":true,"id":"r7","fires_at":"18:10"}),
        );
        assert!(
            g.before("remind", &add)
                .unwrap()
                .contains("already succeeded")
        );
        // Live controls repeat legitimately: the next track, another key press.
        let next = json!({"action":"next"});
        g.after("media", &next, &json!({"ok":true}));
        assert!(g.before("media", &next).is_none());
        // Polling with the same command is normal.
        let poll = json!({"command":"curl -s localhost:3000/health"});
        g.after("run_shell", &poll, &json!({"ok":true,"stdout":"starting"}));
        assert!(g.before("run_shell", &poll).is_none());
        // Another call in between ends the streak.
        let mut g = ToolGuard::default();
        let typed = json!({"text":"hello","window":"Gedit"});
        g.after("type_text", &typed, &json!({"ok":true}));
        g.after("list_windows", &json!({}), &json!({"ok":true,"windows":[]}));
        assert!(g.before("type_text", &typed).is_none());
    }

    #[test]
    fn a_declined_call_is_not_asked_again() {
        let mut g = ToolGuard::default();
        let a = json!({"action":"shutdown"});
        g.after("power", &a, &json!({"ok":false,"denied":true}));
        assert!(g.before("power", &a).unwrap().contains("declined"));
    }

    #[test]
    fn distinct_failures_of_one_tool_get_a_recovery_hint() {
        let mut g = ToolGuard::default();
        for p in ["~/a", "~/b"] {
            assert!(g.after("list_dir", &json!({"path":p}), &fail()).is_none());
        }
        let note = g
            .after("list_dir", &json!({"path":"~/c"}), &fail())
            .unwrap();
        assert!(note.contains("3 times") && note.contains("Diagnose"));
    }

    #[test]
    fn a_cycle_of_calls_is_noticed_then_stopped() {
        let mut g = ToolGuard::default();
        let a = json!({"action":"read","window":"Firefox"});
        let b = json!({"action":"scroll","id":4});
        let same = json!({"ok":true,"controls":"[1] button \"Next\""});
        let mut notes = vec![];
        for _ in 0..3 {
            notes.push(g.after("ui", &a, &same));
            notes.push(g.after("ui", &b, &json!({"ok":true})));
        }
        assert!(notes.last().unwrap().as_ref().unwrap().contains("cycle"));
        assert!(g.before("ui", &a).unwrap().contains("cycle"));
    }

    #[test]
    fn ordinals_read_naturally() {
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(3), "3rd");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(22), "22nd");
    }
}
