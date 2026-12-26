//! The user's calendar through its private iCal address (Google Calendar's "secret address
//! in iCal format", Outlook's published ICS link, iCloud's public calendar link): no
//! sign-in, read-only. "What's on my calendar today?" (Gladiator07/JARVIS's Google
//! Calendar, EricTechPro/jarvis's day briefing). Set with `CALENDAR_ICS_URLS`, one or more
//! addresses separated by spaces or commas; they are treated like keys and never shown.
//!
//! Times: UTC times are converted to local time; times with a TZID or none are taken as
//! local (right whenever the calendar's zone is the computer's). Recurring events expand
//! DAILY, WEEKLY (BYDAY), MONTHLY (BYMONTHDAY, or BYDAY like 2MO / -1FR) and YEARLY rules
//! with INTERVAL, COUNT, UNTIL and EXDATE; moved occurrences (RECURRENCE-ID) replace theirs.

use chrono::{
    DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc,
    Weekday,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration as StdDuration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub location: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    rrule: Option<String>,
    exdates: Vec<NaiveDateTime>,
    recurrence_id: Option<NaiveDateTime>,
    cancelled: bool,
}

/// Joins folded lines (a line starting with a space or tab continues the previous one).
fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in ics.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else {
            out.push(line.to_string());
        }
    }
    out
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A DATE or DATE-TIME value as local time; the flag is true for a whole-day DATE.
pub fn parse_time(params: &str, value: &str) -> Option<(NaiveDateTime, bool)> {
    let v = value.trim();
    if params.contains("VALUE=DATE") && !params.contains("VALUE=DATE-TIME") || v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((d.and_time(NaiveTime::MIN), true));
    }
    if let Some(utc) = v.strip_suffix('Z') {
        let t = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").ok()?;
        return Some((
            Utc.from_utc_datetime(&t)
                .with_timezone(&Local)
                .naive_local(),
            false,
        ));
    }
    NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")
        .ok()
        .map(|t| (t, false))
}

/// ISO 8601 durations as iCal uses them: P1D, PT1H30M, P1W, -PT15M.
fn parse_duration(v: &str) -> Option<Duration> {
    let (neg, v) = v.strip_prefix('-').map_or((false, v), |r| (true, r));
    let v = v.strip_prefix('+').unwrap_or(v).strip_prefix('P')?;
    let mut total = Duration::zero();
    let mut num = String::new();
    let mut in_time = false;
    for c in v.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            unit => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += match (unit, in_time) {
                    ('W', _) => Duration::weeks(n),
                    ('D', _) => Duration::days(n),
                    ('H', true) => Duration::hours(n),
                    ('M', true) => Duration::minutes(n),
                    ('S', true) => Duration::seconds(n),
                    _ => return None,
                };
            }
        }
    }
    Some(if neg { -total } else { total })
}

/// Every VEVENT in an iCalendar file.
pub fn parse(ics: &str) -> Vec<Event> {
    let mut out = vec![];
    let mut cur: Option<HashMap<String, Vec<(String, String)>>> = None;
    for line in unfold(ics) {
        match line.as_str() {
            "BEGIN:VEVENT" => cur = Some(HashMap::new()),
            "END:VEVENT" => {
                if let Some(p) = cur.take()
                    && let Some(e) = event_from(&p)
                {
                    out.push(e);
                }
            }
            _ => {
                if let Some(p) = cur.as_mut()
                    && let Some((head, value)) = line.split_once(':')
                {
                    let (name, params) = head.split_once(';').unwrap_or((head, ""));
                    p.entry(name.to_ascii_uppercase())
                        .or_default()
                        .push((params.to_ascii_uppercase(), value.to_string()));
                }
            }
        }
    }
    out
}

