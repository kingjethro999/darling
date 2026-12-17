//! Undo for the files Darling changes. Before `write_file` or `edit_file` touches a file,
//! its current content (or the fact that it didn't exist) is kept, so "undo that" can put
//! things back. Hermes snapshots whole folders in a shadow git store; a desktop assistant
//! changes a few files at a time, so a copy per change is enough.
//!
//! Changes are grouped by turn: "undo that" reverses everything the last turn with changes
//! did, newest first. Undoing is itself recorded, so an undo can be undone. Copies live
//! under `~/.local/share/darling/checkpoints`, readable only by the user; the newest 60
//! changes are kept, and files over 20 MB get no copy (their change is then final).

use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

const KEEP: usize = 60;
const MAX_COPY: u64 = 20 * 1024 * 1024;

pub struct Checkpoints {
    dir: PathBuf,
    lock: Mutex<()>,
}

/// A change about to happen: hand it back to [`Checkpoints::commit`] once the file was
/// written, or drop it if the write failed.
pub struct Pending {
    entry: Value,
}

/// A fingerprint that stays the same across Darling versions (std's hasher may not).
fn hash(bytes: &[u8]) -> String {
    use sha1::Digest;
    sha1::Sha1::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    opts.open(path)?.write_all(bytes)
}

impl Checkpoints {
    pub fn new(data_dir: &Path) -> Checkpoints {
        Checkpoints {
            dir: data_dir.join("checkpoints"),
            lock: Mutex::new(()),
        }
    }

    fn index(&self) -> PathBuf {
        self.dir.join("index.jsonl")
    }

    fn entries(&self) -> Vec<Value> {
        std::fs::read_to_string(self.index())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }

    fn save_entries(&self, entries: &[Value]) -> std::io::Result<()> {
        let text: String = entries.iter().map(|e| format!("{e}\n")).collect();
        let tmp = self.index().with_extension("jsonl.tmp");
        write_private(&tmp, text.as_bytes())?;
        std::fs::rename(tmp, self.index())
    }

    /// Records the state of `path` before a change made during `turn` (any id unique to
    /// one request, such as the time it started). `None` when no copy can be kept (the
    /// file is too big or unreadable); the change then can't be undone.
    pub fn begin(&self, path: &Path, turn: u64, by: &str) -> Option<Pending> {
        std::fs::create_dir_all(self.dir.join("files")).ok()?;
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = format!(
            "{}-{:04}",
            chrono::Local::now().format("%Y%m%d-%H%M%S%3f"),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 10_000
        );
        let existed = path.is_file();
        if existed {
            if std::fs::metadata(path).ok()?.len() > MAX_COPY {
                return None;
            }
            let bytes = std::fs::read(path).ok()?;
            write_private(&self.dir.join("files").join(&id), &bytes).ok()?;
        }
        Some(Pending {
            entry: json!({
                "id": id,
                "turn": turn,
                "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                "path": path.to_string_lossy(),
                "existed": existed,
                "by": by,
            }),
        })
    }

    /// The change landed: remember what the file looks like now, so an undo can tell
    /// whether someone changed it again since.
    pub fn commit(&self, pending: Pending, path: &Path) {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut entry = pending.entry;
        entry["after"] = json!(std::fs::read(path).map(|b| hash(&b)).unwrap_or_default());
        let mut entries = self.entries();
        entries.push(entry);
        let drop = entries.len().saturating_sub(KEEP);
        for old in entries.drain(..drop) {
            if let Some(id) = old["id"].as_str() {
                let _ = std::fs::remove_file(self.dir.join("files").join(id));
            }
        }
        let _ = self.save_entries(&entries);
    }

    /// The change didn't happen: forget its copy.
    pub fn discard(&self, pending: Pending) {
        if let Some(id) = pending.entry["id"].as_str() {
            let _ = std::fs::remove_file(self.dir.join("files").join(id));
        }
    }

    /// The newest changes, newest first, for the `undo` tool's list.
    pub fn list(&self, max: usize) -> Vec<Value> {
        self.entries()
            .iter()
            .rev()
            .take(max)
            .map(|e| json!({ "at": e["at"], "path": e["path"], "change": if e["existed"] == json!(true) { "changed" } else { "created" }, "by": e["by"] }))
            .collect()
    }

