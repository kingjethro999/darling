//! The user's notes: a folder of Markdown files Darling writes to and searches ("make a
//! note…", "what did I note about the landlord?"). `~/Documents/Darling Notes` by default,
//! or any folder (an Obsidian vault) through `DARLING_NOTES_DIR` (EricTechPro's second
//! brain; isair's document search; the note plugins of the smaller assistants). Notes
//! without a title go to today's daily note, one timestamped line each.

use chrono::{DateTime, Local};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Notes {
    dir: PathBuf,
}

/// Largest note read back in full.
const READ_CAP: usize = 16_000;

impl Notes {
    pub fn new(dir: PathBuf) -> Self {
        Notes { dir }
    }

    /// `DARLING_NOTES_DIR`, else `~/Documents/Darling Notes`.
    pub fn default_dir(get: &dyn Fn(&str) -> Option<String>) -> PathBuf {
        if let Some(d) = get("DARLING_NOTES_DIR") {
            return crate::safety::expand_path(&d);
        }
        dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default()
            .join("Darling Notes")
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A title as a safe file name inside the folder: no separators, no leading dots,
    /// at most 80 characters, `.md` added.
    pub fn file_for(&self, title: &str) -> Option<PathBuf> {
        let clean: String = title
            .trim()
            .trim_end_matches(".md")
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => ' ',
                c if c.is_control() => ' ',
                c => c,
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let clean = clean.trim_start_matches(['.', ' ']).trim();
        if clean.is_empty() {
            return None;
        }
        let clean: String = clean.chars().take(80).collect();
        Some(self.dir.join(format!("{clean}.md")))
    }

    /// Adds `text`: to the note called `title` (created if new), or as a timestamped line
    /// in today's daily note. Read back to verify.
    pub fn add(&self, text: &str, title: Option<&str>, now: DateTime<Local>) -> Value {
        let text = text.trim();
        if text.is_empty() {
            return json!({ "ok": false, "error": "text is required" });
        }
        let (path, entry) = match title.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => match self.file_for(t) {
                Some(p) => {
                    let entry = if p.exists() {
                        format!("\n{text}\n")
                    } else {
                        format!("# {t}\n\n{text}\n")
                    };
                    (p, entry)
                }
                None => return json!({ "ok": false, "error": "That title can't be a file name." }),
            },
            None => {
                let p = self.dir.join(format!("{}.md", now.format("%Y-%m-%d")));
                let entry = if p.exists() {
                    format!("- {} {text}\n", now.format("%H:%M"))
                } else {
                    format!(
                        "# {}\n\n- {} {text}\n",
                        now.format("%A %-d %B %Y"),
                        now.format("%H:%M")
                    )
                };
                (p, entry)
            }
        };
        if let Err(e) = std::fs::create_dir_all(&self.dir) {
            return json!({ "ok": false, "error": e.to_string() });
        }
        use std::io::Write;
        let res = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(entry.as_bytes()));
        if let Err(e) = res {
            return json!({ "ok": false, "error": e.to_string() });
        }
        let verified = std::fs::read_to_string(&path).is_ok_and(|s| s.contains(text));
        json!({ "ok": verified, "verified": verified, "note": title_of(&path), "path": path })
    }

    fn files(&self) -> Vec<(PathBuf, std::time::SystemTime)> {
        let mut out = vec![];
        let mut stack = vec![(self.dir.clone(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name();
                if name.to_string_lossy().starts_with('.') {
                    continue; // .obsidian, .trash, hidden files
                }
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() && depth < 4 {
                    stack.push((p, depth + 1));
                } else if ft.is_file()
                    && p.extension().is_some_and(|x| {
                        x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("txt")
                    })
                    && let Ok(m) = e.metadata()
                {
                    out.push((p, m.modified().unwrap_or(std::time::UNIX_EPOCH)));
                }
            }
            if out.len() > 5_000 {
                break;
            }
        }
        out.sort_by_key(|(_, modified)| std::cmp::Reverse(*modified));
        out
    }

    /// The most recently changed notes.
    pub fn list(&self, max: usize) -> Value {
        let files = self.files();
        let notes: Vec<Value> = files
            .iter()
            .take(max.clamp(1, 50))
            .map(|(p, t)| {
                let when: DateTime<Local> = (*t).into();
                json!({ "note": title_of(p), "changed": when.format("%Y-%m-%d %H:%M").to_string() })
            })
            .collect();
        json!({ "ok": true, "folder": self.dir, "count": files.len(), "notes": notes })
    }

    /// One note by title (exact, then the newest whose title contains it).
    pub fn read(&self, title: &str) -> Value {
        let want = title.trim().trim_end_matches(".md").to_lowercase();
        if want.is_empty() {
            return json!({ "ok": false, "error": "title is required" });
        }
        let files = self.files();
        let hit = files
            .iter()
            .find(|(p, _)| title_of(p).to_lowercase() == want)
            .or_else(|| {
                files
                    .iter()
                    .find(|(p, _)| title_of(p).to_lowercase().contains(&want))
            });
        match hit.and_then(|(p, _)| std::fs::read_to_string(p).ok().map(|s| (p, s))) {
            Some((p, s)) => {
                let total = s.chars().count();
                json!({
                    "ok": true,
                    "note": title_of(p),
                    "content": s.chars().take(READ_CAP).collect::<String>(),
                    "truncated": total > READ_CAP,
                })
            }
            None => json!({ "ok": false, "error": format!("No note called {title}.") }),
        }
    }

    /// Lines mentioning every word of `query` (case-insensitive), newest notes first.
    pub fn search(&self, query: &str, max: usize) -> Value {
        let words: Vec<String> = query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if words.is_empty() {
            return json!({ "ok": false, "error": "query is required" });
        }
        let mut hits = vec![];
        'files: for (p, _) in self.files() {
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let title = title_of(&p);
            let in_title = words
                .iter()
                .all(|w| title.to_lowercase().contains(w.as_str()));
            for (i, line) in text.lines().enumerate() {
                let l = line.to_lowercase();
                if in_title && i == 0 || words.iter().all(|w| l.contains(w.as_str())) {
                    hits.push(json!({ "note": title, "line": i + 1, "text": line.trim().chars().take(300).collect::<String>() }));
                    if hits.len() >= max.clamp(1, 40) {
                        break 'files;
                    }
                }
            }
        }
        json!({ "ok": true, "count": hits.len(), "matches": hits })
    }
}

