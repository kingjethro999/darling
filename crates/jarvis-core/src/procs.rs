//! Background processes (Hermes' `terminal(background=true)` + `process_manage`, Codex's
//! exec sessions): a dev server, a watcher or a long build runs while the work goes on.
//! The `process` tool starts one (through the same safety gate as `run_shell`), reads its
//! output, waits for it, types into it and stops it. Each runs in its own process group,
//! so stopping it stops everything it started; quitting Darling stops them all.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::watch;

/// Processes running at once.
pub const MAX_RUNNING: usize = 6;
/// Finished processes kept, for their output.
const KEEP_FINISHED: usize = 10;
/// Output lines kept per process (the newest).
const KEEP_LINES: usize = 2_000;
/// Characters kept per line.
const LINE_CHARS: usize = 1_000;
/// Longest `wait`.
const MAX_WAIT: u64 = 300;
/// Lines one `poll` returns at most (the newest when more arrived).
const POLL_LINES: usize = 200;
/// How long `start` watches for early output (a port, an error) before returning.
const SETTLE: Duration = Duration::from_millis(2_500);

#[derive(Default)]
struct Log {
    lines: VecDeque<String>,
    /// Lines ever written; `lines` holds the last of them.
    total: usize,
    exit: Option<i32>,
    ended: Option<Instant>,
}

struct Proc {
    id: String,
    command: String,
    cwd: PathBuf,
    started: Instant,
    pid: Option<u32>,
    log: Arc<Mutex<Log>>,
    stdin: Arc<tokio::sync::Mutex<Option<ChildStdin>>>,
    exited: watch::Receiver<bool>,
    /// Lines already handed out by `poll`.
    seen: usize,
}

#[derive(Default)]
pub struct Procs {
    list: Mutex<Vec<Proc>>,
    next: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Terminal colour codes and cursor moves, which only cost tokens.
fn strip_ansi(text: &str) -> String {
    static ANSI: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    ANSI.get_or_init(|| regex::Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07").unwrap())
        .replace_all(text, "")
        .into_owned()
}

/// One line as kept: a progress bar redrawn with `\r` keeps its last state.
fn clean_line(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let text = text.trim_end_matches(['\n', '\r']);
    let last = text.rsplit('\r').next().unwrap_or("");
    let line = strip_ansi(last);
    match line.char_indices().nth(LINE_CHARS) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line,
    }
}

fn push(log: &Mutex<Log>, line: String) {
    let mut l = lock(log);
    l.lines.push_back(line);
    l.total += 1;
    while l.lines.len() > KEEP_LINES {
        l.lines.pop_front();
    }
}

fn read_into<R: AsyncRead + Unpin + Send + 'static>(stream: R, log: Arc<Mutex<Log>>) {
    tokio::spawn(async move {
        let mut r = BufReader::new(stream);
        let mut buf = vec![];
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => push(&log, clean_line(&buf)),
            }
        }
    });
}

/// Lines `from` (a line number) to the end that are still kept, and how many were lost.
fn since(log: &Log, from: usize) -> (Vec<String>, usize) {
    let first_kept = log.total - log.lines.len();
    let start = from.max(first_kept);
    let lost = start - from;
    (
        log.lines.iter().skip(start - first_kept).cloned().collect(),
        lost,
    )
}

fn tail(log: &Log, n: usize) -> Vec<String> {
    let skip = log.lines.len().saturating_sub(n);
    log.lines.iter().skip(skip).cloned().collect()
}

fn minutes(d: Duration) -> String {
    let s = d.as_secs();
    if s < 90 {
        format!("{s} s")
    } else {
        format!("{} min", s / 60)
    }
}

/// Stops a process and everything it started.
fn kill_tree(pid: u32) {
    #[cfg(unix)]
    {
        use nix::sys::signal::{Signal, killpg};
        use nix::unistd::Pid;
        let _ = killpg(Pid::from_raw(pid as i32), Signal::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .output();
    }
}

#[cfg(unix)]
fn force_kill_tree(pid: u32) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    let _ = killpg(Pid::from_raw(pid as i32), Signal::SIGKILL);
}

impl Proc {
    fn running(&self) -> bool {
        lock(&self.log).exit.is_none() && !*self.exited.borrow()
    }

    fn state(&self) -> Value {
        let l = lock(&self.log);
        let mut v = json!({
            "id": self.id,
            "command": self.command,
            "cwd": self.cwd,
            "running": l.exit.is_none(),
            "for": minutes(l.ended.unwrap_or_else(Instant::now) - self.started),
        });
        if let Some(code) = l.exit {
            v["exit_code"] = json!(code);
        }
        v
    }
}

