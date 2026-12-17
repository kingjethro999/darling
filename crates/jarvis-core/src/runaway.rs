//! Stops a reply that has fallen into a repetition loop. A degenerate model can echo one
//! fragment for its whole output budget; Darling would stream it for two minutes and then
//! read every word aloud. Ported from Hermes' `repetition_guard`: only long verbatim
//! repeats covering most of the text count, so a list of similar lines or an asked-for
//! repeat ("say it five times") stays well below the line.

/// First check at this many bytes; real loops run to tens of thousands, asked-for repeats
/// stay in the low thousands.
const FIRST_CHECK: usize = 16_000;
/// Each check reads only this much of the newest text, so work stays linear.
const TAIL: usize = 64_000;
/// Below this the text is too short to judge.
const MIN_LEN: usize = 400;
/// A repeat must be at least this long to count (ordinary phrasing reuse is shorter).
const WINDOW: usize = 60;
const MIN_REPEATS: usize = 5;
/// Repeats must cover at least half the text.
const DOMINANCE: f64 = 0.5;
const ANCHORS: usize = 32;
const MATCHES_PER_ANCHOR: usize = 8;

/// Watches one streamed channel and reports when it has become a runaway loop.
#[derive(Debug)]
pub struct RunawayWatch {
    tail: String,
    seen: usize,
    next_check: usize,
}

impl Default for RunawayWatch {
    fn default() -> Self {
        RunawayWatch {
            tail: String::new(),
            seen: 0,
            next_check: FIRST_CHECK,
        }
    }
}

impl RunawayWatch {
    /// Adds one delta; true once the stream is a runaway loop.
    pub fn feed(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        self.tail.push_str(text);
        self.seen += text.len();
        if self.seen < self.next_check {
            return false;
        }
        // The gap doubles until it reaches one tail window, then stays there.
        self.next_check = self.seen + self.seen.min(TAIL);
        if self.tail.len() > TAIL {
            let cut = self.tail.ceil_char_boundary(self.tail.len() - TAIL);
            self.tail.drain(..cut);
        }
        is_runaway(&self.tail)
    }
}

/// Repetition-dominated, and (when the text has lines) mostly copies of a few lines, so
/// distinct rows that merely look alike never qualify.
pub fn is_runaway(text: &str) -> bool {
    if !is_repetition_dominated(text) {
        return false;
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() < MIN_REPEATS {
        return true;
    }
    let distinct: std::collections::HashSet<&str> = lines.iter().copied().collect();
    distinct.len() as f64 <= lines.len() as f64 * 0.5
}

/// A run of at least five exact repeats covering at least half of `text`.
pub fn is_repetition_dominated(text: &str) -> bool {
    let n = text.len();
    if n < MIN_LEN {
        return false;
    }
    line_dominated(text, n) || window_dominated(text, n) || periodic_dominated(text, n)
}

/// One line repeated enough to cover half the text (the common echo).
fn line_dominated(text: &str, n: usize) -> bool {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        *counts.entry(l).or_default() += 1;
    }
    counts
        .iter()
        .any(|(l, &c)| c >= MIN_REPEATS && (c * l.len()) as f64 >= n as f64 * DOMINANCE)
}

/// One 60-byte window recurring often enough to cover half the text (loops whose copies
/// differ by a counter still share most windows).
fn window_dominated(text: &str, n: usize) -> bool {
    let bytes = text.as_bytes();
    if n < WINDOW {
        return false;
    }
    let needed = MIN_REPEATS.max((n as f64 * DOMINANCE / WINDOW as f64).ceil() as usize);
    let mut counts: std::collections::HashMap<&[u8], usize> = std::collections::HashMap::new();
    for w in bytes.windows(WINDOW) {
        let c = counts.entry(w).or_default();
        *c += 1;
        if *c >= needed {
            return true;
        }
    }
    false
}

/// A long exact unit repeated end to end: found from evenly spaced anchors, then expanded
/// byte by byte to the full run, so a 500-character paragraph repeated forty times counts.
fn periodic_dominated(text: &str, n: usize) -> bool {
    let bytes = text.as_bytes();
    let Some(max_start) = n.checked_sub(WINDOW).filter(|m| *m >= 1) else {
        return false;
    };
    let step = (max_start + ANCHORS - 2) / (ANCHORS - 1);
    let mut starts: Vec<usize> = (0..=max_start).step_by(step.max(1)).collect();
    if starts.last() != Some(&max_start) {
        starts.push(max_start);
    }
    let mut rejected: Vec<(usize, usize, usize)> = vec![];
    for start in starts {
        let anchor = &bytes[start..start + WINDOW];
        let mut from = start + 1;
        for _ in 0..MATCHES_PER_ANCHOR {
            let Some(found) = find(&bytes[from..], anchor).map(|i| i + from) else {
                break;
            };
            let period = found - start;
            from = found + 1;
            if rejected
                .iter()
                .any(|&(lo, hi, p)| lo <= start && start < hi && period % p == 0)
            {
                continue;
            }
            let (left, right) = expand(bytes, start, period);
            let run = right - left;
            if run >= MIN_REPEATS * period && run as f64 >= n as f64 * DOMINANCE {
                return true;
            }
            rejected.push((left, right, period));
        }
    }
    false
}

/// The `[left, right)` bounds of the exact periodic run through `start`.
fn expand(b: &[u8], start: usize, period: usize) -> (usize, usize) {
    let mut left = start;
    while left > 0 && b[left - 1] == b[left - 1 + period] {
        left -= 1;
    }
    let mut right = start + WINDOW;
    while right + period < b.len() && b[right] == b[right + period] {
        right += 1;
    }
    (left, right + period)
}

/// First position of `needle` in `hay` (the needle is a fixed 60-byte anchor).
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        match hay[i..hay.len() - needle.len() + 1]
            .iter()
            .position(|&b| b == first)
        {
            None => return None,
            Some(p) => {
                let at = i + p;
                if &hay[at..at + needle.len()] == needle {
                    return Some(at);
                }
                i = at + 1;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_echo_loop_trips_the_watch() {
        let mut w = RunawayWatch::default();
        let line = "I will open Firefox for you now and check the page.\n";
        let tripped = (0..2_000).any(|_| w.feed(line));
        assert!(tripped);
    }

    #[test]
    fn a_long_repeated_paragraph_is_caught() {
        let para = "The quarterly report covers revenue, hiring and the new office. \
                    Each section ends with numbers the board asked for last time, \
                    and the appendix lists every open risk with its owner and date. ";
        assert!(is_runaway(&para.repeat(60)));
    }

    #[test]
    fn real_text_and_asked_for_repeats_are_left_alone() {
        let rows: String = (0..400)
            .map(|i| format!("INSERT INTO t VALUES ({i}, 'user-{i}', {});\n", i * 7))
            .collect();
        assert!(!is_runaway(&rows));
        assert!(!is_runaway(&"Hip hip hooray! ".repeat(5)));
        let prose = "Darling opened the report, read the summary, and wrote back. ".to_string()
            + "The weather in Lagos is warm, with rain expected after four. "
            + "Your next meeting is at three with the design team.";
        assert!(!is_runaway(&prose.repeat(2)));
        let mut w = RunawayWatch::default();
        assert!(!w.feed(&"short ".repeat(100)));
    }

    #[test]
    fn multibyte_text_does_not_panic() {
        let mut w = RunawayWatch::default();
        let s = "¿Qué hora es? Son las tres y cuarto en Lagos ☔.\n";
        assert!((0..3_000).any(|_| w.feed(s)));
    }
}