fn event_from(p: &HashMap<String, Vec<(String, String)>>) -> Option<Event> {
    let first = |k: &str| p.get(k).and_then(|v| v.first());
    let (sp, sv) = first("DTSTART")?;
    let (start, all_day) = parse_time(sp, sv)?;
    let end = match (first("DTEND"), first("DURATION")) {
        (Some((ep, ev)), _) => parse_time(ep, ev).map(|(t, _)| t),
        (None, Some((_, d))) => parse_duration(d).map(|d| start + d),
        _ => None,
    }
    .unwrap_or(if all_day {
        start + Duration::days(1)
    } else {
        start
    });
    let exdates = p
        .get("EXDATE")
        .into_iter()
        .flatten()
        .flat_map(|(params, v)| {
            v.split(',')
                .filter_map(|x| parse_time(params, x).map(|(t, _)| t))
                .collect::<Vec<_>>()
        })
        .collect();
    Some(Event {
        uid: first("UID").map(|(_, v)| v.clone()).unwrap_or_default(),
        title: first("SUMMARY")
            .map(|(_, v)| unescape(v))
            .unwrap_or_else(|| "(no title)".into()),
        location: first("LOCATION")
            .map(|(_, v)| unescape(v))
            .unwrap_or_default(),
        start,
        end,
        all_day,
        rrule: first("RRULE").map(|(_, v)| v.to_ascii_uppercase()),
        exdates,
        recurrence_id: first("RECURRENCE-ID")
            .and_then(|(rp, rv)| parse_time(rp, rv).map(|(t, _)| t)),
        cancelled: first("STATUS").is_some_and(|(_, v)| v.eq_ignore_ascii_case("CANCELLED")),
    })
}

fn weekday(code: &str) -> Option<Weekday> {
    Some(match code {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

fn add_months(d: NaiveDate, months: i64, day: u32) -> Option<NaiveDate> {
    let total = d.year() as i64 * 12 + d.month0() as i64 + months;
    NaiveDate::from_ymd_opt((total / 12) as i32, (total % 12) as u32 + 1, day)
}

/// The `n`th (or `-n`th from the end) `wd` of a month.
fn nth_weekday(year: i32, month: u32, wd: Weekday, n: i64) -> Option<NaiveDate> {
    if n > 0 {
        let first = NaiveDate::from_ymd_opt(year, month, 1)?;
        let offset = (7 + wd.num_days_from_monday() as i64
            - first.weekday().num_days_from_monday() as i64)
            % 7;
        let d = first + Duration::days(offset + 7 * (n - 1));
        (d.month() == month).then_some(d)
    } else {
        let next = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)?
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)?
        };
        let last = next - Duration::days(1);
        let offset = (7 + last.weekday().num_days_from_monday() as i64
            - wd.num_days_from_monday() as i64)
            % 7;
        let d = last - Duration::days(offset + 7 * (-n - 1));
        (d.month() == month).then_some(d)
    }
}

