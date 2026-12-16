//! Background agents: the deep team working on a task while the conversation carries on.
//!
//! EricTechPro/jarvis' `send_agent`: `delegate` blocks the turn until the team is done;
//! an agent started here runs on its own, up to three at once, and its report comes back
//! into the conversation when it finishes (the shell speaks it when Darling is quiet and
//! adds it to the history, so Darling remembers the work; Hermes #5712). Approvals it
//! needs appear as the usual authorization sheet.

use crate::{agent::Event, tools::Tools};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

/// More at once would starve the free-tier rate limits the conversation needs.
pub const MAX_RUNNING: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub task: String,
    pub state: State,
    /// What the user hears: one to three sentences.
    pub spoken: Option<String>,
    pub report: Option<String>,
    pub started: std::time::Instant,
    abort: Option<tokio::task::AbortHandle>,
}

impl Job {
    pub fn line(&self) -> String {
        let task: String = self.task.chars().take(80).collect();
        let mins = self.started.elapsed().as_secs() / 60;
        match self.state {
            State::Running => format!("{} running {mins} min: {task}", self.id),
            s => format!("{} {:?}: {task}", self.id, s).to_lowercase(),
        }
    }
}

#[derive(Default)]
pub struct Agents {
    next: AtomicU64,
    jobs: Mutex<Vec<Job>>,
}

impl Agents {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Job>> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn running(&self) -> Vec<Job> {
        self.lock()
            .iter()
            .filter(|j| j.state == State::Running)
            .cloned()
            .collect()
    }

    pub fn all(&self) -> Vec<Job> {
        self.lock().clone()
    }

    /// Running agents, for the live block.
    pub fn brief(&self) -> String {
        self.running()
            .iter()
            .map(|j| format!("- agent {}", j.line()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn finish(
        &self,
        id: &str,
        state: State,
        spoken: Option<String>,
        report: Option<String>,
    ) -> Option<Job> {
        let mut jobs = self.lock();
        let job = jobs.iter_mut().find(|j| j.id == id)?;
        if job.state != State::Running {
            return None; // stopped first
        }
        job.state = state;
        job.spoken = spoken;
        job.report = report;
        job.abort = None;
        Some(job.clone())
    }

    pub fn stop(&self, id: &str) -> Result<Job, String> {
        let mut jobs = self.lock();
        let job = jobs
            .iter_mut()
            .find(|j| j.id == id.trim())
            .ok_or_else(|| format!("No agent {id}."))?;
        if job.state != State::Running {
            return Err(format!("Agent {} already {:?}.", job.id, job.state).to_lowercase());
        }
        if let Some(a) = job.abort.take() {
            a.abort();
        }
        job.state = State::Stopped;
        Ok(job.clone())
    }

    /// Starts the team on `task` in the background. `tools` must be the shared instance.
    pub fn start(&self, tools: &Arc<Tools>, task: &str, code: bool) -> Result<Job, String> {
        let task = task.trim();
        if task.chars().count() < 4 {
            return Err(
                "task is required: everything the agent needs, it can't see this conversation"
                    .into(),
            );
        }
        if self.running().len() >= MAX_RUNNING {
            return Err(format!(
                "{MAX_RUNNING} agents are already working; wait for one or stop one."
            ));
        }
        let id = format!("a{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        let (t, task_owned, id_owned) = (tools.clone(), task.to_string(), id.clone());
        let handle = tokio::spawn(async move {
            let llm = t.llm.clone();
            let quiet = |_e: Event| {};
            let report = crate::team::run(&llm, &t, &task_owned, code, &[], 0, &quiet).await;
            let ok = report["ok"] != json!(false) && report["verdict"] != json!("error");
            let spoken = report["spoken"].as_str().map(str::to_string);
            let full = report["report"]
                .as_str()
                .or(report["error"].as_str())
                .map(str::to_string);
            let state = if ok { State::Done } else { State::Failed };
            if let Some(job) = t.agents.finish(&id_owned, state, spoken, full) {
                t.host.agent_done(&job);
            }
        });
        let job = Job {
            id,
            task: task.to_string(),
            state: State::Running,
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            abort: Some(handle.abort_handle()),
        };
        self.lock().push(job.clone());
        Ok(job)
    }

    /// The `agents` tool.
    pub fn tool(tools: &Arc<Tools>, a: &Value) -> Value {
        let s = |k: &str| {
            a.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
        };
        let agents = &tools.agents;
        match s("action").unwrap_or("list") {
            "start" => {
                match agents.start(tools, s("task").unwrap_or(""), s("kind") == Some("code")) {
                    Ok(j) => {
                        json!({ "ok": true, "id": j.id, "note": "Working in the background; the report comes back when it's done. Tell the user in a few words and carry on." })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "stop" => match agents.stop(s("id").unwrap_or("")) {
                Ok(j) => json!({ "ok": true, "verified": true, "id": j.id, "state": j.state }),
                Err(e) => json!({ "ok": false, "error": e }),
            },
            "list" | "status" => {
                let jobs = agents.all();
                json!({ "ok": true, "agents": jobs.iter().map(|j| json!({
                    "id": j.id, "state": j.state, "task": j.task.chars().take(120).collect::<String>(),
                    "spoken": j.spoken, "report": j.report.as_deref().map(|r| r.chars().take(1_500).collect::<String>()),
                })).collect::<Vec<_>>() })
            }
            _ => json!({ "ok": false, "error": "action must be start, list or stop" }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_and_finish_keep_one_outcome() {
        let a = Agents::default();
        a.lock().push(Job {
            id: "a1".into(),
            task: "sum up the news".into(),
            state: State::Running,
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            abort: None,
        });
        assert!(a.brief().contains("a1 running"));
        assert_eq!(a.stop("a1").unwrap().state, State::Stopped);
        // A run that finishes after being stopped doesn't overwrite the stop.
        assert!(
            a.finish("a1", State::Done, Some("x".into()), None)
                .is_none()
        );
        assert!(a.stop("a1").is_err());
        assert!(a.brief().is_empty());
    }
}