    /// The changes "undo" would reverse: every change of the newest turn with changes, or
    /// the newest change to `path`. Newest first.
    pub fn plan(&self, path: Option<&Path>) -> Vec<Value> {
        let entries = self.entries();
        match path {
            Some(p) => entries
                .iter()
                .rev()
                .find(|e| e["path"].as_str().map(Path::new) == Some(p))
                .cloned()
                .into_iter()
                .collect(),
            None => {
                let Some(turn) = entries.last().map(|e| e["turn"].clone()) else {
                    return vec![];
                };
                entries
                    .iter()
                    .rev()
                    .take_while(|e| e["turn"] == turn)
                    .cloned()
                    .collect()
            }
        }
    }

    /// True when the file no longer looks the way the change left it.
    pub fn changed_since(entry: &Value) -> bool {
        let now = entry["path"]
            .as_str()
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| hash(&b))
            .unwrap_or_default();
        entry["after"].as_str().unwrap_or("") != now
    }

    /// Puts back what the planned changes replaced, newest first. Each restore is recorded
    /// as a change of its own in turn `turn`, so it can be undone too.
    pub fn undo(&self, planned: &[Value], turn: u64) -> Vec<Value> {
        let mut done = vec![];
        for e in planned {
            let Some(path) = e["path"].as_str().map(PathBuf::from) else {
                continue;
            };
            let id = e["id"].as_str().unwrap_or("");
            let pending = self.begin(&path, turn, "undo");
            let result = if e["existed"] == json!(true) {
                std::fs::read(self.dir.join("files").join(id)).and_then(|bytes| {
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::write(&path, &bytes)?;
                    // Verify by reading back.
                    if std::fs::read(&path)? == bytes {
                        Ok("restored")
                    } else {
                        Err(std::io::Error::other("the file reads back differently"))
                    }
                })
            } else {
                match std::fs::remove_file(&path) {
                    Ok(()) => Ok("removed (Darling had created it)"),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("already gone"),
                    Err(e) => Err(e),
                }
            };
            match result {
                Ok(what) => {
                    if let Some(p) = pending {
                        self.commit(p, &path);
                    }
                    done.push(
                        json!({ "path": path.to_string_lossy(), "ok": true, "result": what }),
                    );
                }
                Err(err) => {
                    if let Some(p) = pending {
                        self.discard(p);
                    }
                    done.push(json!({ "path": path.to_string_lossy(), "ok": false, "error": err.to_string() }))
                }
            }
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("darling-undo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn change(cp: &Checkpoints, path: &Path, text: &str, turn: u64) {
        let p = cp.begin(path, turn, "write_file").unwrap();
        std::fs::write(path, text).unwrap();
        cp.commit(p, path);
    }

    #[test]
    fn a_turn_of_changes_is_undone_newest_first() {
        let d = temp("turn");
        let cp = Checkpoints::new(&d);
        let a = d.join("a.txt");
        let b = d.join("b.txt");
        std::fs::write(&a, "original").unwrap();
        change(&cp, &a, "first edit", 1);
        change(&cp, &a, "second edit", 2);
        change(&cp, &b, "new file", 2);
        let plan = cp.plan(None);
        assert_eq!(plan.len(), 2);
        let done = cp.undo(&plan, 3);
        assert!(done.iter().all(|r| r["ok"] == true), "{done:?}");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "first edit");
        assert!(!b.exists());
        // The undo is a change of its own: undoing it brings the edits back.
        let redo = cp.plan(None);
        cp.undo(&redo, 4);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "second edit");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "new file");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn one_path_and_later_edits_are_noticed() {
        let d = temp("path");
        let cp = Checkpoints::new(&d);
        let a = d.join("a.txt");
        let b = d.join("b.txt");
        change(&cp, &a, "a1", 1);
        change(&cp, &b, "b1", 1);
        let plan = cp.plan(Some(&a));
        assert_eq!(plan.len(), 1);
        assert!(!Checkpoints::changed_since(&plan[0]));
        std::fs::write(&a, "the user typed this later").unwrap();
        assert!(Checkpoints::changed_since(&plan[0]));
        assert_eq!(cp.list(10).len(), 2);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_the_newest_changes_are_kept() {
        let d = temp("keep");
        let cp = Checkpoints::new(&d);
        let a = d.join("a.txt");
        std::fs::write(&a, "0").unwrap();
        for i in 0..KEEP + 5 {
            change(&cp, &a, &i.to_string(), i as u64);
        }
        assert_eq!(cp.entries().len(), KEEP);
        assert_eq!(
            std::fs::read_dir(d.join("checkpoints/files"))
                .unwrap()
                .count(),
            KEEP
        );
        let _ = std::fs::remove_dir_all(d);
    }
}
