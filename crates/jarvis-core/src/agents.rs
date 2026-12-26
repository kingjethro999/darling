//! Background agents: the deep team (or parallel dispatch swarms) working on a task while
//! the conversation carries on, with live progress updates and persisted history.

use crate::{agent::Event, tools::Tools};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// More at once would starve the free-tier rate limits the conversation needs.
pub const MAX_RUNNING: usize = 3;
const MAX_HISTORY: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobView {
    pub id: String,
    pub task: String,
    pub kind: String,
    pub mode: String,
    pub state: State,
    pub phase: Option<String>,
    pub last_action: Option<String>,
    pub steps_run: usize,
    pub plan_goal: Option<String>,
    pub plan_steps: Vec<String>,
    pub spoken: Option<String>,
    pub report: Option<String>,
    pub started_at_rfc3339: String,
    pub elapsed_secs: u64,
    pub finished_at_rfc3339: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub task: String,
    pub kind: String,
    pub mode: String,
    pub state: State,
    pub phase: Option<String>,
    pub last_action: Option<String>,
    pub steps_run: usize,
    pub plan_goal: Option<String>,
    pub plan_steps: Vec<String>,
    /// What the user hears: one to three sentences.
    pub spoken: Option<String>,
    pub report: Option<String>,
    pub started: std::time::Instant,
    pub started_at_rfc3339: String,
    pub finished_at_rfc3339: Option<String>,
    abort: Option<tokio::task::AbortHandle>,
}

impl Job {
    pub fn line(&self) -> String {
        let task: String = self.task.chars().take(80).collect();
        let mins = self.started.elapsed().as_secs() / 60;
        let phase = self.phase.as_deref().unwrap_or("");
        match self.state {
            State::Running if !phase.is_empty() => {
                format!("{} running ({phase}, {mins} min): {task}", self.id)
            }
            State::Running => format!("{} running {mins} min: {task}", self.id),
            s => format!("{} {:?}: {task}", self.id, s).to_lowercase(),
        }
    }

    pub fn view(&self) -> JobView {
        JobView {
            id: self.id.clone(),
            task: self.task.clone(),
            kind: self.kind.clone(),
            mode: self.mode.clone(),
            state: self.state,
            phase: self.phase.clone(),
            last_action: self.last_action.clone(),
            steps_run: self.steps_run,
            plan_goal: self.plan_goal.clone(),
            plan_steps: self.plan_steps.clone(),
            spoken: self.spoken.clone(),
            report: self.report.clone(),
            started_at_rfc3339: self.started_at_rfc3339.clone(),
            elapsed_secs: self.started.elapsed().as_secs(),
            finished_at_rfc3339: self.finished_at_rfc3339.clone(),
        }
    }
}

#[derive(Default)]
pub struct Agents {
    next: AtomicU64,
    jobs: Mutex<Vec<Job>>,
    history_path: Option<PathBuf>,
}

