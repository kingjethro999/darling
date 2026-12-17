//! Hides model reasoning from streamed replies. Reasoning models (DeepSeek R1, Qwen 3,
//! many local models) write their thinking inline as `<think>…</think>`; without this the
//! HUD would show it and Darling would read it aloud.
//!
//! Ported from Hermes' `StreamingThinkScrubber`: a tag split across two deltas is held back
//! until it resolves; an opening tag only starts a block at a line boundary, so a sentence
//! that mentions `<think>` stays visible; a complete pair is always removed; a closing tag
//! with no opening is dropped; an unfinished block at the end of the stream is discarded,
//! because leaking half the reasoning is worse than a short answer.

const NAMES: &[&str] = &[
    "think",
    "thinking",
    "reasoning",
    "thought",
    "reasoning_scratchpad",
];

fn open_tags() -> impl Iterator<Item = String> {
    NAMES.iter().map(|n| format!("<{n}>"))
}

fn close_tags() -> impl Iterator<Item = String> {
    NAMES.iter().map(|n| format!("</{n}>"))
}

fn max_tag_len() -> usize {
    NAMES.iter().map(|n| n.len() + 3).max().unwrap_or(0)
}

/// Earliest occurrence of any tag in an ASCII-lowercased text: (index, tag length).
fn find_first(lower: &str, tags: &[String]) -> Option<(usize, usize)> {
    tags.iter()
        .filter_map(|t| lower.find(t.as_str()).map(|i| (i, t.len())))
        .min()
}

#[derive(Debug)]
pub struct ThinkScrubber {
    in_block: bool,
    /// A held-back tail that may be the start of a tag.
    held: String,
    /// The last visible text ended a line (or nothing was shown yet).
    at_line_start: bool,
    /// Something visible has been shown; until then leading whitespace (the blank lines a
    /// model leaves after its reasoning) is dropped.
    shown_any: bool,
    opens: Vec<String>,
    closes: Vec<String>,
}

impl Default for ThinkScrubber {
    fn default() -> Self {
        ThinkScrubber {
            in_block: false,
            held: String::new(),
            at_line_start: true,
            shown_any: false,
            opens: open_tags().collect(),
            closes: close_tags().collect(),
        }
    }
}

impl ThinkScrubber {
    /// Feeds one streamed delta; returns the part that is safe to show (may be empty).
    pub fn feed(&mut self, text: &str) -> String {
        let mut buf = std::mem::take(&mut self.held);
        buf.push_str(text);
        let mut out = String::new();
        while !buf.is_empty() {
            // ASCII lowering keeps byte offsets identical to `buf`.
            let lower = buf.to_ascii_lowercase();
            if self.in_block {
                match find_first(&lower, &self.closes) {
                    Some((i, len)) => {
                        buf.drain(..i + len);
                        self.in_block = false;
                    }
                    None => {
                        // Still thinking: keep only a possible partial closing tag.
                        let keep = partial_suffix(&lower, &self.closes);
                        self.held = buf[buf.len() - keep..].to_string();
                        return self.visible(out);
                    }
                }
                continue;
            }
            let pair = self.closed_pair(&lower);
            let open = self.open_at_boundary(&buf, &lower, &out);
            match (pair, open) {
                (Some((start, end)), o) if o.is_none_or(|(oi, _)| start <= oi) => {
                    self.push(&mut out, &buf[..start]);
                    buf.drain(..end);
                }
                (_, Some((i, len))) => {
                    self.push(&mut out, &buf[..i]);
                    buf.drain(..i + len);
                    self.in_block = true;
                }
                _ => {
                    let all: Vec<String> = self.opens.iter().chain(&self.closes).cloned().collect();
                    let keep = partial_suffix(&lower, &all);
                    let cut = buf.len() - keep;
                    self.held = buf[cut..].to_string();
                    let shown = buf[..cut].to_string();
                    self.push(&mut out, &shown);
                    break;
                }
            }
        }
        self.visible(out)
    }

    /// End of stream: an unfinished reasoning block is dropped; held prose is released.
    pub fn flush(&mut self) -> String {
        let tail = if self.in_block {
            String::new()
        } else {
            std::mem::take(&mut self.held)
        };
        self.held.clear();
        self.in_block = false;
        self.at_line_start = true;
        let tail = if self.shown_any {
            tail
        } else {
            tail.trim_start().to_string()
        };
        self.visible(tail)
    }

