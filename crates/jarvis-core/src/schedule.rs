//! Reminders, commitments and scheduled jobs that survive a restart.
//!
//! Modelled on EricTechPro/jarvis' store: a `reminder` clears itself once it has gone off,
//! a `commitment` (something the user said they'd do) stays open until they mark it done,
//! and a `job` is a brief Darling carries out itself at the set time, reporting back into
//! the conversation (Hermes #5712: results outside the conversation are forgotten work).
//! Repeating items move to their next time in local wall-clock time. Runs missed while
//! Darling was closed come back as one catch-up run, never a burst.
//!
//! Stored as JSON in the data folder, written atomically.

use chrono::{
    DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Weekday,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Reminder,
    Commitment,
    Job,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s.trim().to_lowercase().as_str() {
            "" | "reminder" | "timer" | "alarm" => Some(Kind::Reminder),
            "commitment" | "todo" | "task" => Some(Kind::Commitment),
            "job" | "scheduled_job" | "routine" => Some(Kind::Job),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Done,
    Dropped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    /// RFC 3339, local offset. None: no time (an open commitment).
    pub due: Option<String>,
    /// Canonical repeat rule ("daily", "weekdays", "every 2 hours", "mon,wed,fri").
    pub repeat: Option<String>,
    pub status: Status,
    #[serde(default)]
    pub paused: bool,
    pub created: String,
    /// When it last went off (nudge given, or job started).
    #[serde(default)]
    pub fired: Option<String>,
    /// A job's last report, short.
    #[serde(default)]
    pub last_result: Option<String>,
    #[serde(default)]
    pub finished: Option<String>,
}

impl Item {
    pub fn due_at(&self) -> Option<DateTime<Local>> {
        self.due
            .as_deref()
            .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
            .map(|d| d.with_timezone(&Local))
    }

    /// One line for the model and the list: "r3 reminder: call mum — Wed 17 Dec 18:00 (daily)".
    pub fn line(&self) -> String {
        let when = self
            .due_at()
            .map(|d| format!(" — {}", d.format("%a %-d %b %H:%M")))
            .unwrap_or_default();
        let rep = self
            .repeat
            .as_deref()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        let paused = if self.paused { " [paused]" } else { "" };
        let kind = match self.kind {
            Kind::Reminder => "reminder",
            Kind::Commitment => "commitment",
            Kind::Job => "job",
        };
        format!("{} {kind}: {}{when}{rep}{paused}", self.id, self.text)
    }
}

// ------------------------------------------------------------------ time words

fn unit_secs(u: &str) -> Option<i64> {
    Some(match u {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3_600,
        "d" | "day" | "days" => 86_400,
        "w" | "wk" | "week" | "weeks" => 604_800,
        _ => return None,
    })
}

fn parse_clock(s: &str) -> Option<NaiveTime> {
    let s = s.trim().trim_start_matches("at ").trim().to_lowercase();
    let (body, pm, am) = if let Some(b) = s.strip_suffix("pm") {
        (b.trim().to_string(), true, false)
    } else if let Some(b) = s.strip_suffix("am") {
        (b.trim().to_string(), false, true)
    } else {
        (s.clone(), false, false)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?),
        None => (body.trim().parse::<u32>().ok()?, 0),
    };
    let h = match (h, pm, am) {
        (12, false, true) => 0,
        (h, true, _) if h < 12 => h + 12,
        (h, _, _) => h,
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

fn local(dt: NaiveDateTime) -> Option<DateTime<Local>> {
    Local.from_local_datetime(&dt).earliest()
}

/// Reads a due time: "in 90s", "in 1h30m", "in 2 days", "10 minutes", "18:30", "6pm",
/// "tomorrow", "tomorrow 9:00", "tonight", YYYY-MM-DDTHH:MM[:SS], or YYYY-MM-DD (10:00).
/// `None` when it can't be read.
pub fn parse_due(text: &str, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let s = text.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    // Relative: "in 10m", "10 minutes", "1h 30m", "in 2 days".
    let rel = s.strip_prefix("in ").unwrap_or(&s).replace(" and ", " ");
    let re = regex::Regex::new(r"^(?:(\d+(?:\.\d+)?)\s*([a-z]+)\s*)+$").ok()?;
    if re.is_match(rel.trim()) {
        // "9am" looks like a number and a unit too; only real units count as relative.
        let part = regex::Regex::new(r"(\d+(?:\.\d+)?)\s*([a-z]+)").ok()?;
        let secs: Option<f64> = part
            .captures_iter(&rel)
            .map(|c| Some(c[1].parse::<f64>().ok()? * unit_secs(&c[2])? as f64))
            .sum();
        if let Some(secs) = secs.filter(|s| *s >= 1.0) {
            return Some(now + Duration::seconds(secs.round() as i64));
        }
    }
    let today = now.date_naive();
    let tomorrow = today.succ_opt()?;
    match s.as_str() {
        "tonight" => {
            let t = local(today.and_hms_opt(20, 0, 0)?)?;
            return Some(if t > now { t } else { now + Duration::hours(1) });
        }
        "tomorrow" => return local(tomorrow.and_hms_opt(9, 0, 0)?),
        "this evening" | "evening" => {
            return local(today.and_hms_opt(18, 0, 0)?).filter(|t| *t > now);
        }
        "noon" | "midday" => {
            let t = local(today.and_hms_opt(12, 0, 0)?)?;
            return Some(if t > now {
                t
            } else {
                local(tomorrow.and_hms_opt(12, 0, 0)?)?
            });
        }
        _ => {}
    }
    if let Some(rest) = s.strip_prefix("tomorrow") {
        let t = parse_clock(rest.trim_start_matches([' ', ',']))?;
        return local(tomorrow.and_time(t));
    }
    if let Some(rest) = s.strip_prefix("today") {
        let t = parse_clock(rest.trim_start_matches([' ', ',']))?;
        return local(today.and_time(t));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(&s.to_uppercase(), fmt) {
            return local(dt);
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(text.trim()) {
        return Some(dt.with_timezone(&Local));
    }
    if let Ok(d) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
        return local(d.and_hms_opt(10, 0, 0)?);
    }
    // A bare clock time: the next time it comes round.
    let t = parse_clock(&s)?;
    let at = local(today.and_time(t))?;
    if at > now {
        Some(at)
    } else {
        local(tomorrow.and_time(t))
    }
}

// ------------------------------------------------------------------ repeats

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    /// A fixed step (every N minutes or hours).
    Every(Duration),
    /// Every N days at the same wall-clock time, optionally only on some weekdays.
    Days(i64, Option<Vec<Weekday>>),
    /// Every N months, same day (clamped to the month's end) and time.
    Months(u32),
}

/// Repeating more often than this would nag, and each nudge can cost a model call.
pub const MIN_REPEAT_MINUTES: i64 = 5;

fn weekday(w: &str) -> Option<Weekday> {
    Some(match w.trim_end_matches('s') {
        "sun" | "sunday" => Weekday::Sun,
        "mon" | "monday" => Weekday::Mon,
        "tue" | "tues" | "tuesday" => Weekday::Tue,
        "wed" | "wednesday" => Weekday::Wed,
        "thu" | "thur" | "thurs" | "thursday" => Weekday::Thu,
        "fri" | "friday" => Weekday::Fri,
        "sat" | "saturday" => Weekday::Sat,
        _ => return None,
    })
}

/// Repeat text → (canonical spec, rule). `Ok(None)` for "none"; `Err` when unreadable.
pub fn parse_repeat(text: &str) -> Result<Option<(String, Rule)>, String> {
    let mut s = text
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for p in ["repeat ", "repeats ", "repeating ", "recurring "] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
        }
    }
    if matches!(s.as_str(), "" | "none" | "never" | "no" | "off" | "once") {
        return Ok(None);
    }
    let named = match s.as_str() {
        "daily" | "every day" | "each day" | "every morning" | "every evening" | "every night" => {
            "daily"
        }
        "weekdays" | "every weekday" | "on weekdays" => "weekdays",
        "weekends" | "every weekend" | "on weekends" => "sat,sun",
        "weekly" | "every week" => "weekly",
        "monthly" | "every month" => "monthly",
        "yearly" | "annually" | "every year" => "every 12 months",
        "hourly" | "every hour" => "every 1 hour",
        "fortnightly" => "every 2 weeks",
        other => other,
    }
    .to_string();
    let bad = || {
        format!(
            "Couldn't read the repeat \"{text}\". Use daily, weekdays, weekly, monthly, \"every 2 hours\" (5 minutes or more) or days like \"mon,wed,fri\"."
        )
    };
    match named.as_str() {
        "daily" => return Ok(Some(("daily".into(), Rule::Days(1, None)))),
        "weekdays" => {
            use Weekday::*;
            return Ok(Some((
                "weekdays".into(),
                Rule::Days(1, Some(vec![Mon, Tue, Wed, Thu, Fri])),
            )));
        }
        "weekly" => return Ok(Some(("weekly".into(), Rule::Days(7, None)))),
        "monthly" => return Ok(Some(("monthly".into(), Rule::Months(1)))),
        _ => {}
    }
    let every = regex::Regex::new(r"^every (\d+) ?([a-z]+)$").expect("regex");
    if let Some(c) = every.captures(&named) {
        let n: i64 = c[1].parse().map_err(|_| bad())?;
        if !(1..=1000).contains(&n) {
            return Err(bad());
        }
        let u = c[2].trim_end_matches('s');
        let plural = |w: &str| format!("every {n} {w}{}", if n == 1 { "" } else { "s" });
        return match u {
            "m" | "min" | "minute" | "h" | "hr" | "hour" => {
                let hours = u.starts_with('h');
                let mins = if hours { n * 60 } else { n };
                if mins < MIN_REPEAT_MINUTES {
                    return Err(bad());
                }
                Ok(Some((
                    plural(if hours { "hour" } else { "minute" }),
                    Rule::Every(Duration::minutes(mins)),
                )))
            }
            "d" | "day" => Ok(Some((
                if n == 1 {
                    "daily".into()
                } else {
                    plural("day")
                },
                Rule::Days(n, None),
            ))),
            "w" | "wk" | "week" => Ok(Some((
                if n == 1 {
                    "weekly".into()
                } else {
                    plural("week")
                },
                Rule::Days(7 * n, None),
            ))),
            "mo" | "month" => Ok(Some((
                if n == 1 {
                    "monthly".into()
                } else {
                    plural("month")
                },
                Rule::Months(n as u32),
            ))),
            "y" | "yr" | "year" => Ok(Some((plural("year"), Rule::Months(12 * n as u32)))),
            _ => Err(bad()),
        };
    }
    let words: Vec<&str> = named
        .trim_start_matches("every ")
        .trim_start_matches("on ")
        .trim_start_matches("each ")
        .split(|c: char| c == ',' || c == '&' || c == '/' || c.is_whitespace())
        .filter(|w| !w.is_empty() && *w != "and")
        .collect();
    if !words.is_empty() && words.iter().all(|w| weekday(w).is_some()) {
        let mut days: Vec<Weekday> = words.iter().filter_map(|w| weekday(w)).collect();
        days.sort_by_key(|d| d.num_days_from_sunday());
        days.dedup();
        if days.len() == 7 {
            return Ok(Some(("daily".into(), Rule::Days(1, None))));
        }
        let spec = days
            .iter()
            .map(|d| format!("{d:?}").to_lowercase())
            .collect::<Vec<_>>()
            .join(",");
        return Ok(Some((spec, Rule::Days(1, Some(days)))));
    }
    Err(bad())
}