impl Agents {
    pub fn with_history(dir: &Path) -> Self {
        let history_path = dir.join("agents_history.json");
        let mut jobs = vec![];
        let mut max_id = 0u64;
        if let Ok(raw) = std::fs::read_to_string(&history_path)
            && let Ok(saved) = serde_json::from_str::<Vec<JobView>>(&raw)
        {
            for v in saved.into_iter().take(MAX_HISTORY) {
                if let Some(n) = v.id.strip_prefix('a').and_then(|s| s.parse::<u64>().ok()) {
                    max_id = max_id.max(n);
                }
                jobs.push(Job {
                    id: v.id,
                    task: v.task,
                    kind: v.kind,
                    mode: v.mode,
                    state: if v.state == State::Running {
                        State::Stopped
                    } else {
                        v.state
                    },
                    phase: v.phase,
                    last_action: v.last_action,
                    steps_run: v.steps_run,
                    plan_goal: v.plan_goal,
                    plan_steps: v.plan_steps,
                    spoken: v.spoken,
                    report: v.report,
                    started: std::time::Instant::now(),
                    started_at_rfc3339: v.started_at_rfc3339,
                    finished_at_rfc3339: v.finished_at_rfc3339,
                    abort: None,
                });
            }
        }
        Self {
            next: AtomicU64::new(max_id),
            jobs: Mutex::new(jobs),
            history_path: Some(history_path),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Job>> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn persist_locked(&self, jobs: &[Job]) {
        let Some(path) = &self.history_path else {
            return;
        };
        let mut done: Vec<JobView> = jobs
            .iter()
            .filter(|j| j.state != State::Running)
            .rev()
            .take(MAX_HISTORY)
            .map(Job::view)
            .collect();
        done.reverse();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&done) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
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

    pub fn views(&self) -> Vec<JobView> {
        self.lock().iter().map(Job::view).collect()
    }

    /// Running agents, for the live block.
    pub fn brief(&self) -> String {
        self.running()
            .iter()
            .map(|j| format!("- agent {}", j.line()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn apply_event(&self, id: &str, e: &Event) -> Option<Vec<JobView>> {
        let mut jobs = self.lock();
        let job = jobs.iter_mut().find(|j| j.id == id)?;
        if job.state != State::Running {
            return None;
        }
        match e {
            Event::Phase { phase, .. } => job.phase = Some(phase.clone()),
            Event::Plan { goal, steps, .. } => {
                job.plan_goal = Some(goal.clone());
                job.plan_steps = steps.clone();
            }
            Event::ToolStart { name, .. } => {
                job.last_action = Some(format!("Running {name}"));
            }
            Event::ToolEnd {
                name, ok, summary, ..
            } => {
                job.steps_run += 1;
                let status = if *ok { "ok" } else { "failed" };
                let s: String = summary.chars().take(60).collect();
                job.last_action = Some(format!("{name} ({status}): {s}"));
            }
            _ => return None,
        }
        Some(jobs.iter().map(Job::view).collect())
    }

    fn finish(
        &self,
        id: &str,
        state: State,
        spoken: Option<String>,
        report: Option<String>,
    ) -> Option<(Job, Vec<JobView>)> {
        let mut jobs = self.lock();
        let job = jobs.iter_mut().find(|j| j.id == id)?;
        if job.state != State::Running {
            return None;
        }
        job.state = state;
        job.phase = None;
        job.spoken = spoken;
        job.report = report;
        job.finished_at_rfc3339 = Some(chrono::Local::now().to_rfc3339());
        job.abort = None;
        let cloned = job.clone();
        self.persist_locked(&jobs);
        let views = jobs.iter().map(Job::view).collect();
        Some((cloned, views))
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
        job.phase = None;
        job.finished_at_rfc3339 = Some(chrono::Local::now().to_rfc3339());
        let cloned = job.clone();
        self.persist_locked(&jobs);
        Ok(cloned)
    }

    pub fn stop_all(&self) -> Vec<Job> {
        let mut jobs = self.lock();
        let mut stopped = vec![];
        for job in jobs.iter_mut() {
            if job.state == State::Running {
                if let Some(a) = job.abort.take() {
                    a.abort();
                }
                job.state = State::Stopped;
                job.phase = None;
                job.finished_at_rfc3339 = Some(chrono::Local::now().to_rfc3339());
                stopped.push(job.clone());
            }
        }
        if !stopped.is_empty() {
            self.persist_locked(&jobs);
        }
        stopped
    }

    pub fn clear_finished(&self) -> usize {
        let mut jobs = self.lock();
        let before = jobs.len();
        jobs.retain(|j| j.state == State::Running);
        let removed = before - jobs.len();
        self.persist_locked(&jobs);
        removed
    }

    /// Starts the team (or quick loop) on `task` in the background.
    pub fn start(&self, tools: &Arc<Tools>, task: &str, code: bool) -> Result<Job, String> {
        self.start_with_opts(
            tools,
            task,
            "",
            if code { "code" } else { "general" },
            "team",
        )
    }

    pub fn start_with_opts(
        &self,
        tools: &Arc<Tools>,
        task: &str,
        context: &str,
        kind: &str,
        mode: &str,
    ) -> Result<Job, String> {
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
        let code = kind.eq_ignore_ascii_case("code");
        let mode_norm = if mode.eq_ignore_ascii_case("quick") {
            "quick"
        } else {
            "team"
        };
        let full_task = if context.trim().is_empty() {
            task.to_string()
        } else {
            format!("{task}\n\nContext:\n{}", context.trim())
        };
        let id = format!("a{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        let (t, task_owned, id_owned, mode_owned) =
            (tools.clone(), full_task, id.clone(), mode_norm.to_string());
        let handle = tokio::spawn(async move {
            let llm = t.llm.clone();
            let t_emit = t.clone();
            let id_emit = id_owned.clone();
            let emit = move |e: Event| {
                if let Some(views) = t_emit.agents.apply_event(&id_emit, &e) {
                    t_emit.host.agents_changed(views);
                }
            };
            let report = if mode_owned == "quick" {
                let live = crate::agent::live_state("");
                let schemas = crate::tools::team_schemas();
                let sys_prompt = "You are a background Darling agent. Finish the task with tools, verify results, and give a concise plain-text report.";
                let cfg = crate::agent::LoopCfg {
                    role: if code {
                        crate::config::Role::Coder
                    } else {
                        crate::config::Role::Worker
                    },
                    system: sys_prompt,
                    schemas: &schemas,
                    max_steps: 14,
                    turn: 0,
                    stream: false,
                    result_limit: 12_000,
                    learning: false,
                    time_budget: Some(std::time::Duration::from_secs(3 * 60)),
                    live: Some(&live),
                    checklist: None,
                    can_ask: false,
                };
                let mut work = vec![json!({ "role": "user", "content": task_owned })];
                match crate::agent::run_loop(&llm, &t, &cfg, &mut work, &emit).await {
                    Ok(o) => {
                        let spoken: String = o.text.chars().take(240).collect();
                        json!({ "ok": o.finished, "spoken": spoken, "report": o.text })
                    }
                    Err(e) => json!({ "ok": false, "verdict": "error", "error": e }),
                }
            } else {
                crate::team::run(&llm, &t, &task_owned, code, &[], 0, &emit).await
            };
            let ok = report["ok"] != json!(false) && report["verdict"] != json!("error");
            let spoken = report["spoken"].as_str().map(str::to_string);
            let full = report["report"]
                .as_str()
                .or(report["error"].as_str())
                .map(str::to_string);
            let state = if ok { State::Done } else { State::Failed };
            if let Some((job, views)) = t.agents.finish(&id_owned, state, spoken, full) {
                t.host.agents_changed(views);
                t.host.agent_done(&job);
            }
        });
        let job = Job {
            id,
            task: task.to_string(),
            kind: kind.to_string(),
            mode: mode_norm.to_string(),
            state: State::Running,
            phase: Some("starting".into()),
            last_action: None,
            steps_run: 0,
            plan_goal: None,
            plan_steps: vec![],
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            started_at_rfc3339: chrono::Local::now().to_rfc3339(),
            finished_at_rfc3339: None,
            abort: Some(handle.abort_handle()),
        };
        let views = {
            let mut jobs = self.lock();
            jobs.push(job.clone());
            jobs.iter().map(Job::view).collect()
        };
        tools.host.agents_changed(views);
        Ok(job)
    }

    /// Launches a parallel `dispatch` swarm in the background and returns its job ID immediately.
    pub fn start_dispatch(&self, tools: &Arc<Tools>, args: &Value) -> Result<Job, String> {
        let parts = crate::dispatch::parse(args)?;
        if self.running().len() >= MAX_RUNNING {
            return Err(format!(
                "{MAX_RUNNING} agents are already working; wait for one or stop one."
            ));
        }
        let summary = format!(
            "Parallel swarm ({}): {}",
            parts.len(),
            parts
                .iter()
                .map(|p| p.goal.chars().take(36).collect::<String>())
                .collect::<Vec<_>>()
                .join("; ")
        );
        let id = format!("a{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        let (t, id_owned, parts_owned) = (tools.clone(), id.clone(), parts);
        let handle = tokio::spawn(async move {
            let llm = t.llm.clone();
            let t_emit = t.clone();
            let id_emit = id_owned.clone();
            let emit = move |e: Event| {
                if let Some(views) = t_emit.agents.apply_event(&id_emit, &e) {
                    t_emit.host.agents_changed(views);
                }
            };
            let res = crate::dispatch::run_parts(&llm, &t, &parts_owned, 0, &emit).await;
            let ok = res["ok"] == json!(true);
            let finished = res["finished"].as_str().unwrap_or("0");
            let spoken = format!("Background swarm finished: {finished}.");
            let report = serde_json::to_string_pretty(&res["reports"]).unwrap_or_default();
            let state = if ok { State::Done } else { State::Failed };
            if let Some((job, views)) =
                t.agents
                    .finish(&id_owned, state, Some(spoken), Some(report))
            {
                t.host.agents_changed(views);
                t.host.agent_done(&job);
            }
        });
        let job = Job {
            id,
            task: summary,
            kind: "swarm".into(),
            mode: "dispatch".into(),
            state: State::Running,
            phase: Some("dispatching".into()),
            last_action: None,
            steps_run: 0,
            plan_goal: None,
            plan_steps: vec![],
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            started_at_rfc3339: chrono::Local::now().to_rfc3339(),
            finished_at_rfc3339: None,
            abort: Some(handle.abort_handle()),
        };
        let views = {
            let mut jobs = self.lock();
            jobs.push(job.clone());
            jobs.iter().map(Job::view).collect()
        };
        tools.host.agents_changed(views);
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
            "start" => match agents.start_with_opts(
                tools,
                s("task").unwrap_or(""),
                s("context").unwrap_or(""),
                s("kind").unwrap_or("general"),
                s("mode").unwrap_or("team"),
            ) {
                Ok(j) => {
                    json!({ "ok": true, "id": j.id, "mode": j.mode, "note": "Working in the background; the report comes back when it's done." })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            },
            "stop" => {
                let target = s("id").unwrap_or("");
                if target.eq_ignore_ascii_case("all") {
                    let stopped = agents.stop_all();
                    tools.host.agents_changed(agents.views());
                    return json!({ "ok": true, "stopped": stopped.iter().map(|j| j.id.clone()).collect::<Vec<_>>() });
                }
                match agents.stop(target) {
                    Ok(j) => {
                        tools.host.agents_changed(agents.views());
                        json!({ "ok": true, "verified": true, "id": j.id, "state": j.state })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "inspect" => {
                let id = s("id").unwrap_or("");
                let jobs = agents.all();
                let Some(j) = jobs.iter().find(|j| j.id == id) else {
                    return json!({ "ok": false, "error": format!("No agent {id}.") });
                };
                json!({ "ok": true, "agent": j.view() })
            }
            "clear" => {
                let removed = agents.clear_finished();
                tools.host.agents_changed(agents.views());
                json!({ "ok": true, "removed": removed })
            }
            "list" | "status" => {
                let views = agents.views();
                json!({ "ok": true, "agents": views })
            }
            _ => {
                json!({ "ok": false, "error": "action must be start, list, status, inspect, stop or clear" })
            }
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
            kind: "general".into(),
            mode: "team".into(),
            state: State::Running,
            phase: Some("planning".into()),
            last_action: None,
            steps_run: 0,
            plan_goal: None,
            plan_steps: vec![],
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            started_at_rfc3339: "2026-12-26T10:00:00+00:00".into(),
            finished_at_rfc3339: None,
            abort: None,
        });
        assert!(a.brief().contains("a1 running (planning"));
        assert_eq!(a.stop("a1").unwrap().state, State::Stopped);
        assert!(
            a.finish("a1", State::Done, Some("x".into()), None)
                .is_none()
        );
        assert!(a.stop("a1").is_err());
        assert!(a.brief().is_empty());
    }

    #[test]
    fn progress_stop_all_clear_and_history_roundtrip() {
        let dir = std::env::temp_dir().join(format!("darling-agents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = Agents::with_history(&dir);
        a.lock().push(Job {
            id: "a1".into(),
            task: "refactor parser".into(),
            kind: "code".into(),
            mode: "team".into(),
            state: State::Running,
            phase: Some("coding".into()),
            last_action: None,
            steps_run: 0,
            plan_goal: None,
            plan_steps: vec![],
            spoken: None,
            report: None,
            started: std::time::Instant::now(),
            started_at_rfc3339: "2026-12-26T10:00:00+00:00".into(),
            finished_at_rfc3339: None,
            abort: None,
        });
        assert!(
            a.apply_event(
                "a1",
                &Event::ToolEnd {
                    turn: 0,
                    id: "t1".into(),
                    name: "edit_file".into(),
                    ok: true,
                    summary: "patched".into(),
                }
            )
            .is_some()
        );
        assert_eq!(a.views()[0].steps_run, 1);
        assert_eq!(a.stop_all().len(), 1);
        let reloaded = Agents::with_history(&dir);
        assert_eq!(reloaded.views().len(), 1);
        assert_eq!(reloaded.views()[0].id, "a1");
        assert_eq!(reloaded.clear_finished(), 1);
        assert!(reloaded.views().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