impl Procs {
    /// Starts `command` in `cwd` in the background. The caller has already passed it
    /// through the shell's safety gate.
    pub async fn start(&self, command: &str, cwd: &Path) -> Value {
        {
            let mut list = lock(&self.list);
            if list.iter().filter(|p| p.running()).count() >= MAX_RUNNING {
                return json!({ "ok": false, "error": format!("{MAX_RUNNING} processes are already running; stop one first (process kill).") });
            }
            // Keep only the newest finished ones.
            let finished: Vec<String> = list
                .iter()
                .filter(|p| !p.running())
                .map(|p| p.id.clone())
                .collect();
            let drop = finished.len().saturating_sub(KEEP_FINISHED - 1);
            for id in finished.into_iter().take(drop) {
                list.retain(|p| p.id != id);
            }
        }
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                command,
            ]);
            c
        } else {
            let mut c = Command::new("/bin/bash");
            c.args(["-c", command]);
            c
        };
        crate::safety::scrub_child_env(&mut cmd);
        cmd.current_dir(cwd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env("NO_COLOR", "1")
            .env("FORCE_COLOR", "0")
            .kill_on_drop(false);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return json!({ "ok": false, "error": format!("Couldn't start it: {e}") }),
        };
        let log = Arc::new(Mutex::new(Log::default()));
        if let Some(out) = child.stdout.take() {
            read_into(out, log.clone());
        }
        if let Some(err) = child.stderr.take() {
            read_into(err, log.clone());
        }
        let stdin = Arc::new(tokio::sync::Mutex::new(child.stdin.take()));
        let (tx, rx) = watch::channel(false);
        let pid = child.id();
        let waiter_log = log.clone();
        tokio::spawn(async move {
            let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1);
            // Ended at once (so it's never signalled again: its id may be reused), but
            // waiters wake only after the readers drained what it wrote last.
            {
                let mut l = lock(&waiter_log);
                l.exit = Some(code);
                l.ended = Some(Instant::now());
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
            let _ = tx.send(true);
        });
        let id = format!("p{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        let mut exited = rx.clone();
        lock(&self.list).push(Proc {
            id: id.clone(),
            command: command.to_string(),
            cwd: cwd.to_path_buf(),
            started: Instant::now(),
            pid,
            log: log.clone(),
            stdin,
            exited: rx,
            seen: 0,
        });
        // Early output says whether it came up (a port, a URL) or failed at once.
        let _ = tokio::time::timeout(SETTLE, exited.wait_for(|d| *d)).await;
        let mut out = self.poll(&id);
        // The note is the activity row's summary; the how-to rides beside it.
        out["note"] = json!(match out["exit_code"].as_i64() {
            Some(code) => format!("{id} already ended (exit code {code})"),
            None => format!("{id} running in the background"),
        });
        out["next"] = json!(
            "poll for new output, wait to block until it ends, write to answer a prompt, kill to stop it"
        );
        out
    }

    fn find<'a>(list: &'a mut [Proc], id: &str) -> Option<&'a mut Proc> {
        let id = id.trim();
        list.iter_mut().find(|p| p.id == id)
    }

    /// The command a process was started with, if `id` is one of them.
    pub fn command_of(&self, id: &str) -> Option<String> {
        let mut list = lock(&self.list);
        Self::find(&mut list, id).map(|p| p.command.clone())
    }

    fn unknown(&self, id: &str) -> Value {
        let ids: Vec<String> = lock(&self.list).iter().map(|p| p.id.clone()).collect();
        json!({ "ok": false, "error": format!("No process {id}. Known: {}.", if ids.is_empty() { "none".into() } else { ids.join(", ") }) })
    }

    /// New output since the last poll, and the state.
    pub fn poll(&self, id: &str) -> Value {
        let mut list = lock(&self.list);
        let Some(p) = Self::find(&mut list, id) else {
            drop(list);
            return self.unknown(id);
        };
        let (mut lines, mut lost, total) = {
            let l = lock(&p.log);
            let (lines, lost) = since(&l, p.seen);
            (lines, lost, l.total)
        };
        p.seen = total;
        if lines.len() > POLL_LINES {
            lost += lines.len() - POLL_LINES;
            lines.drain(..lines.len() - POLL_LINES);
        }
        let mut v = p.state();
        v["ok"] = json!(true);
        v["output"] = json!(lines.join("\n"));
        if lost > 0 {
            v["skipped_lines"] = json!(lost);
        }
        v
    }

    /// The last `n` lines, whatever was polled.
    pub fn log(&self, id: &str, n: usize) -> Value {
        let mut list = lock(&self.list);
        let Some(p) = Self::find(&mut list, id) else {
            drop(list);
            return self.unknown(id);
        };
        let lines = tail(&lock(&p.log), n.clamp(1, 400));
        let mut v = p.state();
        v["ok"] = json!(true);
        v["output"] = json!(lines.join("\n"));
        v
    }

    /// Waits up to `secs` for it to end; then its state and the newest output.
    pub async fn wait(&self, id: &str, secs: u64) -> Value {
        let rx = {
            let mut list = lock(&self.list);
            match Self::find(&mut list, id) {
                Some(p) => p.exited.clone(),
                None => {
                    drop(list);
                    return self.unknown(id);
                }
            }
        };
        let mut rx = rx;
        let ended = tokio::time::timeout(
            Duration::from_secs(secs.clamp(1, MAX_WAIT)),
            rx.wait_for(|d| *d),
        )
        .await
        .is_ok();
        let mut v = self.poll(id);
        if !ended {
            v["timed_out"] = json!(true);
        }
        v
    }

    /// Types into it: `enter` presses Return after the text (answering a prompt).
    pub async fn write(&self, id: &str, data: &str, enter: bool) -> Value {
        let stdin = {
            let mut list = lock(&self.list);
            match Self::find(&mut list, id) {
                Some(p) if p.running() => p.stdin.clone(),
                Some(_) => return json!({ "ok": false, "error": "It has already ended." }),
                None => {
                    drop(list);
                    return self.unknown(id);
                }
            }
        };
        let mut guard = stdin.lock().await;
        let Some(pipe) = guard.as_mut() else {
            return json!({ "ok": false, "error": "Its input is closed." });
        };
        let mut bytes = data.as_bytes().to_vec();
        if enter {
            bytes.extend_from_slice(if cfg!(windows) { b"\r\n" } else { b"\n" });
        }
        match pipe.write_all(&bytes).await {
            Ok(()) => {
                let _ = pipe.flush().await;
                drop(guard);
                tokio::time::sleep(Duration::from_millis(600)).await;
                self.poll(id)
            }
            Err(e) => json!({ "ok": false, "error": format!("Couldn't write to it: {e}") }),
        }
    }

    /// Stops it and everything it started: politely, then by force after 3 s.
    pub async fn kill(&self, id: &str) -> Value {
        let (pid, rx) = {
            let mut list = lock(&self.list);
            match Self::find(&mut list, id) {
                Some(p) if p.running() => (p.pid, p.exited.clone()),
                Some(p) => {
                    let mut v = p.state();
                    v["ok"] = json!(true);
                    v["note"] = json!("It had already ended.");
                    return v;
                }
                None => {
                    drop(list);
                    return self.unknown(id);
                }
            }
        };
        let Some(pid) = pid else {
            return json!({ "ok": false, "error": "Its process id is unknown." });
        };
        kill_tree(pid);
        let mut rx = rx;
        let stopped = tokio::time::timeout(Duration::from_secs(3), rx.wait_for(|d| *d))
            .await
            .is_ok();
        #[cfg(unix)]
        if !stopped {
            force_kill_tree(pid);
            let _ = tokio::time::timeout(Duration::from_secs(2), rx.wait_for(|d| *d)).await;
        }
        let _ = stopped;
        let mut v = self.log(id, 20);
        v["ok"] = json!(!v["running"].as_bool().unwrap_or(true));
        v
    }

    pub fn list(&self) -> Value {
        let list = lock(&self.list);
        let procs: Vec<Value> = list
            .iter()
            .map(|p| {
                let mut v = p.state();
                v["last"] = json!(lock(&p.log).lines.back().cloned().unwrap_or_default());
                v
            })
            .collect();
        json!({ "ok": true, "processes": procs })
    }

    /// The running ones, for the `<live-state>` block.
    pub fn brief(&self) -> String {
        let list = lock(&self.list);
        let lines: Vec<String> = list
            .iter()
            .filter(|p| p.running())
            .map(|p| {
                let cmd: String = p.command.chars().take(80).collect();
                format!(
                    "- {} `{cmd}` in {}, running {}",
                    p.id,
                    p.cwd.display(),
                    minutes(p.started.elapsed())
                )
            })
            .collect();
        if lines.is_empty() {
            String::new()
        } else {
            format!(
                "Background processes (the process tool reads or stops them):\n{}",
                lines.join("\n")
            )
        }
    }

    /// Stops every running process; for when Darling quits.
    pub fn kill_all(&self) {
        for p in lock(&self.list).iter().filter(|p| p.running()) {
            if let Some(pid) = p.pid {
                kill_tree(pid);
            }
        }
    }

    /// The `process` tool, except `start` (the caller gates it first).
    pub async fn tool(&self, a: &Value) -> Value {
        let id = a["id"].as_str().unwrap_or("").trim();
        match a["action"].as_str().unwrap_or("list") {
            "list" => self.list(),
            "poll" => self.poll(id),
            "log" => self.log(id, a["lines"].as_u64().unwrap_or(100) as usize),
            "wait" => self.wait(id, a["timeout"].as_u64().unwrap_or(60)).await,
            "write" => {
                self.write(
                    id,
                    a["data"].as_str().unwrap_or(""),
                    a["enter"].as_bool().unwrap_or(true),
                )
                .await
            }
            "kill" => self.kill(id).await,
            other => {
                json!({ "ok": false, "error": format!("Unknown action {other}: start, list, poll, log, wait, write or kill.") })
            }
        }
    }
}