/// Start times of an event's occurrences that begin before `to` (and, for the caller to
/// filter, may end after `from`). One entry for a non-recurring event.
pub fn occurrences(e: &Event, to: NaiveDateTime) -> Vec<NaiveDateTime> {
    let Some(rule) = e.rrule.as_deref() else {
        return vec![e.start];
    };
    let parts: HashMap<&str, &str> = rule
        .split(';')
        .filter_map(|kv| kv.split_once('='))
        .collect();
    let interval: i64 = parts
        .get("INTERVAL")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let count: Option<usize> = parts.get("COUNT").and_then(|v| v.parse().ok());
    let until = parts
        .get("UNTIL")
        .and_then(|v| parse_time("", v))
        .map(|(t, all)| {
            if all {
                t + Duration::days(1) - Duration::seconds(1)
            } else {
                t
            }
        });
    let time = e.start.time();
    let mut out = vec![];
    let mut emitted = 0usize;
    let mut push = |t: NaiveDateTime, out: &mut Vec<NaiveDateTime>| -> bool {
        if t < e.start {
            return true;
        }
        if until.is_some_and(|u| t > u) || t >= to {
            return false;
        }
        emitted += 1;
        if count.is_some_and(|c| emitted > c) {
            return false;
        }
        if !e.exdates.contains(&t) {
            out.push(t);
        }
        true
    };
    let byday: Vec<(i64, Weekday)> = parts
        .get("BYDAY")
        .map(|v| {
            v.split(',')
                .filter_map(|d| {
                    let (n, code) = d.split_at(d.len().saturating_sub(2));
                    Some((n.parse().unwrap_or(0), weekday(code)?))
                })
                .collect()
        })
        .unwrap_or_default();
    // Loops stop at `to`; the cap only guards against a malformed rule.
    const MAX_STEPS: i64 = 50_000;
    match parts.get("FREQ").copied().unwrap_or("") {
        "DAILY" => {
            for i in 0..MAX_STEPS {
                if !push(e.start + Duration::days(i * interval), &mut out) {
                    break;
                }
            }
        }
        "WEEKLY" => {
            let days: Vec<Weekday> = if byday.is_empty() {
                vec![e.start.weekday()]
            } else {
                byday.iter().map(|(_, d)| *d).collect()
            };
            let week0 =
                e.start.date() - Duration::days(e.start.weekday().num_days_from_monday() as i64);
            'weeks: for w in 0..MAX_STEPS {
                let monday = week0 + Duration::weeks(w * interval);
                let mut week: Vec<NaiveDate> = days
                    .iter()
                    .map(|d| monday + Duration::days(d.num_days_from_monday() as i64))
                    .collect();
                week.sort();
                for d in week {
                    if !push(d.and_time(time), &mut out) {
                        break 'weeks;
                    }
                }
            }
        }
        "MONTHLY" => {
            let monthday: Option<i64> = parts.get("BYMONTHDAY").and_then(|v| v.parse().ok());
            'months: for m in 0..MAX_STEPS {
                let Some(base) = add_months(e.start.date(), m * interval, 1) else {
                    break;
                };
                let mut dates: Vec<NaiveDate> = if !byday.is_empty() {
                    byday
                        .iter()
                        .filter_map(|(n, wd)| {
                            nth_weekday(
                                base.year(),
                                base.month(),
                                *wd,
                                if *n == 0 { 1 } else { *n },
                            )
                        })
                        .collect()
                } else {
                    let day = monthday.unwrap_or(e.start.day() as i64);
                    // A negative day counts from the month's end (-1 = the last day).
                    let d = if day > 0 {
                        add_months(e.start.date(), m * interval, day as u32)
                    } else {
                        add_months(base, 1, 1).map(|next| next + Duration::days(day))
                    };
                    d.into_iter().collect()
                };
                dates.sort();
                for d in dates {
                    if !push(d.and_time(time), &mut out) {
                        break 'months;
                    }
                }
            }
        }
        "YEARLY" => {
            for y in 0..MAX_STEPS {
                let Some(d) = add_months(e.start.date(), 12 * y * interval, e.start.day()) else {
                    continue; // 29 February in a non-leap year
                };
                if !push(d.and_time(time), &mut out) {
                    break;
                }
            }
        }
        _ => out.push(e.start),
    }
    out
}

/// Occurrences overlapping [from, to), moved instances applied, cancelled ones dropped,
/// sorted by start.
pub fn between(events: &[Event], from: NaiveDateTime, to: NaiveDateTime) -> Vec<Event> {
    let moved: Vec<(&str, NaiveDateTime)> = events
        .iter()
        .filter_map(|e| e.recurrence_id.map(|r| (e.uid.as_str(), r)))
        .collect();
    let mut out = vec![];
    for e in events {
        if e.cancelled && e.recurrence_id.is_none() {
            continue;
        }
        let length = e.end - e.start;
        let starts = if e.recurrence_id.is_some() {
            vec![e.start]
        } else {
            occurrences(e, to)
        };
        for s in starts {
            if e.recurrence_id.is_none() && moved.iter().any(|(u, r)| *u == e.uid && *r == s) {
                continue;
            }
            let end = s + length.max(Duration::zero());
            let ends_after = if end == s { s >= from } else { end > from };
            if s < to && ends_after && !e.cancelled {
                out.push(Event {
                    start: s,
                    end,
                    ..e.clone()
                });
            }
        }
    }
    out.sort_by_key(|e| (e.start, e.title.clone()));
    out
}

/// The user's calendar addresses. They are secrets (anyone with one can read the
/// calendar), so Debug output never shows them.
#[derive(Clone, Default)]
pub struct Calendars(pub Vec<String>);

impl std::fmt::Debug for Calendars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Calendars({} connected)", self.0.len())
    }
}

/// Fetched calendars, kept five minutes.
static CACHE: Mutex<Option<(Instant, Vec<Event>)>> = Mutex::new(None);

/// `CALENDAR_ICS_URLS`: addresses separated by spaces, commas or semicolons. Google's
/// `webcal://` links work too.
pub fn urls(get: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    get("CALENDAR_ICS_URLS")
        .or_else(|| get("CALENDAR_ICS_URL"))
        .unwrap_or_default()
        .split([' ', ',', ';', '\n'])
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(|u| u.replacen("webcal://", "https://", 1))
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .collect()
}