fn add_months(d: NaiveDateTime, months: u32) -> Option<NaiveDateTime> {
    let total = d.year() * 12 + d.month0() as i32 + months as i32;
    let (y, m0) = (total.div_euclid(12), total.rem_euclid(12) as u32);
    let mut day = d.day();
    loop {
        if let Some(date) = NaiveDate::from_ymd_opt(y, m0 + 1, day) {
            return Some(date.and_time(d.time()));
        }
        day = day.checked_sub(1)?;
    }
}

/// The first occurrence of `rule` (anchored at `start`) strictly after `after`.
pub fn next_after(
    rule: &Rule,
    start: DateTime<Local>,
    after: DateTime<Local>,
) -> Option<DateTime<Local>> {
    match rule {
        Rule::Every(step) => {
            if start > after {
                return Some(start);
            }
            let n = (after - start).num_seconds() / step.num_seconds().max(1) + 1;
            Some(start + *step * n as i32)
        }
        Rule::Months(n) => {
            let base = start.naive_local();
            for k in 0..1200u32 {
                let t = local(add_months(base, k * n)?)?;
                if t > after {
                    return Some(t);
                }
            }
            None
        }
        Rule::Days(n, on) => {
            let base = start.naive_local();
            let skip = ((after.date_naive() - base.date()).num_days() - 1).max(0);
            let mut k = skip - skip % n;
            for _ in 0..800 {
                let t = local(base + Duration::days(k))?;
                if t > after && on.as_ref().is_none_or(|days| days.contains(&t.weekday())) {
                    return Some(t);
                }
                k += n;
            }
            None
        }
    }
}