pub fn schema() -> Value {
    json!({ "type": "function", "function": {
        "name": "process",
        "description": "Background processes: start a dev server, watcher or long build and keep working (start: command, cwd; asks like run_shell, no sudo). poll: new output; log: last lines; wait: until it ends (timeout ≤ 300 s); write: type into it, checked like a command (enter: true presses Return); kill: stop it and its children; list. Darling stops them when it quits.",
        "parameters": {"type":"object","properties":{
            "action":{"type":"string","enum":["start","list","poll","log","wait","write","kill"]},
            "command":{"type":"string"},
            "cwd":{"type":"string"},
            "reason":{"type":"string"},
            "id":{"type":"string"},
            "data":{"type":"string"},
            "enter":{"type":"boolean"},
            "timeout":{"type":"integer"},
            "lines":{"type":"integer"}
        },"required":["action"]}
    }})
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn lines_lose_colour_codes_and_progress_redraws() {
        assert_eq!(clean_line(b"\x1b[32mok\x1b[0m done\n"), "ok done");
        assert_eq!(clean_line(b" 10%\r 55%\r100% built\r\n"), "100% built");
        assert_eq!(clean_line(&[b'x'; 1500]).chars().count(), LINE_CHARS + 1);
    }

    #[test]
    fn since_counts_lines_lost_off_the_front() {
        let mut l = Log::default();
        for i in 0..10 {
            l.lines.push_back(i.to_string());
            l.total += 1;
        }
        // Keep only the last 4 (as if 6 aged out).
        l.lines.drain(..6);
        let (lines, lost) = since(&l, 2);
        assert_eq!(lines, ["6", "7", "8", "9"]);
        assert_eq!(lost, 4);
        let (lines, lost) = since(&l, 8);
        assert_eq!((lines.len(), lost), (2, 0));
        assert_eq!(tail(&l, 2), ["8", "9"]);
    }

    #[tokio::test]
    async fn starts_polls_writes_and_kills_a_real_process() {
        let procs = Procs::default();
        let dir = std::env::temp_dir();
        // Ends by itself: start waits for it and returns its output.
        let quick = procs.start("echo hello; echo oops >&2; exit 3", &dir).await;
        assert_eq!(quick["running"], false, "{quick}");
        assert_eq!(quick["note"], "p1 already ended (exit code 3)");
        assert_eq!(quick["exit_code"], 3);
        let out = quick["output"].as_str().unwrap();
        assert!(out.contains("hello") && out.contains("oops"), "{out}");

        // Keeps running: answers what it is told, then is stopped with its child.
        let cmd = "echo ready; while read line; do echo \"got $line\"; done; sleep 60";
        let slow = procs.start(cmd, &dir).await;
        let id = slow["id"].as_str().unwrap().to_string();
        assert_eq!(slow["running"], true, "{slow}");
        assert_eq!(slow["note"], format!("{id} running in the background"));
        assert!(slow["output"].as_str().unwrap().contains("ready"));
        let w = procs.write(&id, "ping", true).await;
        assert!(w["output"].as_str().unwrap().contains("got ping"), "{w}");
        // Nothing new since the last poll.
        assert_eq!(procs.poll(&id)["output"], "");
        let timed = procs.wait(&id, 1).await;
        assert_eq!(timed["timed_out"], true);
        assert!(procs.brief().contains(&id));
        let k = procs.kill(&id).await;
        assert_eq!(k["ok"], true, "{k}");
        assert_eq!(k["running"], false);
        assert_eq!(procs.brief(), "");
        assert_eq!(procs.poll("p99")["ok"], false);
        assert_eq!(procs.list()["processes"].as_array().unwrap().len(), 2);
    }

    /// Records every approval asked for, and declines it.
    struct Declines(Mutex<Vec<String>>);

    impl crate::tools::Host for Declines {
        fn confirm(&self, title: String, _detail: String) -> crate::tools::BoxFut<bool> {
            lock(&self.0).push(title);
            Box::pin(async { false })
        }
        fn set_hud_visible(&self, _visible: bool) {}
        fn set_voice(&self, _voice: crate::config::Voice) {}
    }

    #[tokio::test]
    async fn typing_into_a_process_is_checked_like_a_command() {
        // A throwaway data folder, so the audit log and memory stay out of the real one.
        let dir = std::env::temp_dir().join(format!("darling-procs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = crate::config::Config::load(None);
        cfg.data_dir = dir.clone();
        cfg.prefs_path = dir.join("prefs.json");
        let host = Arc::new(Declines(Mutex::new(vec![])));
        let tools = crate::tools::Tools::new(
            Arc::new(cfg),
            Arc::new(crate::llm::Llm::new(vec![])),
            host.clone(),
            Arc::new(crate::sudo::Sudo::new().unwrap()),
        );
        // `cat` only reads, so it starts without asking.
        let started = tools
            .call("process", &json!({"action": "start", "command": "cat"}))
            .await;
        assert_eq!(started["running"], true, "{started}");
        let id = started["id"].as_str().unwrap();
        assert!(lock(&host.0).is_empty());
        // Words a shell would run ask first; declined, nothing reaches the process.
        let refused = tools
            .call(
                "process",
                &json!({"action": "write", "id": id, "data": "rm -rf ~/precious"}),
            )
            .await;
        assert_eq!(refused["denied"], true, "{refused}");
        assert_eq!(*lock(&host.0), ["Type into the background process?"]);
        assert_eq!(tools.procs.log(id, 10)["output"], "");
        // Hard blocks hold here too, and sudo is refused outright.
        let blocked = tools
            .call(
                "process",
                &json!({"action": "write", "id": id, "data": "rm -rf /"}),
            )
            .await;
        assert_eq!(blocked["blocked"], true, "{blocked}");
        let sudo = tools
            .call(
                "process",
                &json!({"action": "write", "id": id, "data": "sudo reboot"}),
            )
            .await;
        assert_eq!(sudo["ok"], false);
        // A read-only line goes straight through.
        let typed = tools
            .call(
                "process",
                &json!({"action": "write", "id": id, "data": "ls"}),
            )
            .await;
        assert!(typed["output"].as_str().unwrap().contains("ls"), "{typed}");
        assert_eq!(lock(&host.0).len(), 1);
        // Starting a command that changes things asks, with its own title.
        let asked = tools
            .call(
                "process",
                &json!({"action": "start", "command": "touch /tmp/darling-x"}),
            )
            .await;
        assert_eq!(asked["denied"], true, "{asked}");
        assert_eq!(lock(&host.0)[1], "Run in the background?");
        tools.procs.kill_all();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn kill_stops_the_children_too() {
        let procs = Procs::default();
        let started = procs
            .start("sleep 300 & echo child $!; wait", &std::env::temp_dir())
            .await;
        let id = started["id"].as_str().unwrap().to_string();
        let child: u32 = started["output"]
            .as_str()
            .unwrap()
            .trim()
            .strip_prefix("child ")
            .unwrap()
            .parse()
            .unwrap();
        let alive = |pid: u32| std::path::Path::new(&format!("/proc/{pid}")).exists();
        assert!(alive(child));
        assert_eq!(procs.kill(&id).await["ok"], true);
        // The sleep was reaped by init or is a zombie at most; give it a moment.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let gone = !alive(child)
            || std::fs::read_to_string(format!("/proc/{child}/stat"))
                .is_ok_and(|s| s.split_whitespace().nth(2) == Some("Z"));
        assert!(gone, "the child {child} outlived its process");
    }
}