fn title_of(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn notes() -> (Notes, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "darling-notes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        (Notes::new(dir.clone()), dir)
    }

    #[test]
    fn titles_stay_inside_the_folder() {
        let (n, dir) = notes();
        assert_eq!(
            n.file_for("../../etc/passwd").unwrap(),
            dir.join("etc passwd.md")
        );
        assert_eq!(
            n.file_for("Shopping list.md").unwrap(),
            dir.join("Shopping list.md")
        );
        assert!(n.file_for("  ").is_none());
        assert!(n.file_for("...").is_none());
    }

    #[test]
    fn add_list_read_search() {
        let (n, dir) = notes();
        let at = Local.with_ymd_and_hms(2026, 12, 16, 9, 5, 0).unwrap();
        assert_eq!(
            n.add("Call the landlord about the leak", None, at)["ok"],
            true
        );
        assert_eq!(n.add("Paint is Dulux white", None, at)["ok"], true);
        let daily = std::fs::read_to_string(dir.join("2026-12-16.md")).unwrap();
        assert!(daily.starts_with("# Wednesday 16 December 2026\n"));
        assert!(daily.contains("- 09:05 Call the landlord") && daily.contains("- 09:05 Paint"));
        assert_eq!(n.add("eggs", Some("Shopping"), at)["note"], "Shopping");
        n.add("milk", Some("Shopping"), at);
        assert_eq!(
            std::fs::read_to_string(dir.join("Shopping.md")).unwrap(),
            "# Shopping\n\neggs\n\nmilk\n"
        );
        assert_eq!(n.list(10)["count"], 2);
        assert!(n.read("shop")["content"].as_str().unwrap().contains("milk"));
        assert_eq!(n.read("nothing here")["ok"], false);
        let s = n.search("LANDLORD leak", 10);
        assert_eq!(s["count"], 1);
        assert_eq!(s["matches"][0]["note"], "2026-12-16");
        assert_eq!(n.search("shopping", 10)["matches"][0]["note"], "Shopping");
        assert_eq!(n.add("  ", None, at)["ok"], false);
        let _ = std::fs::remove_dir_all(dir);
    }
}
