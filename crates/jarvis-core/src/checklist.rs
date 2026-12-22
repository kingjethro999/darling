//! Darling's own checklist for a multi-step job (Hermes' `todo_tool`, Codex's `update_plan`,
//! OpenCode's `todowrite`); not the user's to-do list, which lives in `schedule.rs`. The
//! model writes the whole list or merges changes by id, every call returns the full list,
//! and the HUD shows it live. Only one item is in progress at a
//! time, an item is completed only once the work is verified, and a failed step is cancelled
//! and replaced rather than marked done.

use serde::Serialize;
use serde_json::{Value, json};

/// Longest item text kept; most of an item's meaning is at its start.
const MAX_CONTENT_CHARS: usize = 500;
/// Most items one list holds.
const MAX_ITEMS: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    InProgress,
    Completed,
    Cancelled,
}

impl Status {
    fn parse(s: &str) -> Option<Status> {
        Some(match s.trim().to_lowercase().as_str() {
            "pending" | "todo" => Status::Pending,
            "in_progress" | "in-progress" | "active" | "doing" => Status::InProgress,
            "completed" | "done" | "complete" => Status::Completed,
            "cancelled" | "canceled" | "skipped" => Status::Cancelled,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: String,
    pub content: String,
    pub status: Status,
}

/// One conversation's checklist.
#[derive(Debug, Default)]
pub struct Checklist {
    items: Vec<Item>,
    /// The request (turn number) that last wrote it; an old list stops riding along.
    pub turn: u64,
}

/// The tool, for the quick brain and the team.
pub fn schema() -> Value {
    json!({ "type": "function", "function": {
        "name": "checklist",
        "description": "Your step list for a job of 3+ steps, shown live to the user. Pass todos to write it (the whole list, or merge:true to update by id); no args reads it. One item in_progress at a time; completed only once verified; a failed step is cancelled and a revised one added. Not the user's reminders.",
        "parameters": {"type":"object","properties":{
            "todos":{"type":"array","items":{"type":"object","properties":{
                "id":{"type":"string"},
                "content":{"type":"string"},
                "status":{"type":"string","enum":["pending","in_progress","completed","cancelled"]}
            },"required":["id","content","status"]}},
            "merge":{"type":"boolean"}
        }}
    }})
}

fn id_of(v: &Value) -> String {
    match &v["id"] {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn cap(text: &str) -> String {
    let t = text.trim();
    match t.char_indices().nth(MAX_CONTENT_CHARS) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t.to_string(),
    }
}

/// An item from the model's JSON; `taken` are ids already in the list, so an item sent
/// without an id gets a fresh number instead of overwriting another.
fn item_of(v: &Value, taken: &[Item]) -> Result<Item, String> {
    let content = v["content"].as_str().map(str::trim).unwrap_or("");
    if content.is_empty() {
        return Err(format!("Item {} needs content.", taken.len() + 1));
    }
    let id = Some(id_of(v)).filter(|i| !i.is_empty()).unwrap_or_else(|| {
        (taken.len() + 1..)
            .map(|n| n.to_string())
            .find(|n| !taken.iter().any(|t| &t.id == n))
            .unwrap_or_default()
    });
    let status = match v["status"].as_str() {
        Some(s) => Status::parse(s).ok_or_else(|| {
            format!("Item {id}: status must be pending, in_progress, completed or cancelled.")
        })?,
        None => Status::Pending,
    };
    Ok(Item {
        id,
        content: cap(content),
        status,
    })
}

impl Checklist {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Replaces the list, or with `merge` updates items by id (only the fields given) and
    /// appends new ones. A rejected write leaves the list as it was.
    pub fn write(&mut self, todos: &[Value], merge: bool) -> Result<(), String> {
        let mut next = if merge { self.items.clone() } else { vec![] };
        // The item this write puts in progress; on a merge the newest claim wins.
        let mut claimed: Option<String> = None;
        for v in todos {
            if merge {
                let id = id_of(v);
                if let Some(cur) = next.iter_mut().find(|x| !id.is_empty() && x.id == id) {
                    if let Some(c) = v["content"].as_str().filter(|c| !c.trim().is_empty()) {
                        cur.content = cap(c);
                    }
                    if let Some(s) = v["status"].as_str() {
                        cur.status = Status::parse(s).ok_or_else(|| {
                            format!("Item {id}: status must be pending, in_progress, completed or cancelled.")
                        })?;
                        if cur.status == Status::InProgress {
                            claimed = Some(id.clone());
                        }
                    }
                    continue;
                }
            }
            let item = item_of(v, &next)?;
            if item.status == Status::InProgress && (merge || claimed.is_none()) {
                claimed = Some(item.id.clone());
            }
            match next.iter_mut().find(|x| x.id == item.id) {
                // A repeated id in one write: the last one wins, in the first one's place.
                Some(cur) => *cur = item,
                None => next.push(item),
            }
        }
        next.truncate(MAX_ITEMS);
        // One item in progress: the one this write claimed, else the first; others wait.
        let keep = claimed.or_else(|| {
            next.iter()
                .find(|i| i.status == Status::InProgress)
                .map(|i| i.id.clone())
        });
        for it in next.iter_mut() {
            if it.status == Status::InProgress && keep.as_deref() != Some(it.id.as_str()) {
                it.status = Status::Pending;
            }
        }
        self.items = next;
        Ok(())
    }

    /// The tool call: write when `todos` is given, read otherwise; always the whole list.
    pub fn call(&mut self, args: &Value, turn: u64) -> Value {
        if let Some(todos) = args["todos"].as_array() {
            if let Err(e) = self.write(todos, args["merge"].as_bool().unwrap_or(false)) {
                return json!({ "ok": false, "error": e, "todos": self.items });
            }
            self.turn = turn;
        }
        json!({ "ok": true, "todos": self.items, "summary": self.summary() })
    }

    /// The unfinished part, for the `<live-state>` block, so the list survives the
    /// history being trimmed (Hermes re-injects it after compression). Finished items are
    /// left out: shown, they get done again.
    pub fn brief(&self) -> String {
        let open: Vec<String> = self
            .items
            .iter()
            .filter(|i| matches!(i.status, Status::Pending | Status::InProgress))
            .map(|i| {
                let mark = if i.status == Status::InProgress {
                    ">"
                } else {
                    " "
                };
                format!("- [{mark}] {}. {}", i.id, i.content)
            })
            .collect();
        if open.is_empty() {
            return String::new();
        }
        format!(
            "Your checklist ({}); carry on with it, or clear it (checklist with todos: []) if the user has moved on:\n{}",
            self.summary(),
            open.join("\n")
        )
    }

    /// "3 of 5 done, working on: run the tests".
    pub fn summary(&self) -> String {
        let done = self
            .items
            .iter()
            .filter(|i| i.status == Status::Completed)
            .count();
        let live = self
            .items
            .iter()
            .filter(|i| i.status != Status::Cancelled)
            .count();
        let mut s = format!("{done} of {live} done");
        if let Some(cur) = self.items.iter().find(|i| i.status == Status::InProgress) {
            s.push_str(&format!(", working on: {}", cur.content));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(t: &Checklist) -> Vec<(String, Status)> {
        t.items()
            .iter()
            .map(|i| (i.content.clone(), i.status))
            .collect()
    }

    #[test]
    fn writes_replace_and_merges_update_by_id() {
        let mut t = Checklist::default();
        t.write(
            &[
                json!({"id": "1", "content": "Read the error", "status": "in_progress"}),
                json!({"id": "2", "content": "Fix it"}),
                json!({"id": "3", "content": "Run the tests", "status": "pending"}),
            ],
            false,
        )
        .unwrap();
        assert_eq!(t.items().len(), 3);
        assert_eq!(t.items()[1].status, Status::Pending);
        t.write(
            &[
                json!({"id": "1", "status": "completed"}),
                json!({"id": "2", "status": "in_progress"}),
                json!({"id": "4", "content": "Commit", "status": "pending"}),
            ],
            true,
        )
        .unwrap();
        assert_eq!(
            list(&t),
            [
                ("Read the error".into(), Status::Completed),
                ("Fix it".into(), Status::InProgress),
                ("Run the tests".into(), Status::Pending),
                ("Commit".into(), Status::Pending),
            ]
        );
        assert_eq!(t.summary(), "1 of 4 done, working on: Fix it");
        // An item merged in without an id gets a fresh one rather than replacing item 2.
        t.write(&[json!({"content": "Push"})], true).unwrap();
        assert_eq!(t.items()[1].content, "Fix it");
        assert_eq!(t.items()[4].id, "5");
        // A fresh plan replaces everything.
        t.write(&[json!({"content": "Start over"})], false).unwrap();
        assert_eq!(list(&t), [("Start over".into(), Status::Pending)]);
    }

    #[test]
    fn a_merge_moves_the_work_on() {
        let mut t = Checklist::default();
        t.write(
            &[
                json!({"id": "1", "content": "one", "status": "in_progress"}),
                json!({"id": "2", "content": "two", "status": "pending"}),
            ],
            false,
        )
        .unwrap();
        // The model forgot to close item 1: the new claim still wins.
        t.write(&[json!({"id": "2", "status": "in_progress"})], true)
            .unwrap();
        assert_eq!(t.items()[0].status, Status::Pending);
        assert_eq!(t.items()[1].status, Status::InProgress);
    }

    #[test]
    fn the_brief_lists_only_open_items_and_the_tool_reads_and_writes() {
        let mut t = Checklist::default();
        assert_eq!(t.brief(), "");
        let r = t.call(
            &json!({"todos": [
                {"id": "1", "content": "Back up", "status": "completed"},
                {"id": "2", "content": "Upgrade", "status": "in_progress"},
                {"id": "3", "content": "Reboot", "status": "pending"},
            ]}),
            7,
        );
        assert_eq!(r["ok"], true);
        assert_eq!(t.turn, 7);
        let b = t.brief();
        assert!(b.contains("- [>] 2. Upgrade") && b.contains("- [ ] 3. Reboot"));
        assert!(!b.contains("Back up"));
        // Reading changes nothing, not even the turn.
        let r = t.call(&json!({}), 9);
        assert_eq!(r["todos"].as_array().unwrap().len(), 3);
        assert_eq!(t.turn, 7);
        let bad = t.call(&json!({"todos": [{"id": "4"}]}), 9);
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["todos"].as_array().unwrap().len(), 3);
        t.call(&json!({"todos": []}), 10);
        assert_eq!(t.brief(), "");
        assert_eq!(super::schema()["function"]["name"], "checklist");
    }

    #[test]
    fn only_one_item_is_in_progress() {
        let mut t = Checklist::default();
        t.write(
            &[
                json!({"id": "a", "content": "one", "status": "in_progress"}),
                json!({"id": "b", "content": "two", "status": "in_progress"}),
            ],
            false,
        )
        .unwrap();
        assert_eq!(t.items()[0].status, Status::InProgress);
        assert_eq!(t.items()[1].status, Status::Pending);
    }

    #[test]
    fn bad_writes_change_nothing() {
        let mut t = Checklist::default();
        t.write(&[json!({"id": "1", "content": "Keep me"})], false)
            .unwrap();
        assert!(
            t.write(&[json!({"id": "2", "content": " "})], false)
                .is_err()
        );
        assert!(
            t.write(&[json!({"id": "1", "status": "finished-ish"})], true)
                .is_err()
        );
        assert_eq!(list(&t), [("Keep me".into(), Status::Pending)]);
        // Aliases models use are understood; numeric ids work.
        t.write(&[json!({"id": 1, "status": "done"})], true)
            .unwrap();
        assert_eq!(t.items()[0].status, Status::Completed);
    }

    #[test]
    fn long_items_and_lists_are_capped() {
        let mut t = Checklist::default();
        let many: Vec<Value> = (0..80)
            .map(|i| json!({"id": i.to_string(), "content": "x".repeat(900)}))
            .collect();
        t.write(&many, false).unwrap();
        assert_eq!(t.items().len(), MAX_ITEMS);
        assert_eq!(t.items()[0].content.chars().count(), MAX_CONTENT_CHARS + 1);
    }
}