    fn push(&mut self, out: &mut String, text: &str) {
        let text = if self.shown_any {
            text
        } else {
            text.trim_start()
        };
        if text.is_empty() {
            return;
        }
        out.push_str(text);
        self.shown_any = true;
        self.at_line_start = text.ends_with('\n');
    }

    /// Drops closing tags that never had an opening one, with the spaces after them.
    fn visible(&self, text: String) -> String {
        if !text.contains("</") {
            return text;
        }
        let mut s = text;
        loop {
            let lower = s.to_ascii_lowercase();
            let Some((i, len)) = find_first(&lower, &self.closes) else {
                return s;
            };
            let rest = s[i + len..].trim_start().to_string();
            s = format!("{}{rest}", &s[..i]);
        }
    }

    /// The earliest complete `<tag>…</tag>` pair: (start, end past the closing tag).
    fn closed_pair(&self, lower: &str) -> Option<(usize, usize)> {
        self.opens
            .iter()
            .zip(&self.closes)
            .filter_map(|(o, c)| {
                let i = lower.find(o.as_str())?;
                let j = lower[i + o.len()..].find(c.as_str())? + i + o.len();
                Some((i, j + c.len()))
            })
            .min()
    }

    /// The earliest opening tag that sits at the start of a line.
    fn open_at_boundary(&self, buf: &str, lower: &str, out: &str) -> Option<(usize, usize)> {
        let line_start = if out.is_empty() {
            self.at_line_start
        } else {
            out.ends_with('\n')
        };
        self.opens
            .iter()
            .filter_map(|tag| {
                let mut from = 0;
                while let Some(i) = lower[from..].find(tag.as_str()).map(|i| i + from) {
                    let before = &buf[..i];
                    let boundary = match before.rfind('\n') {
                        Some(nl) => before[nl + 1..].trim().is_empty(),
                        None => line_start && before.trim().is_empty(),
                    };
                    if boundary {
                        return Some((i, tag.len()));
                    }
                    from = i + 1;
                }
                None
            })
            .min()
    }
}

/// Length of the longest suffix of `lower` that is a strict prefix of one of `tags`.
fn partial_suffix(lower: &str, tags: &[String]) -> usize {
    let max = max_tag_len().saturating_sub(1).min(lower.len());
    (1..=max)
        .rev()
        .find(|&n| {
            lower.is_char_boundary(lower.len() - n) && {
                let suffix = &lower[lower.len() - n..];
                tags.iter().any(|t| t.len() > n && t.starts_with(suffix))
            }
        })
        .unwrap_or(0)
}

/// Removes reasoning from a finished text (for replies that were not streamed).
pub fn strip(text: &str) -> String {
    let mut s = ThinkScrubber::default();
    let mut out = s.feed(text);
    out.push_str(&s.flush());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&str]) -> String {
        let mut s = ThinkScrubber::default();
        let mut out: String = chunks.iter().map(|c| s.feed(c)).collect();
        out.push_str(&s.flush());
        out
    }

    #[test]
    fn hides_a_leading_block() {
        assert_eq!(
            run(&["<think>The user wants the time.</think>\n\nIt's ten past three."]),
            "It's ten past three."
        );
    }

    #[test]
    fn tags_split_across_deltas_are_caught() {
        assert_eq!(
            run(&[
                "<thi",
                "nk>plan the reply",
                " carefully</th",
                "ink>Done",
                "."
            ]),
            "Done."
        );
        assert_eq!(run(&["Hello <", "b>world"]), "Hello <b>world");
    }

    #[test]
    fn prose_that_mentions_the_tag_stays() {
        let s = "Models write <think> before reasoning.";
        assert_eq!(run(&[s]), s);
    }

    #[test]
    fn complete_pairs_are_removed_anywhere_and_case_does_not_matter() {
        assert_eq!(
            run(&["Sure. <THINKING>hmm</THINKING>Opening it."]),
            "Sure. Opening it."
        );
    }

    #[test]
    fn an_unfinished_block_is_dropped_at_the_end() {
        assert_eq!(run(&["Okay.\n<reasoning>step one, step two"]), "Okay.\n");
    }

    #[test]
    fn a_lone_closing_tag_is_dropped() {
        assert_eq!(run(&["</think>\n\nVolume is at 40%."]), "Volume is at 40%.");
    }

    #[test]
    fn non_ascii_text_streams_safely() {
        assert_eq!(
            run(&["<think>¿qué?</think>", "Está lloviendo en Lagos ☔"]),
            "Está lloviendo en Lagos ☔"
        );
        assert_eq!(strip("é<"), "é<");
    }
}
