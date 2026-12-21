//! Fuzzy single-file editing and atomic multi-file patching (ported from Codex's
//! `apply-patch` and OpenCode's `edit.ts` / `patch.ts`).
//!
//! `replace_with_indent` tries decreasingly strict passes (exact → trim trailing whitespace →
//! trim both sides → normalize Unicode punctuation) while preserving CRLF line endings and
//! adjusting indentation on fuzzy matches. On zero matches it returns an actionable miss
//! hint (already applied, or the closest numbered lines).
//!
//! `parse_patch` + `plan_patch` implement the `*** Begin Patch` multi-file format
//! (`Add File`, `Delete File`, `Update File`, optional `Move to`), validating every hunk
//! in memory before anything is written to disk.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchMode {
    Exact,
    TrimEnd,
    Trimmed,
    Normalized,
}

impl MatchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchMode::Exact => "exact",
            MatchMode::TrimEnd => "trim_end",
            MatchMode::Trimmed => "trimmed",
            MatchMode::Normalized => "normalized",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum MatchError {
    NotFound { hint: String },
    Ambiguous { count: usize, lines: Vec<usize> },
}

impl MatchError {
    pub fn message(&self) -> String {
        match self {
            MatchError::NotFound { hint } => format!("old text not found. {hint}"),
            MatchError::Ambiguous { count, lines } => {
                let list: Vec<String> = lines.iter().take(8).map(usize::to_string).collect();
                format!(
                    "old text matches {count} places (lines {}); add surrounding lines to make it unique, or set all=true.",
                    list.join(", ")
                )
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct EditOutcome {
    pub content: String,
    pub mode: MatchMode,
    pub replacements: usize,
    pub line: usize,
}

/// Normalizes typographic dashes, curly quotes, and unusual spaces to plain ASCII so diffs
/// authored with ASCII still locate lines containing typographic punctuation.
fn normalize_line(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2015}'
            | '\u{2212}' => '-',
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
            '\u{00A0}' | '\u{2002}' | '\u{2003}' | '\u{2004}' | '\u{2005}' | '\u{2006}'
            | '\u{2007}' | '\u{2008}' | '\u{2009}' | '\u{200A}' | '\u{202F}' | '\u{205F}'
            | '\u{3000}' => ' ',
            other => other,
        })
        .collect()
}

fn lines_match(file_line: &str, pat_line: &str, mode: MatchMode) -> bool {
    match mode {
        MatchMode::Exact => file_line == pat_line,
        MatchMode::TrimEnd => file_line.trim_end() == pat_line.trim_end(),
        MatchMode::Trimmed => file_line.trim() == pat_line.trim(),
        MatchMode::Normalized => normalize_line(file_line) == normalize_line(pat_line),
    }
}

/// Codex's 4-pass line-sequence matcher. When `eof` is true, tries matching at the end of
/// `lines` first, then falls back to scanning from `start`.
pub fn seek_sequence(
    lines: &[&str],
    pattern: &[&str],
    start: usize,
    eof: bool,
) -> Option<(usize, MatchMode)> {
    if pattern.is_empty() {
        return Some((start.min(lines.len()), MatchMode::Exact));
    }
    if pattern.len() > lines.len() {
        return None;
    }
    let last_start = lines.len() - pattern.len();
    if start > last_start {
        return None;
    }
    let search_start = if eof { last_start.max(start) } else { start };
    for mode in [
        MatchMode::Exact,
        MatchMode::TrimEnd,
        MatchMode::Trimmed,
        MatchMode::Normalized,
    ] {
        for i in search_start..=last_start {
            if pattern
                .iter()
                .enumerate()
                .all(|(k, pat)| lines_match(lines[i + k], pat, mode))
            {
                return Some((i, mode));
            }
        }
        if eof && search_start > start {
            for i in start..search_start {
                if pattern
                    .iter()
                    .enumerate()
                    .all(|(k, pat)| lines_match(lines[i + k], pat, mode))
                {
                    return Some((i, mode));
                }
            }
        }
    }
    None
}

fn split_lines_lf(s: &str) -> Vec<&str> {
    let stripped = s.strip_suffix('\n').unwrap_or(s);
    if stripped.is_empty() {
        vec![]
    } else {
        stripped.split('\n').collect()
    }
}

fn to_lf(s: &str) -> (String, bool) {
    if s.contains("\r\n") {
        (s.replace("\r\n", "\n"), true)
    } else {
        (s.to_string(), false)
    }
}

fn leading_ws(s: &str) -> &str {
    let end = s.find(|c: char| c != ' ' && c != '\t').unwrap_or(s.len());
    &s[..end]
}

fn common_indent(lines: &[&str]) -> String {
    let mut best: Option<&str> = None;
    for l in lines {
        if l.trim().is_empty() {
            continue;
        }
        let ws = leading_ws(l);
        best = Some(match best {
            None => ws,
            Some(prev) => {
                let len = prev
                    .bytes()
                    .zip(ws.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                &prev[..len]
            }
        });
    }
    best.unwrap_or("").to_string()
}

fn reindent(new_block: &str, old_lines: &[&str], file_lines: &[&str]) -> String {
    let old_ind = common_indent(old_lines);
    let file_ind = common_indent(file_lines);
    if old_ind == file_ind {
        return new_block.to_string();
    }
    let has_trailing_nl = new_block.ends_with('\n');
    let mut out: Vec<String> = Vec::new();
    for line in split_lines_lf(new_block) {
        if line.trim().is_empty() {
            out.push(String::new());
        } else if let Some(rest) = line.strip_prefix(&old_ind) {
            out.push(format!("{file_ind}{rest}"));
        } else {
            out.push(line.to_string());
        }
    }
    let mut joined = out.join("\n");
    if has_trailing_nl {
        joined.push('\n');
    }
    joined
}

/// Finds the closest lines in `content` to `old` so the model can fix a missed edit
/// without re-reading the entire file (OpenCode's `missHint`).
pub fn miss_hint(content: &str, old: &str, new: &str) -> String {
    if !new.is_empty() && content.contains(new) {
        return "Note: the new text is already present in the file — this edit may already be applied.".into();
    }
    let old_tokens: Vec<String> = old
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    if old_tokens.is_empty() {
        return "Check the exact lines with read_file and copy them carefully.".into();
    }
    let first = old_tokens[0].as_str();
    let mut scored: Vec<(usize, usize, &str)> = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let norm = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if norm.is_empty() {
            continue;
        }
        let mut score = 0usize;
        if norm == first {
            score += 100;
        } else if norm.contains(first) || first.contains(&norm) {
            score += 40;
        } else {
            let ws: std::collections::HashSet<&str> = norm
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|w| w.len() >= 3)
                .collect();
            let shared = first
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|w| w.len() >= 3 && ws.contains(w))
                .count();
            score += shared * 15;
        }
        if score >= 15 {
            scored.push((score, idx + 1, line));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.truncate(6);
    if scored.is_empty() {
        return "read_file the exact lines again and copy them character for character.".into();
    }
    let lines: Vec<String> = scored
        .into_iter()
        .map(|(_, ln, txt)| format!("  {ln}: {}", txt.trim_end()))
        .collect();
    format!("Closest lines:\n{}", lines.join("\n"))
}

/// Replaces `old` with `new` in `content`, preserving CRLF when the file uses it.
/// Exact match wins; otherwise falls back through `TrimEnd`, `Trimmed`, and `Normalized`
/// line-sequence matching (adjusting indentation when `Trimmed`/`Normalized` matches).
pub fn replace_with_indent(
    content: &str,
    old: &str,
    new: &str,
    all: bool,
) -> Result<EditOutcome, MatchError> {
    let (text, crlf) = to_lf(content);
    let (old_lf, _) = to_lf(old);
    let (new_lf, _) = to_lf(new);

    let finish = |updated: String, mode: MatchMode, replacements: usize, line: usize| {
        let content = if crlf {
            updated.replace('\n', "\r\n")
        } else {
            updated
        };
        EditOutcome {
            content,
            mode,
            replacements,
            line,
        }
    };

    // Pass 1: exact substring match (fast path, preserves inline replacements).
    let exact_positions: Vec<usize> = text.match_indices(&old_lf).map(|(i, _)| i).collect();
    if !exact_positions.is_empty() {
        let line_at = |i: usize| text[..i].bytes().filter(|&b| b == b'\n').count() + 1;
        if exact_positions.len() > 1 && !all {
            let lines = exact_positions.iter().map(|&i| line_at(i)).collect();
            return Err(MatchError::Ambiguous {
                count: exact_positions.len(),
                lines,
            });
        }
        let line = line_at(exact_positions[0]);
        let updated = if all {
            text.replace(&old_lf, &new_lf)
        } else {
            text.replacen(&old_lf, &new_lf, 1)
        };
        return Ok(finish(
            updated,
            MatchMode::Exact,
            if all { exact_positions.len() } else { 1 },
            line,
        ));
    }

    // Passes 2–4: line-sequence matching (trim_end, trimmed, normalized).
    let file_lines = split_lines_lf(&text);
    let pat_lines = split_lines_lf(&old_lf);
    let has_trailing_nl = text.ends_with('\n');
    if !pat_lines.is_empty() && pat_lines.len() <= file_lines.len() {
        let last_start = file_lines.len() - pat_lines.len();
        for mode in [
            MatchMode::TrimEnd,
            MatchMode::Trimmed,
            MatchMode::Normalized,
        ] {
            let mut hits: Vec<usize> = Vec::new();
            let mut i = 0;
            while i <= last_start {
                let ok = pat_lines
                    .iter()
                    .enumerate()
                    .all(|(k, pat)| lines_match(file_lines[i + k], pat, mode));
                if ok {
                    hits.push(i);
                    i += pat_lines.len();
                } else {
                    i += 1;
                }
            }
            if hits.is_empty() {
                continue;
            }
            if hits.len() > 1 && !all {
                return Err(MatchError::Ambiguous {
                    count: hits.len(),
                    lines: hits.iter().map(|&h| h + 1).collect(),
                });
            }
            let first_line = hits[0] + 1;
            let mut out_lines: Vec<String> = Vec::new();
            let mut cursor = 0;
            let new_base = if all { hits.as_slice() } else { &hits[..1] };
            for &hit in new_base {
                for l in &file_lines[cursor..hit] {
                    out_lines.push((*l).to_string());
                }
                let replacement = if matches!(mode, MatchMode::Trimmed | MatchMode::Normalized) {
                    reindent(&new_lf, &pat_lines, &file_lines[hit..hit + pat_lines.len()])
                } else {
                    new_lf.clone()
                };
                let rep_lines = split_lines_lf(&replacement);
                for l in rep_lines {
                    out_lines.push(l.to_string());
                }
                cursor = hit + pat_lines.len();
            }
            for l in &file_lines[cursor..] {
                out_lines.push((*l).to_string());
            }
            let mut updated = out_lines.join("\n");
            if has_trailing_nl && !updated.is_empty() {
                updated.push('\n');
            }
            return Ok(finish(updated, mode, new_base.len(), first_line));
        }
    }

    Err(MatchError::NotFound {
        hint: miss_hint(&text, &old_lf, &new_lf),
    })
}

// ---------------------------------------------------------------- multi-file apply_patch

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateChunk {
    pub change_context: Option<String>,
    pub old_lines: Vec<String>,
    pub new_lines: Vec<String>,
    pub is_eof: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hunk {
    Add {
        path: String,
        contents: String,
    },
    Delete {
        path: String,
    },
    Update {
        path: String,
        move_path: Option<String>,
        chunks: Vec<UpdateChunk>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOp {
    Write {
        path: PathBuf,
        content: String,
        /// When updating a file with `*** Move to:`, the old file to delete after writing.
        remove_after: Option<PathBuf>,
    },
    Delete {
        path: PathBuf,
    },
}

impl FileOp {
    pub fn primary_path(&self) -> &Path {
        match self {
            FileOp::Write { path, .. } | FileOp::Delete { path } => path,
        }
    }
}

/// Parses a Codex/OpenCode `*** Begin Patch` document.
pub fn parse_patch(patch: &str) -> Result<Vec<Hunk>, String> {
    let text = patch.trim().replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.first().map(|s| s.trim()) != Some("*** Begin Patch") {
        return Err("Patch must start with '*** Begin Patch'.".into());
    }
    if lines.last().map(|s| s.trim()) != Some("*** End Patch") {
        return Err("Patch must end with '*** End Patch'.".into());
    }
    let end = lines.len() - 1;
    let mut i = 1;
    let mut hunks = Vec::new();
    while i < end {
        let header = lines[i].trim();
        if header.is_empty() {
            i += 1;
            continue;
        }
        if let Some(p) = header.strip_prefix("*** Add File:") {
            let path = p.trim().to_string();
            if path.is_empty() {
                return Err(format!("Line {}: '*** Add File:' needs a path.", i + 1));
            }
            i += 1;
            let mut body = Vec::new();
            while i < end && !lines[i].starts_with("*** ") {
                let Some(added) = lines[i].strip_prefix('+') else {
                    return Err(format!(
                        "Line {}: Add File lines must start with '+'.",
                        i + 1
                    ));
                };
                body.push(added);
                i += 1;
            }
            let mut contents = body.join("\n");
            if !contents.is_empty() {
                contents.push('\n');
            }
            hunks.push(Hunk::Add { path, contents });
        } else if let Some(p) = header.strip_prefix("*** Delete File:") {
            let path = p.trim().to_string();
            if path.is_empty() {
                return Err(format!("Line {}: '*** Delete File:' needs a path.", i + 1));
            }
            hunks.push(Hunk::Delete { path });
            i += 1;
        } else if let Some(p) = header.strip_prefix("*** Update File:") {
            let path = p.trim().to_string();
            if path.is_empty() {
                return Err(format!("Line {}: '*** Update File:' needs a path.", i + 1));
            }
            i += 1;
            let mut move_path = None;
            if i < end
                && let Some(mp) = lines[i].trim().strip_prefix("*** Move to:")
            {
                let mp = mp.trim();
                if !mp.is_empty() {
                    move_path = Some(mp.to_string());
                }
                i += 1;
            }
            let mut chunks = Vec::new();
            let mut current: Option<UpdateChunk> = None;
            let flush = |cur: &mut Option<UpdateChunk>, out: &mut Vec<UpdateChunk>| {
                if let Some(c) = cur.take()
                    && (!c.old_lines.is_empty() || !c.new_lines.is_empty())
                {
                    out.push(c);
                }
            };
            while i < end && !lines[i].starts_with("*** ") {
                let line = lines[i];
                if line == "*** End of File" {
                    if let Some(c) = current.as_mut() {
                        c.is_eof = true;
                    }
                    flush(&mut current, &mut chunks);
                    i += 1;
                    continue;
                }
                if let Some(ctx) = line.strip_prefix("@@") {
                    flush(&mut current, &mut chunks);
                    let ctx = ctx.trim();
                    current = Some(UpdateChunk {
                        change_context: (!ctx.is_empty()).then(|| ctx.to_string()),
                        old_lines: Vec::new(),
                        new_lines: Vec::new(),
                        is_eof: false,
                    });
                    i += 1;
                    continue;
                }
                let c = current.get_or_insert_with(|| UpdateChunk {
                    change_context: None,
                    old_lines: Vec::new(),
                    new_lines: Vec::new(),
                    is_eof: false,
                });
                if let Some(rest) = line.strip_prefix(' ') {
                    c.old_lines.push(rest.to_string());
                    c.new_lines.push(rest.to_string());
                } else if let Some(rest) = line.strip_prefix('-') {
                    c.old_lines.push(rest.to_string());
                } else if let Some(rest) = line.strip_prefix('+') {
                    c.new_lines.push(rest.to_string());
                } else if line.is_empty() {
                    c.old_lines.push(String::new());
                    c.new_lines.push(String::new());
                } else {
                    return Err(format!(
                        "Line {}: unexpected update line '{line}'. Prefix lines with ' ', '-', or '+'.",
                        i + 1
                    ));
                }
                i += 1;
            }
            flush(&mut current, &mut chunks);
            if chunks.is_empty() && move_path.is_none() {
                return Err(format!("Update File '{path}' has no hunks."));
            }
            hunks.push(Hunk::Update {
                path,
                move_path,
                chunks,
            });
        } else {
            return Err(format!(
                "Line {}: '{header}' is not a valid hunk header ('*** Add File:', '*** Delete File:', or '*** Update File:').",
                i + 1
            ));
        }
    }
    if hunks.is_empty() {
        return Err("Patch has no file operations.".into());
    }
    Ok(hunks)
}

/// Applies update chunks to a single file's text in memory (preserves CRLF).
pub fn apply_chunks(original: &str, path: &str, chunks: &[UpdateChunk]) -> Result<String, String> {
    let (lf, crlf) = to_lf(original);
    let had_trailing_nl = lf.ends_with('\n');
    let mut lines: Vec<String> = split_lines_lf(&lf)
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut cursor = 0usize;
    for (idx, chunk) in chunks.iter().enumerate() {
        if let Some(ctx) = &chunk.change_context {
            let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
            let pat = [ctx.as_str()];
            if let Some((pos, _)) = seek_sequence(&borrowed, &pat, cursor, false) {
                cursor = pos + 1;
            } else {
                return Err(format!(
                    "{path}: hunk {} could not find context '@@ {ctx}'.",
                    idx + 1
                ));
            }
        }
        if chunk.old_lines.is_empty() {
            let insert_at = if chunk.is_eof { lines.len() } else { cursor };
            lines.splice(insert_at..insert_at, chunk.new_lines.iter().cloned());
            cursor = insert_at + chunk.new_lines.len();
            continue;
        }
        let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
        let pat: Vec<&str> = chunk.old_lines.iter().map(String::as_str).collect();
        let Some((pos, _)) = seek_sequence(&borrowed, &pat, cursor, chunk.is_eof) else {
            return Err(format!(
                "{path}: hunk {} could not match old lines. {}",
                idx + 1,
                miss_hint(
                    &lf,
                    &chunk.old_lines.join("\n"),
                    &chunk.new_lines.join("\n")
                )
            ));
        };
        lines.splice(
            pos..pos + chunk.old_lines.len(),
            chunk.new_lines.iter().cloned(),
        );
        cursor = pos + chunk.new_lines.len();
    }
    let mut out = lines.join("\n");
    if had_trailing_nl && !out.is_empty() {
        out.push('\n');
    }
    if crlf {
        out = out.replace('\n', "\r\n");
    }
    Ok(out)
}

/// Dry-runs every hunk against disk in memory so a bad hunk aborts cleanly with zero writes.
pub fn plan_patch(
    hunks: &[Hunk],
    resolve: impl Fn(&str) -> PathBuf,
) -> Result<Vec<FileOp>, String> {
    let mut ops = Vec::with_capacity(hunks.len());
    for hunk in hunks {
        match hunk {
            Hunk::Add { path, contents } => {
                ops.push(FileOp::Write {
                    path: resolve(path),
                    content: contents.clone(),
                    remove_after: None,
                });
            }
            Hunk::Delete { path } => {
                let p = resolve(path);
                if !p.is_file() {
                    return Err(format!(
                        "Cannot delete {}: file does not exist.",
                        p.display()
                    ));
                }
                ops.push(FileOp::Delete { path: p });
            }
            Hunk::Update {
                path,
                move_path,
                chunks,
            } => {
                let src = resolve(path);
                let original =
                    std::fs::read_to_string(&src).map_err(|e| format!("{}: {e}", src.display()))?;
                let updated = apply_chunks(&original, path, chunks)?;
                match move_path {
                    Some(dest) => {
                        let dst = resolve(dest);
                        let remove_after = (dst != src).then_some(src);
                        ops.push(FileOp::Write {
                            path: dst,
                            content: updated,
                            remove_after,
                        });
                    }
                    None => {
                        ops.push(FileOp::Write {
                            path: src,
                            content: updated,
                            remove_after: None,
                        });
                    }
                }
            }
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_trim_end_indent_and_unicode_matches() {
        let src = "fn main() {\n    let msg = \u{201C}hello \u{2014} world\u{201D};\n}\n";
        let r = replace_with_indent(
            src,
            "  let msg = \"hello - world\";",
            "  let msg = \"hi\";",
            false,
        )
        .unwrap();
        assert_eq!(r.mode, MatchMode::Normalized);
        assert!(r.content.contains("    let msg = \"hi\";"));
        assert_eq!(r.line, 2);

        let te =
            replace_with_indent("alpha  \nbeta\n", "alpha\nbeta", "gamma\nbeta", false).unwrap();
        assert_eq!(te.mode, MatchMode::TrimEnd);
        assert_eq!(te.content, "gamma\nbeta\n");

        let crlf = "a\r\nb\r\nc\r\n";
        let r_crlf = replace_with_indent(crlf, "b", "B", false).unwrap();
        assert_eq!(r_crlf.mode, MatchMode::Exact);
        assert_eq!(r_crlf.content, "a\r\nB\r\nc\r\n");
    }

    #[test]
    fn ambiguous_match_reports_line_numbers() {
        let err = replace_with_indent("x\nfoo\ny\nfoo\n", "foo", "bar", false).unwrap_err();
        assert_eq!(
            err,
            MatchError::Ambiguous {
                count: 2,
                lines: vec![2, 4]
            }
        );
        assert!(err.message().contains("lines 2, 4"));
    }

    #[test]
    fn miss_hints_show_already_applied_or_closest_lines() {
        let already = replace_with_indent("let x = 2;\n", "let x = 1;", "let x = 2;", false)
            .unwrap_err()
            .message();
        assert!(already.contains("already present"));

        let closest = replace_with_indent(
            "fn alpha() {}\nfn beta_value(x: i32) {}\n",
            "fn beta_value(x: i64) {}",
            "fn gamma() {}",
            false,
        )
        .unwrap_err()
        .message();
        assert!(closest.contains("2: fn beta_value"));
    }

    #[test]
    fn multi_file_patch_parses_and_validates_atomically() {
        let dir = std::env::temp_dir().join(format!("darling-patch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "line1\nline2\nline3\n").unwrap();
        std::fs::write(dir.join("old.txt"), "bye\n").unwrap();

        let patch = "\
*** Begin Patch
*** Add File: new.txt
+hello
+world
*** Update File: a.txt
@@ line1
-line2
+LINE_TWO
*** Delete File: old.txt
*** End Patch";
        let hunks = parse_patch(patch).unwrap();
        let ops = plan_patch(&hunks, |p| dir.join(p)).unwrap();
        assert_eq!(ops.len(), 3);
        assert!(matches!(&ops[0], FileOp::Write { content, .. } if content == "hello\nworld\n"));
        assert!(
            matches!(&ops[1], FileOp::Write { content, .. } if content == "line1\nLINE_TWO\nline3\n")
        );
        assert!(matches!(&ops[2], FileOp::Delete { .. }));

        // Bad hunk aborts the whole plan before anything is touched.
        let bad = "\
*** Begin Patch
*** Add File: should_not_exist.txt
+nope
*** Update File: a.txt
@@
-does_not_exist
+x
*** End Patch";
        let err = plan_patch(&parse_patch(bad).unwrap(), |p| dir.join(p)).unwrap_err();
        assert!(err.contains("could not match"));
        assert!(!dir.join("should_not_exist.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eof_hunk_matches_end_of_file() {
        let chunks = vec![UpdateChunk {
            change_context: None,
            old_lines: vec!["end".into()],
            new_lines: vec!["end".into(), "extra".into()],
            is_eof: true,
        }];
        let out = apply_chunks("end\nmiddle\nend\n", "f.txt", &chunks).unwrap();
        assert_eq!(out, "end\nmiddle\nend\nextra\n");
    }
}