// ------------------------------------------------------------------ the store

#[derive(Default, Serialize, Deserialize)]
struct File {
    next: u64,
    items: Vec<Item>,
}

pub struct Schedule {
    path: PathBuf,
    file: Mutex<File>,
}

fn rfc(t: DateTime<Local>) -> String {
    t.to_rfc3339()
}

impl Schedule {
    pub fn new(data_dir: &Path) -> Schedule {
        let path = data_dir.join("schedule.json");
        let file = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Schedule {
            path,
            file: Mutex::new(file),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, File> {
        self.file.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, f: &File) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(f).map_err(|e| e.to_string())?,
        )
        .and_then(|_| std::fs::rename(&tmp, &self.path))
        .map_err(|e| e.to_string())
    }

    /// Saves a new item. A repeating one needs a due time (its first occurrence).
    pub fn add(
        &self,
        kind: Kind,
        text: &str,
        due: Option<&str>,
        repeat: Option<&str>,
        now: DateTime<Local>,
    ) -> Result<Item, String> {
        let text = text.trim();
        if text.chars().count() < 2 {
            return Err("text is required".into());
        }
        let due = match due.map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => Some(parse_due(d, now).ok_or_else(|| {
                format!("Couldn't read \"{d}\" as a time. Use \"in 10m\", \"tomorrow 9:00\", \"tonight\" or YYYY-MM-DDTHH:MM.")
            })?),
            None => None,
        };
        let repeat = match repeat {
            Some(r) => parse_repeat(r)?,
            None => None,
        };
        if repeat.is_some() && due.is_none() {
            return Err("A repeating item needs due: its first time.".into());
        }
        if kind != Kind::Commitment && due.is_none() {
            return Err("A reminder or job needs due: when it should happen.".into());
        }
        let mut f = self.lock();
        f.next += 1;
        let prefix = match kind {
            Kind::Reminder => "r",
            Kind::Commitment => "c",
            Kind::Job => "j",
        };
        let item = Item {
            id: format!("{prefix}{}", f.next),
            kind,
            text: text.chars().take(kind_limit(kind)).collect(),
            due: due.map(rfc),
            repeat: repeat.map(|(spec, _)| spec),
            status: Status::Open,
            paused: false,
            created: rfc(now),
            fired: None,
            last_result: None,
            finished: None,
        };
        f.items.push(item.clone());
        self.save(&f)?;
        Ok(item)
    }

    /// Open items, soonest first, undated last.
    pub fn open(&self) -> Vec<Item> {
        let mut v: Vec<Item> = self
            .lock()
            .items
            .iter()
            .filter(|i| i.status == Status::Open)
            .cloned()
            .collect();
        v.sort_by_key(|i| i.due_at().map(|d| d.timestamp()).unwrap_or(i64::MAX));
        v
    }

    fn find<'a>(f: &'a mut File, key: &str) -> Result<&'a mut Item, String> {
        let k = key.trim().to_lowercase();
        if let Some(i) = f.items.iter().position(|i| i.id == k) {
            return Ok(&mut f.items[i]);
        }
        let hits: Vec<usize> = f
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.status == Status::Open && i.text.to_lowercase().contains(&k))
            .map(|(n, _)| n)
            .collect();
        match hits.as_slice() {
            [one] => Ok(&mut f.items[*one]),
            [] => Err(format!("Nothing open matches \"{key}\".")),
            _ => Err(format!("Several items match \"{key}\"; use the id.")),
        }
    }

    /// Marks done or dropped, pauses or resumes, or moves the due time or repeat. Done on a
    /// repeating item ticks off this time and moves it to the next.
    pub fn update(
        &self,
        key: &str,
        status: Option<&str>,
        due: Option<&str>,
        repeat: Option<&str>,
        paused: Option<bool>,
        now: DateTime<Local>,
    ) -> Result<Item, String> {
        let mut f = self.lock();
        let item = Self::find(&mut f, key)?;
        if let Some(d) = due.map(str::trim).filter(|d| !d.is_empty()) {
            item.due = if d == "none" {
                None
            } else {
                Some(rfc(parse_due(d, now).ok_or_else(|| {
                    format!("Couldn't read \"{d}\" as a time.")
                })?))
            };
            item.fired = None;
        }
        if let Some(r) = repeat {
            item.repeat = parse_repeat(r)?.map(|(s, _)| s);
        }
        if let Some(p) = paused {
            item.paused = p;
        }
        match status.map(|s| s.trim().to_lowercase()) {
            Some(s) if s == "done" => {
                if !advance(item, now) {
                    item.status = Status::Done;
                    item.finished = Some(rfc(now));
                }
            }
            Some(s) if s == "dropped" || s == "remove" || s == "cancel" => {
                item.status = Status::Dropped;
                item.finished = Some(rfc(now));
            }
            Some(s) if s == "open" => item.status = Status::Open,
            _ => {}
        }
        let out = item.clone();
        self.save(&f)?;
        Ok(out)
    }

    /// Brings an item back later: "in 10m", "tomorrow", "tonight" or a time. Without a key,
    /// the one that went off most recently. A cleared reminder comes back too.
    pub fn snooze(
        &self,
        key: Option<&str>,
        until: &str,
        now: DateTime<Local>,
    ) -> Result<Item, String> {
        let until = if until.trim().is_empty() {
            "in 10m"
        } else {
            until
        };
        let at = parse_due(until, now)
            .filter(|t| *t > now)
            .ok_or_else(|| format!("Couldn't read \"{until}\" as a time ahead."))?;
        let mut f = self.lock();
        let item = match key.map(str::trim).filter(|k| !k.is_empty()) {
            Some(k) => Self::find(&mut f, k)?,
            None => {
                let i = f
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.fired.is_some())
                    .max_by_key(|(_, i)| i.fired.clone())
                    .map(|(n, _)| n)
                    .ok_or("Nothing has gone off yet to snooze.")?;
                &mut f.items[i]
            }
        };
        item.due = Some(rfc(at));
        item.status = Status::Open;
        item.fired = None;
        item.finished = None;
        let out = item.clone();
        self.save(&f)?;
        Ok(out)
    }

    /// Everything due by `now`, marked as gone off: a reminder clears (or moves to its next
    /// time), a commitment is nudged once (a repeating one moves on), a job moves on or
    /// closes. Overdue repeats skip to their next future time: one catch-up, not a burst.
    pub fn take_due(&self, now: DateTime<Local>) -> Vec<Item> {
        let mut f = self.lock();
        let mut fired = vec![];
        for item in f.items.iter_mut() {
            if item.status != Status::Open
                || item.paused
                || item.fired.is_some() && item.repeat.is_none()
            {
                continue;
            }
            let Some(due) = item.due_at() else { continue };
            if due > now {
                continue;
            }
            fired.push(item.clone());
            item.fired = Some(rfc(now));
            let repeats = advance(item, now);
            if !repeats && item.kind != Kind::Commitment {
                item.status = Status::Done;
                item.finished = Some(rfc(now));
            }
        }
        if !fired.is_empty() {
            let _ = self.save(&f);
        }
        fired
    }

    pub fn record_result(&self, id: &str, result: &str) {
        let mut f = self.lock();
        if let Some(i) = f.items.iter_mut().find(|i| i.id == id) {
            i.last_result = Some(result.chars().take(400).collect());
            let _ = self.save(&f);
        }
    }

    /// Deletes finished items older than a week. Open ones are never touched.
    pub fn clear_finished(&self, now: DateTime<Local>) -> usize {
        let mut f = self.lock();
        let before = f.items.len();
        f.items.retain(|i| {
            i.status == Status::Open
                || i.finished
                    .as_deref()
                    .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                    .is_none_or(|t| (now - t.with_timezone(&Local)).num_days() < 7)
        });
        let gone = before - f.items.len();
        if gone > 0 {
            let _ = self.save(&f);
        }
        gone
    }

    /// A short block for the prompt: what's open and soon (EricTechPro lists commitments in
    /// the memory section so the model can bring them up).
    pub fn brief(&self, now: DateTime<Local>, max: usize) -> String {
        let open = self.open();
        if open.is_empty() {
            return String::new();
        }
        let lines: Vec<String> = open
            .iter()
            .take(max)
            .map(|i| {
                let over = i.due_at().is_some_and(|d| d < now) && i.kind == Kind::Commitment;
                format!("- {}{}", i.line(), if over { " (overdue)" } else { "" })
            })
            .collect();
        lines.join("\n")
    }
}

