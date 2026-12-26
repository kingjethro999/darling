//! Proactive intelligence: quiet-hours politeness, once-per-day morning/return briefings,
//! upcoming calendar heads-ups, long-running shell process completion notices, and
//! connectivity-restored announcements.

use crate::{agents, calendar, schedule};
use chrono::{DateTime, Local, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

const MAX_ANNOUNCED: usize = 100;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProactiveState {
    pub last_briefing_date: Option<String>,
    pub announced_events: Vec<String>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl ProactiveState {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("proactive.json");
        let mut state: Self = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        state.path = Some(path);
        state
    }

    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    pub fn briefing_due(&self, now: DateTime<Local>) -> bool {
        let hour = now.hour();
        if !(6..=21).contains(&hour) {
            return false;
        }
        let today = now.format("%Y-%m-%d").to_string();
        self.last_briefing_date.as_deref() != Some(today.as_str())
    }

    pub fn mark_briefing_sent(&mut self, now: DateTime<Local>) {
        self.last_briefing_date = Some(now.format("%Y-%m-%d").to_string());
        self.save();
    }

    pub fn mark_event_announced(&mut self, key: String) -> bool {
        if self.announced_events.iter().any(|x| x == &key) {
            return false;
        }
        self.announced_events.push(key);
        if self.announced_events.len() > MAX_ANNOUNCED {
            let drop_n = self.announced_events.len() - MAX_ANNOUNCED;
            self.announced_events.drain(..drop_n);
        }
        self.save();
        true
    }
}

/// Suppresses non-urgent proactive speech during quiet hours (23:00–07:00), while busy,
/// or when spoken replies are turned off.
pub fn allow_speech(now: DateTime<Local>, urgent: bool, busy: bool, spoken_pref: bool) -> bool {
    if !spoken_pref || busy {
        return false;
    }
    if urgent {
        return true;
    }
    let h = now.hour();
    !(h >= 23 || h < 7)
}

/// Builds a warm, concise once-per-day heads-up when there is something worth reporting.
/// Returns `None` on quiet days so Darling never spams.
pub fn build_briefing(
    name: &str,
    now: DateTime<Local>,
    reminders: &[schedule::Item],
    calendar_summary: Option<&str>,
    finished_agents: &[agents::JobView],
) -> Option<String> {
    let today = now.date_naive();
    let mut parts = vec![];
    let overdue = reminders
        .iter()
        .filter(|i| i.due_at().is_some_and(|d| d < now))
        .count();
    let due_today = reminders
        .iter()
        .filter(|i| {
            i.due_at()
                .is_some_and(|d| d >= now && d.date_naive() == today)
        })
        .count();
    if overdue > 0 {
        parts.push(format!(
            "{overdue} overdue reminder{}",
            if overdue == 1 { "" } else { "s" }
        ));
    }
    if due_today > 0 {
        parts.push(format!(
            "{due_today} reminder{} due today",
            if due_today == 1 { "" } else { "s" }
        ));
    }
    if let Some(cal) = calendar_summary.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(cal.to_string());
    }
    let done_agents = finished_agents
        .iter()
        .filter(|j| j.state == agents::State::Done)
        .count();
    if done_agents > 0 {
        parts.push(format!(
            "{done_agents} finished background task{}",
            if done_agents == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        return None;
    }
    let greet = match now.hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    let who = if name.trim().is_empty() || name == "the user" {
        String::new()
    } else {
        format!(", {}", name.trim())
    };
    Some(format!("{greet}{who}. You have {}.", parts.join(", ")))
}

/// Returns one-time alerts for calendar events starting in 5–12 minutes.
pub fn upcoming_event_alerts(
    events: &[calendar::Event],
    now: DateTime<Local>,
    state: &mut ProactiveState,
) -> Vec<String> {
    let local_now = now.naive_local();
    let mut alerts = vec![];
    for ev in events {
        if ev.all_day {
            continue;
        }
        let mins = (ev.start - local_now).num_minutes();
        if (5..=12).contains(&mins) {
            let key = format!("{}@{}", ev.uid, ev.start.format("%Y-%m-%dT%H:%M"));
            if state.mark_event_announced(key) {
                let where_txt = if ev.location.trim().is_empty() {
                    String::new()
                } else {
                    format!(" ({})", ev.location.trim())
                };
                alerts.push(format!(
                    "Heads up: {} starts in {mins} minutes{where_txt}.",
                    ev.title,
                ));
            }
        }
    }
    alerts
}

/// Tracks background shell processes from `procs.list()` and emits a concise heads-up
/// when a long-running command (>20 s) finishes or exits with an error.
#[derive(Default)]
pub struct ProcWatcher {
    running_secs: HashMap<String, (String, u64)>,
}

impl ProcWatcher {
    pub fn check(&mut self, list_json: &Value) -> Vec<String> {
        let mut alerts = vec![];
        let mut seen_running = HashMap::new();
        if let Some(items) = list_json["processes"].as_array() {
            for p in items {
                let Some(id) = p["id"].as_str() else {
                    continue;
                };
                let cmd = p["command"].as_str().unwrap_or("command").to_string();
                let running = p["running"].as_bool().unwrap_or(false);
                let elapsed = p["elapsed_secs"].as_u64().unwrap_or(0);
                if running {
                    seen_running.insert(id.to_string(), (cmd, elapsed));
                } else if let Some((prev_cmd, prev_secs)) = self.running_secs.remove(id)
                    && prev_secs.max(elapsed) >= 20
                {
                    let short: String = prev_cmd.chars().take(60).collect();
                    let code = p["exit_code"].as_i64();
                    let status = match code {
                        Some(0) => "finished cleanly".into(),
                        Some(c) => format!("exited with code {c}"),
                        None => "finished".into(),
                    };
                    alerts.push(format!("Background command {id} ({short}) {status}."));
                }
            }
        }
        self.running_secs = seen_running;
        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn quiet_hours_and_urgency_gate() {
        let night = Local.with_ymd_and_hms(2026, 12, 26, 2, 0, 0).unwrap();
        let day = Local.with_ymd_and_hms(2026, 12, 26, 10, 0, 0).unwrap();
        assert!(!allow_speech(night, false, false, true));
        assert!(allow_speech(night, true, false, true));
        assert!(allow_speech(day, false, false, true));
        assert!(!allow_speech(day, false, true, true));
        assert!(!allow_speech(day, true, false, false));
    }

    #[test]
    fn briefing_dedups_daily_and_skips_empty_days() {
        let dir = std::env::temp_dir().join(format!("darling-proactive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = ProactiveState::load(&dir);
        let morning = Local.with_ymd_and_hms(2026, 12, 26, 9, 0, 0).unwrap();
        assert!(st.briefing_due(morning));
        assert!(build_briefing("Sam", morning, &[], None, &[]).is_none());
        let line = build_briefing(
            "Sam",
            morning,
            &[],
            Some("2 meetings on your calendar"),
            &[],
        )
        .unwrap();
        assert!(line.contains("Good morning, Sam") && line.contains("2 meetings"));
        st.mark_briefing_sent(morning);
        assert!(!st.briefing_due(morning));
        let reloaded = ProactiveState::load(&dir);
        assert!(!reloaded.briefing_due(morning));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn proc_watcher_reports_finished_long_commands_only() {
        let mut pw = ProcWatcher::default();
        assert!(
            pw.check(&json!({"processes": [{"id":"p1","command":"cargo build","running":true,"elapsed_secs":25},{"id":"p2","command":"echo hi","running":true,"elapsed_secs":2}]}))
                .is_empty()
        );
        let alerts = pw.check(&json!({"processes": [{"id":"p1","command":"cargo build","running":false,"elapsed_secs":30,"exit_code":0},{"id":"p2","command":"echo hi","running":false,"elapsed_secs":3,"exit_code":0}]}));
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].contains("p1") && alerts[0].contains("finished cleanly"));
    }
}