async fn load(http: &reqwest::Client, urls: &[String]) -> Result<Vec<Event>, String> {
    if let Some((at, ev)) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).clone()
        && at.elapsed() < StdDuration::from_secs(300)
    {
        return Ok(ev);
    }
    let mut all = vec![];
    let mut failures = 0;
    for (i, url) in urls.iter().enumerate() {
        let body = async {
            let r = http
                .get(url)
                .timeout(StdDuration::from_secs(20))
                .send()
                .await
                .ok()?;
            if !r.status().is_success() {
                return None;
            }
            r.text().await.ok()
        }
        .await;
        match body {
            Some(text) if text.contains("BEGIN:VCALENDAR") => all.extend(parse(&text)),
            // The address is a secret: say which one failed by number only.
            _ => {
                tracing::warn!("calendar {} could not be read", i + 1);
                failures += 1;
            }
        }
    }
    if failures == urls.len() {
        return Err(
            "I couldn't read your calendar. Check the iCal address in CALENDAR_ICS_URLS.".into(),
        );
    }
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), all.clone()));
    Ok(all)
}

/// Events from the start of `day` for `days` days, ready for the model.
pub async fn agenda(
    http: &reqwest::Client,
    urls: &[String],
    day: NaiveDate,
    days: i64,
) -> Result<Value, String> {
    if urls.is_empty() {
        return Err("No calendar is connected. Add your calendar's private iCal address to ~/.config/darling/.env as CALENDAR_ICS_URLS (Google Calendar: Settings › your calendar › Integrate calendar › Secret address in iCal format), then restart Darling.".into());
    }
    let events = load(http, urls).await?;
    let from = day.and_time(NaiveTime::MIN);
    let to = from + Duration::days(days.clamp(1, 31));
    let list: Vec<Value> = between(&events, from, to)
        .iter()
        .map(|e| {
            json!({
                "title": e.title,
                "day": e.start.format("%a %-d %b").to_string(),
                "start": if e.all_day { "all day".to_string() } else { e.start.format("%H:%M").to_string() },
                "end": if e.all_day { None } else { Some(e.end.format("%H:%M").to_string()) },
                "location": (!e.location.is_empty()).then(|| e.location.clone()),
            })
        })
        .collect();
    Ok(
        json!({ "ok": true, "from": day.to_string(), "days": days, "count": list.len(), "events": list }),
    )
}

/// Today's calendar events (uses the cached iCal loader; empty on error or unset).
pub async fn today_events(
    http: &reqwest::Client,
    urls: &[String],
    now: DateTime<Local>,
) -> Vec<Event> {
    if urls.is_empty() {
        return vec![];
    }
    let Ok(events) = load(http, urls).await else {
        return vec![];
    };
    let day = now.date_naive();
    let from = day.and_time(NaiveTime::MIN);
    let to = from + Duration::days(1);
    between(&events, from, to)
}

