//! Focus sessions: a timed block of work ("focus for 45 minutes on the report"). While it
//! runs, the shell glances at the window in front every 20 seconds; staying on a
//! distraction for two glances in a row earns one gentle nudge, at most every three
//! minutes, and the end of the block is announced (EricTechPro/jarvis's focus mode).

use chrono::{DateTime, Duration, Local};

pub const CHECK_SECS: u64 = 20;
const DRIFT_CHECKS: u32 = 2;
const NUDGE_GAP_MINUTES: i64 = 3;
pub const MIN_MINUTES: i64 = 5;
pub const MAX_MINUTES: i64 = 240;

/// Matched against the front window's title (browsers put the site's name there).
pub const DEFAULT_DISTRACTIONS: &[&str] = &[
    "YouTube",
    "Reddit",
    "Twitter",
    "/ X",
    "TikTok",
    "Instagram",
    "Facebook",
    "Netflix",
    "Twitch",
    "Steam",
    "Epic Games",
    "Roblox",
    "Minecraft",
    "Prime Video",
    "Disney+",
    "9GAG",
    "WhatsApp",
    "Telegram",
    "Discord",
];

#[derive(Clone, Debug)]
pub struct Focus {
    pub task: String,
    pub started: DateTime<Local>,
    pub until: DateTime<Local>,
    pub distractions: Vec<String>,
    drift: u32,
    last_nudge: Option<DateTime<Local>>,
    pub nudges: u32,
}

/// What a glance found.
#[derive(Debug, PartialEq)]
pub enum Check {
    Fine,
    /// Say this to bring them back.
    Nudge(String),
    /// The block is over; say this.
    Done(String),
}

impl Focus {
    pub fn start(minutes: i64, task: &str, distractions: &[String], now: DateTime<Local>) -> Self {
        let minutes = minutes.clamp(MIN_MINUTES, MAX_MINUTES);
        let distractions = if distractions.is_empty() {
            DEFAULT_DISTRACTIONS.iter().map(|s| s.to_string()).collect()
        } else {
            distractions.to_vec()
        };
        Focus {
            task: task.trim().to_string(),
            started: now,
            until: now + Duration::minutes(minutes),
            distractions,
            drift: 0,
            last_nudge: None,
            nudges: 0,
        }
    }

    pub fn minutes_left(&self, now: DateTime<Local>) -> i64 {
        ((self.until - now).num_seconds().max(0) + 59) / 60
    }

    /// The distraction a window title shows, if any (case-insensitive).
    pub fn distraction(&self, title: &str) -> Option<&str> {
        let t = title.to_lowercase();
        self.distractions
            .iter()
            .find(|d| !d.trim().is_empty() && t.contains(&d.trim().to_lowercase()))
            .map(String::as_str)
    }

    /// One glance at the front window.
    pub fn check(&mut self, front_title: &str, now: DateTime<Local>) -> Check {
        if now >= self.until {
            let mins = (self.until - self.started).num_minutes();
            let what = if self.task.is_empty() {
                String::new()
            } else {
                format!(" on {}", self.task)
            };
            return Check::Done(format!(
                "That's your {mins} minutes of focus{what} done. Nice work. Take a short break."
            ));
        }
        let Some(d) = self.distraction(front_title).map(str::to_string) else {
            self.drift = 0;
            return Check::Fine;
        };
        self.drift += 1;
        let quiet = self
            .last_nudge
            .is_some_and(|t| now - t < Duration::minutes(NUDGE_GAP_MINUTES));
        if self.drift < DRIFT_CHECKS || quiet {
            return Check::Fine;
        }
        self.last_nudge = Some(now);
        self.nudges += 1;
        let left = self.minutes_left(now);
        let back = if self.task.is_empty() {
            "back to it".to_string()
        } else {
            format!("back to {}", self.task)
        };
        Check::Nudge(format!(
            "Hey, that's {d}. {left} minutes of focus left; let's get {back}."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn nudges_after_two_glances_and_not_too_often_then_ends() {
        let t0 = Local.with_ymd_and_hms(2026, 12, 16, 9, 0, 0).unwrap();
        let mut f = Focus::start(30, "the report", &[], t0);
        assert_eq!(f.minutes_left(t0), 30);
        assert_eq!(f.check("report.docx - LibreOffice Writer", t0), Check::Fine);
        let s = |m: i64| t0 + Duration::seconds(m);
        // One glance at YouTube is fine; the second in a row nudges.
        assert_eq!(
            f.check("Lo-fi beats - YouTube — Mozilla Firefox", s(20)),
            Check::Fine
        );
        match f.check("Lo-fi beats - YouTube — Mozilla Firefox", s(40)) {
            Check::Nudge(t) => assert!(t.contains("YouTube") && t.contains("the report")),
            other => panic!("expected a nudge, got {other:?}"),
        }
        // Still there a minute later: quiet (one nudge per three minutes).
        assert_eq!(f.check("YouTube", s(60)), Check::Fine);
        assert!(matches!(f.check("YouTube", s(240)), Check::Nudge(_)));
        assert_eq!(f.nudges, 2);
        // Back to work resets the run.
        assert_eq!(f.check("report.docx", s(260)), Check::Fine);
        assert!(
            matches!(f.check("x", t0 + Duration::minutes(30)), Check::Done(t) if t.contains("30 minutes"))
        );
    }

    #[test]
    fn custom_list_and_limits() {
        let t0 = Local::now();
        let f = Focus::start(1, "", &["chess.com".into()], t0);
        assert_eq!(f.minutes_left(t0), MIN_MINUTES);
        assert_eq!(
            f.distraction("Play Chess Online - Chess.com"),
            Some("chess.com")
        );
        assert_eq!(f.distraction("YouTube"), None);
        assert_eq!(Focus::start(999, "", &[], t0).minutes_left(t0), MAX_MINUTES);
    }
}