fn kind_limit(kind: Kind) -> usize {
    if kind == Kind::Job { 4_000 } else { 200 }
}

/// Moves a repeating item to its next time after `now`. False when it doesn't repeat.
fn advance(item: &mut Item, now: DateTime<Local>) -> bool {
    let Some(spec) = item.repeat.clone() else {
        return false;
    };
    let Ok(Some((_, rule))) = parse_repeat(&spec) else {
        return false;
    };
    let Some(start) = item.due_at() else {
        return false;
    };
    match next_after(&rule, start, now.max(start)) {
        Some(next) => {
            item.due = Some(rfc(next));
            item.status = Status::Open;
            item.finished = None;
            if item.kind != Kind::Commitment {
                item.fired = None;
            }
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Local> {
        local(NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()).unwrap()
    }

    #[test]
    fn reads_due_times() {
        let now = at("2026-12-16 14:00");
        assert_eq!(parse_due("in 10m", now), Some(at("2026-12-16 14:10")));
        assert_eq!(parse_due("1h 30m", now), Some(at("2026-12-16 15:30")));
        assert_eq!(parse_due("in 2 days", now), Some(at("2026-12-18 14:00")));
        assert_eq!(parse_due("18:30", now), Some(at("2026-12-16 18:30")));
        assert_eq!(parse_due("9am", now), Some(at("2026-12-17 09:00")));
        assert_eq!(parse_due("6pm", now), Some(at("2026-12-16 18:00")));
        assert_eq!(parse_due("tomorrow", now), Some(at("2026-12-17 09:00")));
        assert_eq!(
            parse_due("tomorrow at 7:15", now),
            Some(at("2026-12-17 07:15"))
        );
        assert_eq!(parse_due("tonight", now), Some(at("2026-12-16 20:00")));
        assert_eq!(
            parse_due("2026-12-24T08:00", now),
            Some(at("2026-12-24 08:00"))
        );
        assert_eq!(parse_due("2026-12-24", now), Some(at("2026-12-24 10:00")));
        assert_eq!(parse_due("whenever", now), None);
    }

    #[test]
    fn reads_repeats_and_finds_next_times() {
        assert_eq!(
            parse_repeat("every weekday").unwrap().unwrap().0,
            "weekdays"
        );
        assert_eq!(
            parse_repeat("mon, wed and fri").unwrap().unwrap().0,
            "mon,wed,fri"
        );
        assert_eq!(
            parse_repeat("every 2 hours").unwrap().unwrap().0,
            "every 2 hours"
        );
        assert!(parse_repeat("every 1 minute").is_err());
        assert!(parse_repeat("sometimes").is_err());
        assert_eq!(parse_repeat("none").unwrap(), None);
        // Friday 2026-12-18 09:00, weekdays: next after Friday noon is Monday 09:00.
        let (_, wk) = parse_repeat("weekdays").unwrap().unwrap();
        assert_eq!(
            next_after(&wk, at("2026-12-18 09:00"), at("2026-12-18 12:00")),
            Some(at("2026-12-21 09:00"))
        );
        let (_, m) = parse_repeat("monthly").unwrap().unwrap();
        assert_eq!(
            next_after(&m, at("2027-01-31 08:00"), at("2027-01-31 09:00")),
            Some(at("2027-02-28 08:00"))
        );
        let (_, h) = parse_repeat("every 2 hours").unwrap().unwrap();
        assert_eq!(
            next_after(&h, at("2026-12-16 08:00"), at("2026-12-16 13:00")),
            Some(at("2026-12-16 14:00"))
        );
    }

    #[test]
    fn reminders_fire_once_and_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("darling-sched-{}", std::process::id()));
        let now = at("2026-12-16 14:00");
        let s = Schedule::new(&dir);
        let r = s
            .add(Kind::Reminder, "call mum", Some("in 10m"), None, now)
            .unwrap();
        let d = s
            .add(
                Kind::Reminder,
                "stand up",
                Some("in 1h"),
                Some("daily"),
                now,
            )
            .unwrap();
        let c = s
            .add(Kind::Commitment, "finish the slides", None, None, now)
            .unwrap();
        assert!(s.add(Kind::Reminder, "x y", None, None, now).is_err());
        assert!(s.take_due(now).is_empty());
        // Restart: a new store reads the same file.
        let s = Schedule::new(&dir);
        assert_eq!(s.open().len(), 3);
        // Two days later: the one-off fires once; the daily fires once and moves on.
        let later = at("2026-12-18 16:00");
        let fired: Vec<String> = s.take_due(later).into_iter().map(|i| i.id).collect();
        assert_eq!(fired, vec![r.id.clone(), d.id.clone()]);
        assert!(s.take_due(later).is_empty());
        let daily = s.open().into_iter().find(|i| i.id == d.id).unwrap();
        assert_eq!(daily.due_at(), Some(at("2026-12-19 15:00")));
        assert!(s.open().iter().all(|i| i.id != r.id));
        // Snooze brings back the reminder that just went off.
        let back = s.snooze(Some(&r.id), "in 10m", later).unwrap();
        assert_eq!(back.due_at(), Some(at("2026-12-18 16:10")));
        assert_eq!(
            s.update("slides", Some("done"), None, None, None, later)
                .unwrap()
                .status,
            Status::Done
        );
        assert!(s.brief(later, 10).contains("call mum"));
        assert_eq!(c.kind, Kind::Commitment);
        let _ = std::fs::remove_dir_all(dir);
    }
}