/// "today", "tomorrow", a weekday name or YYYY-MM-DD → a date (default today).
pub fn day_from(text: Option<&str>, now: DateTime<Local>) -> NaiveDate {
    let today = now.date_naive();
    let Some(t) = text.map(|t| t.trim().to_lowercase()) else {
        return today;
    };
    match t.as_str() {
        "" | "today" => today,
        "tomorrow" => today + Duration::days(1),
        "yesterday" => today - Duration::days(1),
        _ => {
            if let Ok(d) = NaiveDate::parse_from_str(&t, "%Y-%m-%d") {
                return d;
            }
            let code = t.get(..2).map(str::to_uppercase).unwrap_or_default();
            match weekday(&code) {
                Some(wd) => {
                    let ahead = (7 + wd.num_days_from_monday() as i64
                        - today.weekday().num_days_from_monday() as i64)
                        % 7;
                    today + Duration::days(ahead)
                }
                None => today,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    const ICS: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Dentist\\, Dr Okafor\r\nLOCATION:12 Marina Rd\r\nDTSTART:20261216T150000\r\nDTEND:20261216T153000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Stand-up\r\nDTSTART;TZID=Africa/Lagos:20261201T093000\r\nDURATION:PT15M\r\n\
RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\r\nEXDATE;TZID=Africa/Lagos:20261218T093000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nRECURRENCE-ID;TZID=Africa/Lagos:20261216T093000\r\nSUMMARY:Stand-up (moved)\r\nDTSTART:20261216T110000\r\nDTEND:20261216T111500\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Mum's birthday\r\nDTSTART;VALUE=DATE:20101216\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:d\r\nSUMMARY:Rent\r\nDTSTART;VALUE=DATE:20260101\r\nRRULE:FREQ=MONTHLY;BYMONTHDAY=16;COUNT=24\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:e\r\nSUMMARY:Book club\r\nDTSTART:20260105T190000\r\nDTEND:20260105T200000\r\nRRULE:FREQ=MONTHLY;BYDAY=-1WE\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:f\r\nSUMMARY:Cancelled thing\r\nSTATUS:CANCELLED\r\nDTSTART:20261216T080000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:g\r\nSUMMARY:A very long title that\r\n  folds onto two lines\r\nDTSTART:20261216T200000\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn a_day_with_recurring_moved_cancelled_and_folded_events() {
        let ev = parse(ICS);
        let day = between(&ev, dt("2026-12-16 00:00"), dt("2026-12-17 00:00"));
        let titles: Vec<&str> = day.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Mum's birthday",
                "Rent",
                "Stand-up (moved)",
                "Dentist, Dr Okafor",
                "A very long title that folds onto two lines"
            ]
        );
        assert!(day[0].all_day);
        assert_eq!(day[3].location, "12 Marina Rd");
        assert_eq!(day[3].end, dt("2026-12-16 15:30"));
    }

    #[test]
    fn weekly_rules_skip_exdates_and_counts_end() {
        let ev = parse(ICS);
        let week = between(&ev, dt("2026-12-14 00:00"), dt("2026-12-21 00:00"));
        let standups: Vec<String> = week
            .iter()
            .filter(|e| e.title.starts_with("Stand-up"))
            .map(|e| e.start.format("%a %H:%M").to_string())
            .collect();
        // Monday, Wednesday moved to 11:00, Friday excluded.
        assert_eq!(standups, ["Mon 09:30", "Wed 11:00"]);
        // Rent: 24 monthly occurrences from January 2026, so none in 2028.
        let later = between(&ev, dt("2028-01-01 00:00"), dt("2028-12-31 00:00"));
        assert!(later.iter().all(|e| e.title != "Rent"));
        assert_eq!(
            nth_weekday(2026, 12, Weekday::Wed, -1),
            NaiveDate::from_ymd_opt(2026, 12, 30)
        );
        let club: Vec<String> = between(&ev, dt("2026-12-01 00:00"), dt("2027-01-01 00:00"))
            .iter()
            .filter(|e| e.title == "Book club")
            .map(|e| e.start.format("%Y-%m-%d %H:%M").to_string())
            .collect();
        assert_eq!(club, ["2026-12-30 19:00"]);
        assert_eq!(
            nth_weekday(2026, 12, Weekday::Mon, 2),
            NaiveDate::from_ymd_opt(2026, 12, 14)
        );
    }

    #[test]
    fn times_durations_days_and_urls() {
        assert_eq!(parse_duration("PT1H30M"), Some(Duration::minutes(90)));
        assert_eq!(parse_duration("P1W"), Some(Duration::weeks(1)));
        assert_eq!(parse_duration("-PT15M"), Some(Duration::minutes(-15)));
        assert!(parse_time("", "20261216").unwrap().1);
        let now = Local.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap(); // a Wednesday
        assert_eq!(
            day_from(Some("Tomorrow"), now),
            NaiveDate::from_ymd_opt(2026, 12, 17).unwrap()
        );
        assert_eq!(
            day_from(Some("friday"), now),
            NaiveDate::from_ymd_opt(2026, 12, 18).unwrap()
        );
        assert_eq!(
            day_from(Some("2027-01-02"), now),
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );
        assert_eq!(day_from(None, now), now.date_naive());
        let get = |k: &str| {
            (k == "CALENDAR_ICS_URLS")
                .then(|| "webcal://p.example/a.ics, https://x.example/b.ics ftp://no".to_string())
        };
        assert_eq!(
            urls(&get),
            ["https://p.example/a.ics", "https://x.example/b.ics"]
        );
    }
}
