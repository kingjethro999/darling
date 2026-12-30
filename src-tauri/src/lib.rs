//! Desktop shell: window, tray, hotkeys, wake word, and the bridge between the HUD and the core.

use jarvis_core::{
    agent::{Agent, Event},
    config::{Config, Prefs, TtsMode, Voice, WakeSensitivity},
    keys, keyseek,
    llm::Llm,
    memory::Target,
    sudo::Sudo,
    sys,
    tools::{BoxFut, Host, Tools},
    voice::{self, Answer, Mic, Speaker, Vad},
    wakeword::WakeWord,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, async_runtime::JoinHandle};
// Tray, menus, global hotkeys and a second instance are desktop Tauri APIs (`cfg(desktop)`).
#[cfg(desktop)]
use tauri::{
    WindowEvent,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
#[cfg(desktop)]
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tokio::sync::oneshot;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------ confirmations

/// Authorizations and `ask_user` questions waiting on the user; they share one id counter
/// because the HUD shows both on the same sheet, one at a time.
#[derive(Default)]
struct Confirmations {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
    questions: Mutex<HashMap<u64, oneshot::Sender<Option<String>>>>,
}

#[derive(Clone, Serialize)]
struct ConfirmRequest {
    id: u64,
    title: String,
    detail: String,
    irreversible: bool,
}

#[derive(Clone, Serialize)]
struct QuestionRequest {
    id: u64,
    question: String,
    choices: Vec<String>,
}

/// How long a question waits for an answer before the team carries on without one.
const QUESTION_WAIT: Duration = Duration::from_secs(120);

struct TauriHost {
    app: AppHandle,
    confirms: Arc<Confirmations>,
}

impl Host for TauriHost {
    fn confirm(&self, title: String, detail: String) -> BoxFut<bool> {
        self.confirm_with_risk(title, detail, false)
    }

    fn confirm_with_risk(&self, title: String, detail: String, irreversible: bool) -> BoxFut<bool> {
        let id = self.confirms.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = oneshot::channel();
        lock(&self.confirms.pending).insert(id, tx);
        show_main(&self.app);
        // In a voice conversation, ask out loud; the follow-up window hears the answer.
        let st = self.app.state::<AppState>();
        if st.conversation.load(Ordering::SeqCst) {
            st.speaker.say(&format!(
                "{title} Please review the request and choose Allow or Cancel on screen."
            ));
        }
        let _ = self.app.emit(
            "confirm",
            ConfirmRequest {
                id,
                title,
                detail,
                irreversible,
            },
        );
        let (app, confirms) = (self.app.clone(), self.confirms.clone());
        Box::pin(async move {
            // No answer within 90 s means no.
            let approved = tokio::time::timeout(Duration::from_secs(90), rx)
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or(false);
            lock(&confirms.pending).remove(&id);
            let _ = app.emit("confirm_closed", id);
            approved
        })
    }

    fn ask_user(&self, q: jarvis_core::clarify::Question) -> BoxFut<Option<String>> {
        let id = self.confirms.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = oneshot::channel();
        lock(&self.confirms.questions).insert(id, tx);
        show_main(&self.app);
        // In a voice conversation, ask out loud; the follow-up window hears the answer.
        let st = self.app.state::<AppState>();
        if st.conversation.load(Ordering::SeqCst) {
            st.speaker.say(&jarvis_core::clarify::spoken(&q));
        }
        let _ = self.app.emit(
            "question",
            QuestionRequest {
                id,
                question: q.question,
                choices: q.choices,
            },
        );
        let (app, confirms) = (self.app.clone(), self.confirms.clone());
        Box::pin(async move {
            let answer = tokio::time::timeout(QUESTION_WAIT, rx)
                .await
                .ok()
                .and_then(Result::ok)
                .flatten();
            lock(&confirms.questions).remove(&id);
            let _ = app.emit("confirm_closed", id);
            answer
        })
    }

    fn set_hud_visible(&self, visible: bool) {
        if let Some(w) = self.app.get_webview_window("main") {
            let _ = if visible { w.show() } else { w.hide() };
        }
    }

    fn scheduled(&self, item: &jarvis_core::schedule::Item) {
        // The HUD's countdown list shows what's due within a day.
        if let Some(due) = item.due_at() {
            let secs = (due - chrono::Local::now()).num_seconds();
            if (0..=86_400).contains(&secs) {
                let _ = self.app.emit(
                    "timer",
                    json!({ "id": item.id, "label": item.text, "seconds": secs, "state": "set" }),
                );
            }
        }
    }

    fn notice(&self, text: String) {
        let _ = self.app.emit("notice", text);
    }

    fn open_setup(&self) {
        show_main(&self.app);
        let _ = self.app.emit("open_setup", ());
    }

    /// Puts a file on the HUD's media stage. Only that file is opened to the webview (the
    /// asset protocol's scope starts empty), and Darling comes to the front to show it.
    fn show_media(&self, media: &jarvis_core::media::Shown) -> bool {
        if let Err(e) = self.app.asset_protocol_scope().allow_file(&media.path) {
            tracing::warn!("can't show {}: {e}", media.path.display());
            return false;
        }
        *lock(&self.app.state::<AppState>().shown) = Some(media.path.clone());
        show_main(&self.app);
        self.app.emit("media", media).is_ok()
    }

    fn close_media(&self) {
        *lock(&self.app.state::<AppState>().shown) = None;
        let _ = self.app.emit("media_close", ());
    }

    fn shown_media(&self) -> Option<std::path::PathBuf> {
        lock(&self.app.state::<AppState>().shown).clone()
    }

    fn control_media(&self, cmd: &jarvis_core::media::MediaCmd) -> bool {
        self.app.emit("media_control", cmd).is_ok()
    }

    fn highlight(&self, rect: [i64; 4], label: &str) {
        show_highlight(&self.app, rect, label, 420);
    }

    fn highlight_for(&self, rect: [i64; 4], label: &str, duration_ms: u64) {
        show_highlight(&self.app, rect, label, duration_ms);
    }

    fn agent_done(&self, job: &jarvis_core::agents::Job) {
        let st = self.app.state::<AppState>();
        let what = match job.state {
            jarvis_core::agents::State::Done => "finished",
            jarvis_core::agents::State::Failed => "couldn't finish",
            _ => "stopped",
        };
        let line = job
            .spoken
            .clone()
            .unwrap_or_else(|| format!("Background agent {} {what}.", job.id));
        let _ = self
            .app
            .emit("notice", format!("Agent {} {what}: {}", job.id, line));
        lock(&st.announce).push_back(line);
        // Into the conversation, once any running turn lets go of the agent.
        let (agent, job) = (st.agent.clone(), job.clone());
        tauri::async_runtime::spawn(async move { agent.lock().await.note_agent(&job) });
    }

    fn agents_changed(&self, jobs: Vec<jarvis_core::agents::JobView>) {
        let _ = self.app.emit("agents_updated", jobs);
    }

    fn set_voice(&self, voice: Voice) {
        let st = self.app.state::<AppState>();
        st.speaker.set_voice(voice);
        if let Ok(p) = st.cfg.update_prefs(|p| p.voice = voice) {
            let _ = self.app.emit("prefs", view(&st, &p));
        }
    }

    fn set_uncensored(&self, on: bool) -> bool {
        let st = self.app.state::<AppState>();
        if on && !st.llm.can_uncensor() {
            return false;
        }
        let Ok(p) = st.cfg.update_prefs(|p| p.uncensored = on) else {
            return false;
        };
        st.llm.set_uncensored(on);
        let _ = self.app.emit("prefs", view(&st, &p));
        true
    }
}

// ------------------------------------------------------------------ state

struct AppState {
    cfg: Arc<Config>,
    tools: Arc<Tools>,
    llm: Arc<Llm>,
    sudo: Arc<Sudo>,
    agent: Arc<tokio::sync::Mutex<Agent>>,
    speaker: Speaker,
    confirms: Arc<Confirmations>,
    task: Mutex<Option<JoinHandle<()>>>,
    recording: Mutex<Option<oneshot::Sender<()>>>,
    busy_voice: AtomicBool,
    speaking: Arc<AtomicBool>,
    wake_ready: AtomicBool,
    earcon: Option<PathBuf>,
    /// Soft single tone for follow-up windows (quieter than the wake chime).
    follow_earcon: Option<PathBuf>,
    /// The last exchange was spoken, so replies open a follow-up window.
    conversation: AtomicBool,
    /// A request said after a spoken answer ("yes, and text my wife…"), run after this turn.
    queued: Mutex<Option<String>>,
    /// The agent turn now running (0 when idle), so late narration is dropped.
    live_turn: AtomicU64,
    last_narration: Mutex<Option<std::time::Instant>>,
    /// The chosen microphone was missing and the user has been told.
    mic_missing: AtomicBool,
    /// Lines to speak once Darling is quiet: reminders, background agent results.
    announce: Mutex<VecDeque<String>>,
    /// Stops the running dictation (held Ctrl+Alt+Shift+Space; desktops only).
    #[cfg_attr(mobile, allow(dead_code))]
    dictating: Mutex<Option<oneshot::Sender<()>>>,
    /// Keys the last look through this computer found, until imported or looked for again.
    /// The values stay here; the HUD only ever gets them masked.
    seek: Mutex<Option<Vec<keyseek::Found>>>,
    /// The file on the HUD's media stage, which `open_shown` may hand to the default app.
    shown: Mutex<Option<std::path::PathBuf>>,
}

impl AppState {
    fn deny_all_pending(&self) {
        for (_, tx) in lock(&self.confirms.pending).drain() {
            let _ = tx.send(false);
        }
        for (_, tx) in lock(&self.confirms.questions).drain() {
            let _ = tx.send(None);
        }
    }

    fn cancel(&self) {
        if let Some(t) = lock(&self.task).take() {
            t.abort();
        }
        self.deny_all_pending();
        self.speaker.stop();
        lock(&self.queued).take();
    }

    /// The most recent authorization still waiting for an answer.
    fn pending_confirm(&self) -> Option<u64> {
        lock(&self.confirms.pending).keys().max().copied()
    }

    /// The most recent `ask_user` question still waiting for an answer.
    fn pending_question(&self) -> Option<u64> {
        lock(&self.confirms.questions).keys().max().copied()
    }

    fn answer_question(&self, id: u64, answer: Option<String>) {
        if let Some(tx) = lock(&self.confirms.questions).remove(&id) {
            let _ = tx.send(answer);
        }
    }

    /// Something is waiting on the user: an authorization or a question.
    fn awaiting_user(&self) -> bool {
        self.pending_confirm().is_some() || self.pending_question().is_some()
    }

    fn apply_speech_prefs(&self, p: &Prefs) {
        self.speaker.set_voice(p.voice);
        self.speaker.set_mode(if p.spoken {
            if self.cfg.tts_mode == TtsMode::Off {
                TtsMode::Cloud
            } else {
                self.cfg.tts_mode
            }
        } else {
            TtsMode::Off
        });
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[tauri::command]
fn ui_ready(app: AppHandle) {
    // The webview calls this only after the initial CSS and UI have painted.
    if !std::env::args().any(|arg| arg == jarvis_core::autostart::BACKGROUND_FLAG) {
        show_main(&app);
    }
}

#[cfg(desktop)]
fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            show_main(app);
        }
    }
}

/// Runs a request through the agent, streaming events to the HUD and, when `spoken`,
/// speaking the finished reply in one voice request (the free cloud-voice quota
/// allows roughly fifty requests a day, so per-sentence requests would burn it).
/// `by_voice` marks a spoken request: its reply opens a follow-up window so the user can
/// answer without the wake word. A typed request ends the conversation.
fn run_ask(app: &AppHandle, text: String, spoken: bool, by_voice: bool) {
    run_turn(app, text, spoken, by_voice, None);
}

/// Runs a request through the agent. `job` is the id of a scheduled job being carried out:
/// its report is kept on the job as well as in the conversation.
fn run_turn(app: &AppHandle, text: String, spoken: bool, by_voice: bool, job: Option<String>) {
    let st = app.state::<AppState>();
    st.cancel();
    st.conversation.store(by_voice, Ordering::SeqCst);
    let app2 = app.clone();
    let agent = st.agent.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let st = app2.state::<AppState>();
        let mut agent = agent.lock().await;
        let emit = |e: Event| {
            match &e {
                Event::Start { turn } => st.live_turn.store(*turn, Ordering::SeqCst),
                Event::Done { .. } | Event::Error { .. } => st.live_turn.store(0, Ordering::SeqCst),
                Event::Narrate { turn, text } if spoken => narrate(&app2, *turn, text.clone()),
                _ => {}
            }
            if let (Some(id), Event::Done { text, .. }) = (&job, &e) {
                st.tools.schedule.record_result(id, text);
            }
            if spoken {
                match &e {
                    Event::Done { text, .. } => st.speaker.say(text),
                    Event::Error { .. } => st
                        .speaker
                        .say("I can't reach my systems right now. The details are on screen."),
                    _ => {}
                }
            }
            let _ = app2.emit("agent", &e);
        };
        let mut next = Some(text);
        while let Some(request) = next.take() {
            agent.ask(&request, &emit).await;
            // "Yes, and text my wife…": the part after the answer runs as the next request.
            next = lock(&st.queued).take();
            if let Some(q) = &next {
                let _ = app2.emit("voice", json!({ "state": "heard", "text": q }));
            }
        }
        // Spoken replies open the follow-up window when the voice finishes (see the speaker
        // callback); with speech off there is no such moment, so open it now.
        if st.speaker.mode() == TtsMode::Off || !spoken {
            follow_up(&app2);
        }
    });
    *lock(&st.task) = Some(handle);
}

/// Says a progress phrase ("Listing files in Desktop") if the work is still going after a
/// beat: quick actions finish first and stay silent, long ones talk you through it. At most
/// one phrase every four seconds, and never over other speech.
fn narrate(app: &AppHandle, turn: u64, text: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let st = app.state::<AppState>();
        if st.live_turn.load(Ordering::SeqCst) != turn {
            return;
        }
        {
            let mut last = lock(&st.last_narration);
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
                return;
            }
            *last = Some(std::time::Instant::now());
        }
        st.speaker.narrate(&text);
    });
}

/// Proactive heads-ups: once a minute, check the machine, daily briefing, and long-running
/// background shell commands. Never talks over a reply or during quiet hours (unless urgent).
fn watch_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut watch = jarvis_core::watch::Watch::default();
        let mut proc_watch = jarvis_core::proactive::ProcWatcher::default();
        let data_dir = app.state::<AppState>().cfg.data_dir.clone();
        let mut pstate = jarvis_core::proactive::ProactiveState::load(&data_dir);
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        let mut ticks = 0u64;
        let mut cached_cal_events: Vec<jarvis_core::calendar::Event> = vec![];
        loop {
            tick.tick().await;
            ticks = ticks.wrapping_add(1);
            let st = app.state::<AppState>();
            if !st.cfg.prefs().proactive {
                continue;
            }
            let now = chrono::Local::now();
            let busy = st.live_turn.load(Ordering::SeqCst) != 0
                || st.speaker.busy()
                || st.busy_voice.load(Ordering::SeqCst);
            let spoken_pref = st.cfg.prefs().spoken;

            // Refresh today's calendar events every 5 minutes when configured and online.
            if (ticks == 1 || ticks.is_multiple_of(5))
                && !st.cfg.calendars.0.is_empty()
                && st.llm.is_online()
            {
                cached_cal_events =
                    jarvis_core::calendar::today_events(st.llm.http(), &st.cfg.calendars.0, now)
                        .await;
            }
            for alert in
                jarvis_core::proactive::upcoming_event_alerts(&cached_cal_events, now, &mut pstate)
            {
                let _ = app.emit("notice", &alert);
                if jarvis_core::proactive::allow_speech(now, false, busy, spoken_pref) {
                    st.speaker.say(&alert);
                }
            }

            // Once-per-day morning / first-return briefing when there is something notable.
            if pstate.briefing_due(now) {
                let reminders = st.tools.schedule.open();
                let agents_done = st.tools.agents.views();
                let title = st.cfg.prefs().title().to_string();
                let cal_summary = (!cached_cal_events.is_empty()).then(|| {
                    let n = cached_cal_events.len();
                    format!("{n} calendar event{} today", if n == 1 { "" } else { "s" })
                });
                if let Some(brief) = jarvis_core::proactive::build_briefing(
                    &title,
                    now,
                    &reminders,
                    cal_summary.as_deref(),
                    &agents_done,
                ) {
                    pstate.mark_briefing_sent(now);
                    let _ = app.emit("notice", &brief);
                    if jarvis_core::proactive::allow_speech(now, false, busy, spoken_pref) {
                        st.speaker.say(&brief);
                    }
                }
            }

            // Machine telemetry (battery, fast drain, full charge, disk 90/95%, RAM, CPU).
            let stats = sys::stats().await;
            for alert in watch.check(&stats, std::time::Instant::now()) {
                let urgent = alert.contains("Save your work") || alert.contains("Plug in soon");
                let _ = app.emit("notice", &alert);
                if jarvis_core::proactive::allow_speech(now, urgent, busy, spoken_pref) {
                    st.speaker.say(&alert);
                }
            }

            // Long-running background shell command completion heads-ups.
            let procs_list = st.tools.procs.list();
            for alert in proc_watch.check(&procs_list) {
                let _ = app.emit("notice", &alert);
                if jarvis_core::proactive::allow_speech(now, false, busy, spoken_pref) {
                    st.speaker.say(&alert);
                }
            }
        }
    });
}

/// Focus sessions: every 20 seconds while one runs, glance at the window in front; a drift
/// to a distraction gets one spoken nudge (only into silence), and the end of the block
/// is announced.
fn focus_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(jarvis_core::focus::CHECK_SECS));
        loop {
            tick.tick().await;
            let st = app.state::<AppState>();
            if lock(&st.tools.focus).is_none() {
                continue;
            }
            let front = sys::active_window().await.1;
            let check = {
                let mut focus = lock(&st.tools.focus);
                let Some(f) = focus.as_mut() else { continue };
                let c = f.check(&front, chrono::Local::now());
                if matches!(c, jarvis_core::focus::Check::Done(_)) {
                    focus.take();
                }
                c
            };
            let line = match check {
                jarvis_core::focus::Check::Fine => continue,
                jarvis_core::focus::Check::Nudge(t) | jarvis_core::focus::Check::Done(t) => t,
            };
            let _ = app.emit("notice", &line);
            let quiet = st.live_turn.load(Ordering::SeqCst) != 0
                || st.speaker.busy()
                || st.busy_voice.load(Ordering::SeqCst);
            if !quiet && st.cfg.prefs().spoken {
                st.speaker.say(&line);
            }
        }
    });
}

/// Fires what's due every 15 seconds. Reminders and commitments are announced (notice,
/// desktop notification, and spoken once Darling isn't talking or working). A job waits
/// until Darling is idle, then runs as a turn in the conversation, so its result is part
/// of what Darling remembers (Hermes #5712). Anything missed while Darling was closed
/// fires once at startup.
fn schedule_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(15));
        let mut jobs: VecDeque<jarvis_core::schedule::Item> = VecDeque::new();
        let mut last_clear = std::time::Instant::now();
        loop {
            tick.tick().await;
            let st = app.state::<AppState>();
            let now = chrono::Local::now();
            for item in st.tools.schedule.take_due(now) {
                let _ = app.emit(
                    "timer",
                    json!({ "id": item.id, "label": item.text, "seconds": 0, "state": "fired" }),
                );
                if item.kind == jarvis_core::schedule::Kind::Job {
                    jobs.push_back(item);
                    continue;
                }
                let late = item.due_at().is_some_and(|d| (now - d).num_minutes() >= 2);
                let line = format!(
                    "{}{}: {}",
                    if late { "Missed reminder" } else { "Reminder" },
                    item.due_at()
                        .filter(|_| late)
                        .map(|d| format!(" from {}", d.format("%a %H:%M")))
                        .unwrap_or_default(),
                    item.text
                );
                let _ = app.emit("notice", &line);
                notify_desktop("Darling reminder", &item.text).await;
                let name = st.cfg.prefs().title().to_string();
                let who = if name == "the user" {
                    String::new()
                } else {
                    format!("{name}, ")
                };
                lock(&st.announce).push_back(format!("{who}a reminder: {}.", item.text));
            }
            let idle = st.live_turn.load(Ordering::SeqCst) == 0
                && !st.speaker.busy()
                && !st.busy_voice.load(Ordering::SeqCst)
                && !st.awaiting_user()
                && lock(&st.task)
                    .as_ref()
                    .is_none_or(|t| t.inner().is_finished());
            if idle {
                let next = lock(&st.announce).pop_front();
                if let Some(line) = next {
                    if st.cfg.prefs().spoken {
                        st.speaker.say(&line);
                    }
                } else if let Some(job) = jobs.pop_front() {
                    let text = format!(
                        "[Scheduled job {}, set up by the user earlier; do it now and report the result in a sentence or two]\n{}",
                        job.id, job.text
                    );
                    let _ = app.emit(
                        "voice",
                        json!({ "state": "heard", "text": format!("Scheduled job: {}", job.text.chars().take(80).collect::<String>()) }),
                    );
                    let spoken = st.cfg.prefs().spoken;
                    run_turn(&app, text, spoken, false, Some(job.id.clone()));
                }
            }
            if last_clear.elapsed() > Duration::from_secs(6 * 3600) {
                last_clear = std::time::Instant::now();
                st.tools.schedule.clear_finished(now);
            }
        }
    });
}

async fn notify_desktop(title: &str, body: &str) {
    #[cfg(windows)]
    {
        jarvis_core::win::notify(title, body).await;
    }
    #[cfg(target_os = "macos")]
    {
        jarvis_core::mac::notify(title, body).await;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = sys::run(
            "notify-send",
            &["-a", "Darling", "-u", "critical", title, body],
            sys::SHORT,
        )
        .await;
    }
}

/// Is the internet there? A TCP connect to two well-known anycast resolvers, every 20 s.
async fn internet_reachable() -> bool {
    for addr in ["1.1.1.1:443", "8.8.8.8:53"] {
        if tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(addr))
            .await
            .is_ok_and(|r| r.is_ok())
        {
            return true;
        }
    }
    false
}

/// Tracks connectivity: offline, the brain goes straight to a local model (when there is
/// one) and the HUD says Offline; back online, everything returns to normal.
fn connectivity_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(20));
        let mut last: Option<bool> = None;
        let mut offline_since: Option<std::time::Instant> = None;
        loop {
            tick.tick().await;
            let online = internet_reachable().await;
            if last == Some(online) {
                continue;
            }
            let was_offline = last == Some(false);
            last = Some(online);
            let st = app.state::<AppState>();
            st.llm.set_online(online);
            let _ = app.emit(
                "connectivity",
                json!({ "online": online, "local": st.llm.has_local() }),
            );
            if !online {
                offline_since = Some(std::time::Instant::now());
                let msg = if st.llm.has_local() {
                    "Offline. Thinking with your local model until the internet is back."
                } else {
                    "Offline. Add a local model in Settings > AI Providers to keep working without internet."
                };
                let _ = app.emit("notice", msg);
            } else if was_offline
                && offline_since
                    .take()
                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(120))
            {
                let msg = "Back online. Cloud models are ready again.";
                let _ = app.emit("notice", msg);
            } else {
                offline_since = None;
            }
        }
    });
}

/// On a phone there is no other app's control to ring.
#[cfg(mobile)]
fn show_highlight(_app: &AppHandle, _rect: [i64; 4], _label: &str, _duration_ms: u64) {}

/// The transparent, click-through ring around the control Darling is about to use
/// (or is pointing out with `ui guide`). Created on first use and hidden again after
/// `duration_ms` unless a newer highlight superseded it.
#[cfg(desktop)]
fn show_highlight(app: &AppHandle, rect: [i64; 4], label: &str, duration_ms: u64) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
    static HIGHLIGHT_GEN: AtomicU64 = AtomicU64::new(0);
    const PAD: i64 = 6;
    let token = HIGHLIGHT_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let hold_ms = duration_ms.clamp(200, 10_000);
    let w = match app.get_webview_window("overlay") {
        Some(w) => w,
        None => {
            match WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
                .title("Darling highlight")
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .resizable(false)
                .shadow(false)
                .content_protected(true)
                .visible(false)
                .build()
            {
                Ok(w) => w,
                Err(e) => {
                    tracing::warn!("highlight window: {e}");
                    return;
                }
            }
        }
    };
    let (x, y) = (rect[0] - PAD, rect[1] - PAD);
    let (width, height) = ((rect[2] + 2 * PAD).max(36), (rect[3] + 2 * PAD).max(36));
    let _ = w.set_ignore_cursor_events(true);
    let _ = w.set_position(PhysicalPosition::new(x as i32, y as i32));
    let _ = w.set_size(PhysicalSize::new(width as u32, height as u32));
    let text =
        serde_json::to_string(&label.chars().take(60).collect::<String>()).unwrap_or_default();
    let _ = w.eval(format!(
        "document.getElementById('label').textContent = {text}; document.querySelector('.ring').style.animation='none'; void document.body.offsetWidth; document.querySelector('.ring').style.animation='';"
    ));
    let _ = w.show();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(hold_ms)).await;
        if HIGHLIGHT_GEN.load(Ordering::Relaxed) == token {
            let _ = w.hide();
        }
    });
}

const UPDATE_INITIAL_DELAY: Duration = Duration::from_secs(15);
const UPDATE_INTERVAL: Duration = Duration::from_secs(5 * 3600);
const UPDATER_MANIFEST_URL: &str =
    "https://github.com/kingjethro999/darling/releases/latest/download/latest.json";

/// Compile-time Tauri updater public key (ignoring `#` comment lines and whitespace).
#[cfg(desktop)]
fn updater_pubkey() -> Option<&'static str> {
    let raw = include_str!("../packaging/updater.pubkey");
    let cleaned: String = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("");
    if cleaned.is_empty() {
        None
    } else {
        Some(Box::leak(cleaned.into_boxed_str()))
    }
}

/// Waits briefly for active speech or agent work to settle before restarting.
async fn wait_until_idle(app: &AppHandle, max_wait: Duration) {
    let start = std::time::Instant::now();
    loop {
        let st = app.state::<AppState>();
        let busy = st.live_turn.load(Ordering::SeqCst) != 0
            || st.busy_voice.load(Ordering::SeqCst)
            || st.speaker.busy();
        if !busy || start.elapsed() >= max_wait {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Closes child processes cleanly, leaves a beat for the restart toast, and reopens Darling.
async fn force_restart(app: &AppHandle) {
    if let Some(st) = app.try_state::<AppState>() {
        st.tools.procs.kill_all();
    }
    tokio::time::sleep(Duration::from_millis(1200)).await;
    app.request_restart();
}

#[cfg(target_os = "linux")]
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Attempts a signed `tauri-plugin-updater` update when a public key is bundled.
/// Returns `Ok(Some(msg))` when handled, `Ok(None)` to fall back to GitHub Releases.
#[cfg(desktop)]
async fn try_signed_update(
    app: &AppHandle,
    kind: &jarvis_core::update::InstallKind,
) -> Result<Option<String>, String> {
    use jarvis_core::update::InstallKind;
    use tauri_plugin_updater::UpdaterExt;

    if !matches!(
        kind,
        InstallKind::AppImage(_) | InstallKind::WindowsNsis | InstallKind::MacOs
    ) {
        return Ok(None);
    }
    let Some(pubkey) = updater_pubkey() else {
        return Ok(None);
    };
    let endpoint = tauri::Url::parse(UPDATER_MANIFEST_URL).map_err(|e| e.to_string())?;
    let updater = app
        .updater_builder()
        .pubkey(pubkey)
        .endpoints(vec![endpoint])
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(Some("Darling is up to date.".into()));
    };
    let ver = update.version.clone();
    let msg = format!("Downloading Darling v{ver}…");
    let _ = app.emit("notice", &msg);
    notify_desktop("Darling update", &msg).await;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    wait_until_idle(app, Duration::from_secs(90)).await;
    let done = format!("Darling v{ver} installed. Restarting…");
    let _ = app.emit("notice", &done);
    notify_desktop("Darling update", &done).await;
    force_restart(app).await;
    Ok(Some(done))
}

#[cfg(mobile)]
async fn try_signed_update(
    _app: &AppHandle,
    _kind: &jarvis_core::update::InstallKind,
) -> Result<Option<String>, String> {
    Ok(None)
}

/// Checks for an update, installs it automatically when supported, and restarts Darling.
/// When `manual` is false (background 5-hour loop), suppresses duplicate manual-action notices.
async fn run_update_check(
    app: &AppHandle,
    manual: bool,
    last_notified: &mut Option<String>,
) -> Result<String, String> {
    use jarvis_core::update::{self, InstallKind};

    let st = app.state::<AppState>();
    if !manual {
        if !st.cfg.prefs().auto_update {
            return Ok("Automatic updates are turned off.".into());
        }
        if std::env::var("DARLING_DISABLE_AUTO_UPDATE")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        {
            return Ok("Automatic updates are disabled by environment.".into());
        }
        if cfg!(debug_assertions) {
            return Ok("Skipping automatic update install in debug build.".into());
        }
    }
    if !st.llm.is_online() {
        return Ok("Offline — cannot check for updates right now.".into());
    }

    let kind = update::detect_install_kind();
    if !cfg!(debug_assertions)
        && let Some(msg) = try_signed_update(app, &kind).await?
    {
        return Ok(msg);
    }

    let Some(release) = update::newer_release(st.llm.http()).await else {
        return Ok("Darling is up to date.".into());
    };
    let tag = release.tag.clone();

    if cfg!(debug_assertions) {
        let msg = format!("Darling {tag} is available (debug build — not installing).");
        if manual {
            let _ = app.emit("notice", &msg);
        }
        return Ok(msg);
    }

    let notify_once = |msg: String, last: &mut Option<String>| {
        if manual || last.as_deref() != Some(tag.as_str()) {
            let _ = app.emit("notice", &msg);
            *last = Some(tag.clone());
        }
        msg
    };

    if matches!(kind, InstallKind::Snap) {
        return Ok(notify_once(
            format!(
                "Darling {tag} is out. Snap updates automatically in the background (or run: sudo snap refresh darling)."
            ),
            last_notified,
        ));
    }

    let Some(asset) = update::pick_asset(&release.assets, &kind, std::env::consts::ARCH).cloned()
    else {
        return Ok(notify_once(
            format!("Darling {tag} is out. Download it from {}.", release.url),
            last_notified,
        ));
    };

    match kind {
        InstallKind::AppImage(target_path) => {
            let _ = app.emit("notice", format!("Downloading Darling {tag}…"));
            let downloaded = update::download_verified(st.llm.http(), &release, &asset)
                .await
                .map_err(|e| e.to_string())?;
            let sibling = target_path.with_extension("AppImage.new");
            let bytes = std::fs::read(&downloaded).map_err(|e| e.to_string())?;
            let _ = downloaded.parent().map(std::fs::remove_dir_all);
            std::fs::write(&sibling, &bytes).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
            std::fs::rename(&sibling, &target_path).map_err(|e| e.to_string())?;
            wait_until_idle(app, Duration::from_secs(90)).await;
            let done = format!("Darling {tag} installed. Restarting…");
            let _ = app.emit("notice", &done);
            notify_desktop("Darling update", &done).await;
            force_restart(app).await;
            Ok(done)
        }
        #[cfg(target_os = "linux")]
        InstallKind::Deb => {
            if !st.sudo.unlocked() {
                return Ok(notify_once(
                    format!(
                        "Darling {tag} is out. Unlock Admin for automatic updates, or run: sudo apt update && sudo apt upgrade"
                    ),
                    last_notified,
                ));
            }
            let _ = app.emit("notice", format!("Downloading Darling {tag}…"));
            let downloaded = update::download_verified(st.llm.http(), &release, &asset)
                .await
                .map_err(|e| e.to_string())?;
            let cmd_str = format!(
                "DEBIAN_FRONTEND=noninteractive sudo apt-get install -y --allow-downgrades {}",
                shell_quote(&downloaded.to_string_lossy())
            );
            let mut cmd = st
                .sudo
                .command(&cmd_str)
                .ok_or_else(|| "Admin access locked.".to_string())?;
            let out = cmd.output().await.map_err(|e| e.to_string())?;
            let _ = downloaded.parent().map(std::fs::remove_dir_all);
            if !out.status.success() {
                return Err(format!(
                    "Could not install {tag}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            wait_until_idle(app, Duration::from_secs(90)).await;
            let done = format!("Darling {tag} installed. Restarting…");
            let _ = app.emit("notice", &done);
            notify_desktop("Darling update", &done).await;
            force_restart(app).await;
            Ok(done)
        }
        #[cfg(target_os = "linux")]
        InstallKind::Rpm => {
            if !st.sudo.unlocked() {
                return Ok(notify_once(
                    format!(
                        "Darling {tag} is out. Unlock Admin for automatic updates, or download the RPM from {}.",
                        release.url
                    ),
                    last_notified,
                ));
            }
            let _ = app.emit("notice", format!("Downloading Darling {tag}…"));
            let downloaded = update::download_verified(st.llm.http(), &release, &asset)
                .await
                .map_err(|e| e.to_string())?;
            let path_q = shell_quote(&downloaded.to_string_lossy());
            let cmd_str = format!(
                "if command -v dnf >/dev/null 2>&1; then sudo dnf install -y {path_q}; else sudo rpm -Uvh --replacepkgs {path_q}; fi"
            );
            let mut cmd = st
                .sudo
                .command(&cmd_str)
                .ok_or_else(|| "Admin access locked.".to_string())?;
            let out = cmd.output().await.map_err(|e| e.to_string())?;
            let _ = downloaded.parent().map(std::fs::remove_dir_all);
            if !out.status.success() {
                return Err(format!(
                    "Could not install {tag}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            wait_until_idle(app, Duration::from_secs(90)).await;
            let done = format!("Darling {tag} installed. Restarting…");
            let _ = app.emit("notice", &done);
            notify_desktop("Darling update", &done).await;
            force_restart(app).await;
            Ok(done)
        }
        #[cfg(windows)]
        InstallKind::WindowsNsis => {
            let _ = app.emit("notice", format!("Downloading Darling {tag}…"));
            let downloaded = update::download_verified(st.llm.http(), &release, &asset)
                .await
                .map_err(|e| e.to_string())?;
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            wait_until_idle(app, Duration::from_secs(90)).await;
            let done = format!("Installing Darling {tag} and restarting…");
            let _ = app.emit("notice", &done);
            notify_desktop("Darling update", &done).await;
            let setup_s = downloaded.to_string_lossy().replace('\'', "''");
            let exe_s = exe.to_string_lossy().replace('\'', "''");
            let script = format!(
                "Start-Sleep -Seconds 2; \
                 Start-Process -FilePath '{setup_s}' -ArgumentList '/S' -Wait; \
                 Remove-Item -Path '{setup_s}' -Force -ErrorAction SilentlyContinue; \
                 Start-Process -FilePath '{exe_s}'"
            );
            std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &script,
                ])
                .spawn()
                .map_err(|e| e.to_string())?;
            st.tools.procs.kill_all();
            tokio::time::sleep(Duration::from_millis(800)).await;
            app.exit(0);
            Ok(done)
        }
        _ => Ok(notify_once(
            format!("Darling {tag} is out. Download it from {}.", release.url),
            last_notified,
        )),
    }
}

/// Checks for updates shortly after launch and every 5 hours while Darling is active.
fn update_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UPDATE_INITIAL_DELAY).await;
        let mut last_notified: Option<String> = None;
        loop {
            if let Err(e) = run_update_check(&app, false, &mut last_notified).await {
                tracing::warn!("auto-update check failed: {e}");
            }
            tokio::time::sleep(UPDATE_INTERVAL).await;
        }
    });
}

/// Housekeeping that should never run mid-conversation: once an hour, the skill curator
/// (weekly, archive-only; see `Skills::maybe_curate`) and the weekly memory tidy.
fn maintenance_loop(app: AppHandle, tools: Arc<Tools>) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60 * 60));
        loop {
            tick.tick().await;
            let skills = tools.skills.clone();
            let archived = tokio::task::spawn_blocking(move || skills.maybe_curate())
                .await
                .unwrap_or_default();
            if !archived.is_empty() {
                let _ = app.emit(
                    "notice",
                    format!(
                        "Archived {} unused skill{}: {}",
                        archived.len(),
                        if archived.len() == 1 { "" } else { "s" },
                        archived.join(", ")
                    ),
                );
            }
            // The weekly memory tidy, only between conversations.
            let st = app.state::<AppState>();
            if st.cfg.prefs().learning && st.live_turn.load(Ordering::SeqCst) == 0 {
                let (llm, tools) = (st.llm.clone(), tools.clone());
                if let Some(line) = jarvis_core::learn::maybe_consolidate(llm, tools).await {
                    let _ = app.emit("notice", format!("Tidied memory: {line}"));
                }
            }
        }
    });
}

/// Opens a short listening window after Darling replies in a voice conversation, so the user
/// can answer or continue without saying "Hey Darling" again.
fn follow_up(app: &AppHandle) {
    let st = app.state::<AppState>();
    let waiting = st.awaiting_user();
    // Narration mid-task also ends in silence; only a finished turn (or a question waiting
    // for an answer) gives the user the floor.
    if st.live_turn.load(Ordering::SeqCst) != 0 && !waiting {
        return;
    }
    if !st.cfg.prefs().follow_up || !(st.conversation.load(Ordering::SeqCst) || waiting) {
        return;
    }
    if st.busy_voice.swap(true, Ordering::SeqCst) {
        return;
    }
    play(&st.follow_earcon, 0.35);
    spawn_voice_session(
        app.clone(),
        None,
        Vad::follow_up(6.0),
        vec![],
        Source::FollowUp,
    );
}

// ------------------------------------------------------------------ prefs view

#[derive(Serialize, Clone)]
struct PrefsView {
    name: String,
    voice: Voice,
    wake_word: bool,
    wake_sensitivity: WakeSensitivity,
    autopilot: bool,
    follow_up: bool,
    duck_audio: bool,
    spoken: bool,
    onboarded: bool,
    learning: bool,
    proactive: bool,
    admin: bool,
    wake_ready: bool,
    voice_input: bool,
    providers: Vec<String>,
    /// The internet is reachable (cloud providers can answer).
    online: bool,
    /// The local model in use, when one is set up ("qwen3:8b").
    local_model: Option<String>,
    mic: String,
    language: String,
    /// Names and terms speech-to-text should spell right.
    vocabulary: Vec<String>,
    start_at_login: bool,
    /// The user's own words on how Darling should be (SOUL.md).
    persona: String,
    /// Uncensored mode is chosen, and in effect when `can_uncensor`.
    uncensored: bool,
    /// At least one uncensored provider is available, so Uncensored mode can work.
    can_uncensor: bool,
    /// Human-readable uncensored providers in order (e.g. Venice, NoTrack, APIsFreeLLM (free)).
    uncensored_providers: Vec<String>,
    panels: jarvis_core::config::Panels,
    theme: jarvis_core::config::ThemePref,
    season: jarvis_core::config::Season,
    auto_update: bool,
}

fn view(st: &AppState, p: &Prefs) -> PrefsView {
    PrefsView {
        name: p.name.clone(),
        voice: p.voice,
        wake_word: p.wake_word,
        wake_sensitivity: p.wake_sensitivity,
        autopilot: p.autopilot,
        follow_up: p.follow_up,
        duck_audio: p.duck_audio,
        spoken: p.spoken,
        onboarded: p.onboarded,
        learning: p.learning,
        proactive: p.proactive,
        admin: st.sudo.unlocked(),
        wake_ready: st.wake_ready.load(Ordering::SeqCst),
        voice_input: !st.cfg.stt.is_empty(),
        providers: st
            .cfg
            .providers
            .iter()
            .map(|p| p.name.to_string())
            .collect(),
        online: st.llm.is_online(),
        local_model: st
            .cfg
            .providers
            .iter()
            .find(|p| p.local)
            .map(|p| p.model.clone()),
        mic: p.mic.clone(),
        language: p.language.clone(),
        vocabulary: p.vocabulary.clone(),
        start_at_login: p.start_at_login,
        persona: jarvis_core::agent::persona(&st.cfg.prefs_path),
        uncensored: p.uncensored,
        can_uncensor: st.llm.can_uncensor(),
        uncensored_providers: st.llm.uncensored_labels(),
        panels: p.panels,
        theme: p.theme,
        season: jarvis_core::config::current_season(p.theme),
        auto_update: p.auto_update,
    }
}

#[derive(Deserialize, Default)]
struct PrefsPatch {
    name: Option<String>,
    voice: Option<Voice>,
    wake_word: Option<bool>,
    wake_sensitivity: Option<WakeSensitivity>,
    autopilot: Option<bool>,
    follow_up: Option<bool>,
    duck_audio: Option<bool>,
    spoken: Option<bool>,
    onboarded: Option<bool>,
    learning: Option<bool>,
    proactive: Option<bool>,
    mic: Option<String>,
    language: Option<String>,
    /// The Settings field as typed: names and terms, comma separated.
    vocabulary: Option<String>,
    start_at_login: Option<bool>,
    persona: Option<String>,
    uncensored: Option<bool>,
    panels: Option<jarvis_core::config::Panels>,
    theme: Option<jarvis_core::config::ThemePref>,
    auto_update: Option<bool>,
}

// ------------------------------------------------------------------ commands

#[tauri::command]
fn ask(app: AppHandle, text: String, spoken: bool) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Empty request".into());
    }
    run_ask(&app, text, spoken, false);
    Ok(())
}

#[tauri::command]
fn cancel(app: AppHandle) {
    app.state::<AppState>().cancel();
    let _ = app.emit("agent", json!({ "kind": "cancelled" }));
}

/// The HUD's answer to an `ask_user` question: a choice or typed words; `None` skips it.
#[tauri::command]
fn answer_question(state: tauri::State<'_, AppState>, id: u64, answer: Option<String>) {
    state.answer_question(id, answer);
}

#[tauri::command]
fn confirm_reply(state: tauri::State<'_, AppState>, id: u64, approved: bool) {
    if let Some(tx) = lock(&state.confirms.pending).remove(&id) {
        let _ = tx.send(approved);
    }
}

#[tauri::command]
async fn stats() -> sys::Stats {
    sys::stats().await
}

#[tauri::command]
async fn set_volume(percent: u32) -> Result<sys::Volume, String> {
    sys::set_volume(percent).await
}

#[tauri::command]
async fn set_brightness(percent: u32) -> Result<u32, String> {
    sys::set_brightness(percent).await
}

#[tauri::command]
async fn reset_conversation(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.cancel();
    state.agent.lock().await.reset();
    Ok(())
}

#[tauri::command]
fn get_prefs(state: tauri::State<'_, AppState>) -> PrefsView {
    view(&state, &state.cfg.prefs())
}

#[tauri::command]
fn get_memory(state: tauri::State<'_, AppState>) -> serde_json::Value {
    let memory = &state.tools.memory;
    json!({
        "user": memory.entries(Target::User),
        "memory": memory.entries(Target::Memory),
        "shared_user": memory.shared_entries(Target::User),
        "shared_memory": memory.shared_entries(Target::Memory),
    })
}

#[tauri::command]
fn update_memory(
    state: tauri::State<'_, AppState>,
    target: String,
    action: String,
    text: String,
    old_text: String,
) -> serde_json::Value {
    let Some(target) = Target::parse(&target) else {
        return json!({"ok": false, "error": "target must be user or memory"});
    };
    state.tools.memory.apply(&action, target, &text, &old_text)
}

#[tauri::command]
fn save_prefs(app: AppHandle, patch: PrefsPatch) -> Result<PrefsView, String> {
    let st = app.state::<AppState>();
    st.cfg
        .update_prefs(|p| {
            if let Some(n) = patch.name {
                p.name = n.trim().chars().take(40).collect();
            }
            if let Some(v) = patch.voice {
                p.voice = v;
            }
            if let Some(w) = patch.wake_word {
                p.wake_word = w;
            }
            if let Some(w) = patch.wake_sensitivity {
                p.wake_sensitivity = w;
            }
            if let Some(a) = patch.autopilot {
                p.autopilot = a;
            }
            if let Some(f) = patch.follow_up {
                p.follow_up = f;
            }
            if let Some(d) = patch.duck_audio {
                p.duck_audio = d;
            }
            if let Some(s) = patch.spoken {
                p.spoken = s;
            }
            if let Some(o) = patch.onboarded {
                p.onboarded = o;
            }
            if let Some(l) = patch.learning {
                p.learning = l;
            }
            if let Some(x) = patch.proactive {
                p.proactive = x;
            }
            if let Some(u) = patch.uncensored {
                p.uncensored = u;
            }
            if let Some(x) = patch.panels {
                p.panels = x;
            }
            if let Some(t) = patch.theme {
                p.theme = t;
            }
            if let Some(u) = patch.auto_update {
                p.auto_update = u;
            }
            if let Some(m) = patch.mic {
                p.mic = m.trim().chars().take(200).collect();
            }
            if let Some(v) = &patch.vocabulary {
                p.vocabulary = jarvis_core::config::parse_vocabulary(v);
            }
            if let Some(l) = patch.language {
                let l = l.trim().to_lowercase();
                // Whisper takes ISO 639-1 codes; anything else means "detect".
                p.language = if l.len() == 2 && l.chars().all(|c| c.is_ascii_lowercase()) {
                    l
                } else {
                    String::new()
                };
            }
        })
        .map_err(|e| format!("Could not save preferences: {e}"))?;
    if let Some(u) = patch.uncensored {
        st.llm.set_uncensored(u);
    }
    if patch.theme.is_some() {
        apply_season_icon(
            &app,
            jarvis_core::config::current_season(st.cfg.prefs().theme),
        );
    }
    if let Some(text) = &patch.persona {
        jarvis_core::agent::save_persona(&st.cfg.prefs_path, text)
            .map_err(|e| format!("Couldn't save how I should be: {e}"))?;
    }
    if let Some(on) = patch.start_at_login {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let result = jarvis_core::autostart::set(on, &exe);
        let p = st
            .cfg
            .update_prefs(|p| p.start_at_login = jarvis_core::autostart::is_on(&exe))
            .map_err(|e| format!("Could not save preferences: {e}"))?;
        if let Err(e) = result {
            let _ = app.emit("prefs", view(&st, &p));
            return Err(format!("Couldn't change starting at login: {e}"));
        }
    }
    let p = st.cfg.prefs().clone();
    st.apply_speech_prefs(&p);
    let v = view(&st, &p);
    let _ = app.emit("prefs", &v);
    Ok(v)
}

#[tauri::command]
fn preview_voice(state: tauri::State<'_, AppState>, voice: Voice) {
    state.speaker.stop();
    let prev = state.speaker.mode();
    state.speaker.set_voice(voice);
    if prev == TtsMode::Off {
        state.speaker.set_mode(state.cfg.tts_mode);
    }
    state
        .speaker
        .say("Hi, I'm Darling. This is how I'll sound.");
}

#[tauri::command]
async fn unlock_admin(app: AppHandle, password: String) -> Result<PrefsView, String> {
    let st = app.state::<AppState>();
    st.sudo.unlock(password).await.map_err(|e| e.to_string())?;
    let v = view(&st, &st.cfg.prefs());
    let _ = app.emit("prefs", &v);
    Ok(v)
}

/// Looks for the user's API keys on this computer and checks each with its provider where
/// that's free. The HUD gets names, places, masked tails and lengths, never the keys.
#[tauri::command]
async fn seek_keys(app: AppHandle) -> Result<serde_json::Value, String> {
    let st = app.state::<AppState>();
    let (scan, status, picks) = keyseek::seek(st.llm.http(), project_dir().as_deref()).await;
    let keys: Vec<serde_json::Value> = scan
        .found
        .iter()
        .zip(&status)
        .map(|(f, s)| {
            let mut v = serde_json::to_value(f).unwrap_or_default();
            v["status"] = json!(s);
            v["pick"] = json!(picks.contains(&f.id));
            v
        })
        .collect();
    *lock(&st.seek) = Some(scan.found);
    Ok(json!({ "files": scan.files, "keys": keys }))
}

/// Opens the file on the media stage in the user's default app (a format Darling's player
/// can't play). Only that file: the HUD names no path.
#[tauri::command]
async fn open_shown(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let path = lock(&state.shown)
        .clone()
        .ok_or("Nothing is on the stage.")?;
    let out = jarvis_core::sys::open(&path.to_string_lossy()).await;
    if out.ok {
        Ok(())
    } else {
        Err(format!("Couldn't open it: {}", out.stderr.trim()))
    }
}

#[tauri::command]
fn media_closed(state: tauri::State<'_, AppState>) {
    *lock(&state.shown) = None;
}

/// Saves the found keys the user ticked (by id) to Darling's key file.
#[tauri::command]
fn import_keys(state: tauri::State<'_, AppState>, ids: Vec<usize>) -> Result<Vec<String>, String> {
    let mut seek = lock(&state.seek);
    let found = seek.as_ref().ok_or("Look for keys again first.")?;
    let names = keyseek::import(found, &ids).map_err(|e| e.to_string())?;
    *seek = None;
    Ok(names.into_iter().map(String::from).collect())
}

#[tauri::command]
fn lock_admin(app: AppHandle) -> PrefsView {
    let st = app.state::<AppState>();
    st.sudo.lock();
    let v = view(&st, &st.cfg.prefs());
    let _ = app.emit("prefs", &v);
    v
}

/// Provider keys: what each is for, where to get it, whether it is set (masked).
#[tauri::command]
fn keys_status(state: tauri::State<'_, AppState>) -> Vec<keys::KeyStatus> {
    keys::status(&std::collections::HashMap::new())
        .into_iter()
        .map(|mut k| {
            if let Some(loaded) = state.cfg.keys.iter().find(|s| s.spec.env == k.spec.env) {
                k.set = loaded.set;
                k.hint = loaded.hint.clone();
            }
            k
        })
        .collect()
}

/// Verifies a key with its provider (free endpoints only) and saves it to the user's key file.
/// Returns whether the provider confirmed it. Takes effect after a restart.
#[tauri::command]
async fn save_key(
    state: tauri::State<'_, AppState>,
    env: String,
    value: String,
) -> Result<bool, String> {
    let verified = keys::verify(state.llm.http(), &env, &value)
        .await
        .map_err(|e| e.to_string())?;
    keys::save(&env, Some(&value)).map_err(|e| e.to_string())?;
    Ok(verified)
}

#[tauri::command]
fn remove_key(env: String) -> Result<(), String> {
    keys::save(&env, None).map_err(|e| e.to_string())
}

/// Local model servers running on this computer, with their models.
#[tauri::command]
async fn local_servers(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<keys::LocalServer>, String> {
    Ok(keys::local_servers(state.llm.http()).await)
}

#[derive(Deserialize)]
struct LocalModel {
    base: String,
    model: String,
    api_key: Option<String>,
    vision: Option<String>,
    context: Option<u32>,
    #[serde(default)]
    prefer: bool,
}

/// Saves the local model after checking the server answers with that model listed.
#[tauri::command]
async fn save_local_model(
    state: tauri::State<'_, AppState>,
    local: LocalModel,
) -> Result<bool, String> {
    let base = local.base.trim().trim_end_matches('/').to_string();
    let mut req = state
        .llm
        .http()
        .get(format!("{base}/models"))
        .timeout(Duration::from_secs(5));
    if let Some(k) = local.api_key.as_deref().filter(|k| !k.trim().is_empty()) {
        req = req.bearer_auth(k.trim());
    }
    let listed = match req.send().await {
        Ok(r) if r.status().is_success() => {
            let body: serde_json::Value = r.json().await.unwrap_or_default();
            Some(keys::parse_models(&body))
        }
        Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
            return Err("The server refused the key.".into());
        }
        _ => None,
    };
    if let Some(models) = &listed
        && !models.is_empty()
        && !models.iter().any(|m| m == local.model.trim())
    {
        return Err(format!(
            "That server doesn't list {}. It has: {}.",
            local.model.trim(),
            models.join(", ")
        ));
    }
    keys::save_local(
        &base,
        &local.model,
        local.api_key.as_deref(),
        local.vision.as_deref(),
        local.context,
        local.prefer,
    )
    .map_err(|e| e.to_string())?;
    Ok(listed.is_some())
}

#[tauri::command]
fn remove_local_model() -> Result<(), String> {
    keys::remove_local().map_err(|e| e.to_string())
}

/// Opens a provider's free-key page in the default browser. Only catalog URLs, never arbitrary ones.
#[tauri::command]
fn open_key_page(env: String) -> Result<(), String> {
    open_link(keys::spec(&env).ok_or("Unknown key.")?.url)
}

/// Saves the redacted diagnostics report and opens a pre-filled GitHub issue to attach it to.
#[tauri::command]
async fn report_problem(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let path = save_diagnostics(state).await?;
    let file = std::path::Path::new(&path)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    open_link(&jarvis_core::diag::issue_url(&file))?;
    Ok(path)
}

/// Opens a web address in the default browser.
fn open_link(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|mut child| {
            // Reap the launcher so it doesn't linger as a zombie.
            std::thread::spawn(move || child.wait());
        })
        .map_err(|e| format!("Couldn't open the browser: {e}"))
}

/// Restarts Darling so newly saved keys load.
#[tauri::command]
fn restart_app(app: AppHandle) {
    app.request_restart();
}

/// Triggers an immediate update check (and automatic install + restart when supported).
#[tauri::command]
async fn check_for_updates(app: AppHandle) -> Result<String, String> {
    let mut last = None;
    run_update_check(&app, true, &mut last).await
}

#[tauri::command]
fn voice_start(app: AppHandle) {
    start_listening(&app);
}

#[tauri::command]
fn voice_stop(state: tauri::State<'_, AppState>) {
    if let Some(tx) = lock(&state.recording).take() {
        let _ = tx.send(());
    }
}

// ------------------------------------------------------------------ voice

fn play(sound: &Option<PathBuf>, volume: f32) {
    #[cfg(windows)]
    if let Some(path) = sound {
        let _ = std::process::Command::new("ffplay")
            .args(["-nodisp", "-autoexit", "-loglevel", "quiet", "-volume"])
            .arg(((volume * 100.0) as u32).min(100).to_string())
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        return;
    }
    // macOS: afplay ships with the system.
    #[cfg(target_os = "macos")]
    if let Some(path) = sound {
        let _ = std::process::Command::new("afplay")
            .args(["-v", &volume.clamp(0.0, 1.0).to_string()])
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        return;
    }
    if let Some(path) = sound {
        let _ = std::process::Command::new("pw-play")
            .arg(format!("--volume={volume}"))
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// One soft high tone: "your turn" after a reply.
fn follow_earcon_wav() -> Vec<u8> {
    let rate = voice::RATE as f32;
    let n = (rate * 0.09) as usize;
    let s: Vec<i16> = (0..n)
        .map(|i| {
            let t = i as f32 / rate;
            let env = (i as f32 / (rate * 0.005)).min(1.0) * (1.0 - i as f32 / n as f32).powf(2.0);
            ((t * 1318.5 * std::f32::consts::TAU).sin() * env * 5000.0) as i16
        })
        .collect();
    voice::wav(&s)
}

/// A soft rising two-tone chime (Apple-style "I'm listening"), 16 kHz mono WAV.
fn earcon_wav() -> Vec<u8> {
    let rate = voice::RATE as f32;
    let tone = |f: f32, ms: f32| -> Vec<i16> {
        let n = (rate * ms / 1000.0) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / rate;
                let env =
                    (i as f32 / (rate * 0.006)).min(1.0) * (1.0 - i as f32 / n as f32).powf(1.6);
                ((t * f * std::f32::consts::TAU).sin() * env * 7000.0) as i16
            })
            .collect()
    };
    let mut s = tone(784.0, 90.0);
    s.extend(tone(1175.0, 140.0));
    voice::wav(&s)
}

/// What opened a listening session.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// "Hey Darling".
    Wake,
    /// The mic button or Ctrl+Alt+Space.
    Manual,
    /// The window that stays open after a spoken reply.
    FollowUp,
}

/// Manual listening (button / hotkey): fresh mic, calibrating VAD. Safe to call from any thread.
fn start_listening(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.busy_voice.swap(true, Ordering::SeqCst) {
        return;
    }
    play(&st.earcon, 0.6);
    spawn_voice_session(app.clone(), None, Vad::default(), vec![], Source::Manual);
}

/// The microphone to open: the user's choice when it's connected. When it isn't, the
/// default is used and the user is told once (never a silent switch).
async fn mic_device(app: &AppHandle) -> Option<String> {
    let st = app.state::<AppState>();
    let wanted = st.cfg.prefs().mic.clone();
    if wanted.trim().is_empty() {
        return None;
    }
    let devices = voice::microphones().await;
    match voice::pick_mic(&devices, &wanted) {
        Some(d) => {
            st.mic_missing.store(false, Ordering::SeqCst);
            Some(d.id.clone())
        }
        None => {
            if !st.mic_missing.swap(true, Ordering::SeqCst) {
                let _ = app.emit(
                    "notice",
                    format!("Your microphone “{wanted}” isn't connected; listening on the system default until it's back."),
                );
            }
            None
        }
    }
}

/// Writes a redacted diagnostics report to Downloads and returns its path.
#[tauri::command]
async fn save_diagnostics(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let report = jarvis_core::diag::report(
        &state.cfg,
        state.llm.is_online(),
        state.wake_ready.load(Ordering::SeqCst),
    )
    .await;
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or("No Downloads folder.")?;
    let path = dir.join(format!(
        "darling-diagnostics-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M")
    ));
    std::fs::write(&path, report).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

fn is_terminal_window(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    [
        "terminal",
        "konsole",
        "alacritty",
        "kitty",
        "wezterm",
        "ghostty",
        "tilix",
        "foot",
        "hyper",
        "tmux",
        "xterm",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

/// Pastes dictation through the clipboard (safe for Unicode, newlines, and Wayland) and
/// restores the prior clipboard text after 500 ms unless a newer paste or user copy happened.
#[cfg(desktop)]
async fn paste_dictation(text: &str, front_title: &str) -> bool {
    static PASTE_RESTORE_GEN: AtomicU64 = AtomicU64::new(0);
    let token = PASTE_RESTORE_GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let prev = sys::clipboard_get_text();
    if !sys::clipboard_set_text(text) {
        return false;
    }
    let terminal = is_terminal_window(front_title);
    let ok = {
        #[cfg(windows)]
        {
            let _ = terminal;
            jarvis_core::win::send_keys("^v").await.ok
        }
        #[cfg(target_os = "macos")]
        {
            let _ = terminal;
            sys::run(
                "osascript",
                &[
                    "-e",
                    r#"tell application "System Events" to keystroke "v" using command down"#,
                ],
                Duration::from_secs(5),
            )
            .await
            .ok
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let x11_combo = if terminal { "ctrl+shift+v" } else { "ctrl+v" };
            let ydo_keys = if terminal {
                &["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"][..]
            } else {
                &["key", "29:1", "47:1", "47:0", "29:0"][..]
            };
            if jarvis_core::ui::is_wayland() {
                let wtype_ok = if terminal {
                    sys::run(
                        "wtype",
                        &[
                            "-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl",
                        ],
                        Duration::from_secs(5),
                    )
                    .await
                    .ok
                } else {
                    sys::run(
                        "wtype",
                        &["-M", "ctrl", "-k", "v", "-m", "ctrl"],
                        Duration::from_secs(5),
                    )
                    .await
                    .ok
                };
                if wtype_ok {
                    true
                } else if sys::run("ydotool", ydo_keys, Duration::from_secs(5))
                    .await
                    .ok
                {
                    true
                } else {
                    sys::run(
                        "xdotool",
                        &["key", "--clearmodifiers", x11_combo],
                        Duration::from_secs(5),
                    )
                    .await
                    .ok
                }
            } else {
                sys::run(
                    "xdotool",
                    &["key", "--clearmodifiers", x11_combo],
                    Duration::from_secs(5),
                )
                .await
                .ok
            }
        }
    };
    if ok
        && let Some(prev_text) = prev
        && prev_text != text
    {
        let pasted = text.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if PASTE_RESTORE_GEN.load(Ordering::Relaxed) == token
                && sys::clipboard_get_text().as_deref() == Some(pasted.as_str())
            {
                let _ = sys::clipboard_set_text(&prev_text);
            }
        });
    }
    ok
}

/// Dictation (isair / Hex): while Ctrl+Alt+Shift+Space is held, record; on release,
/// transcribe, clean up formatting/fillers/snippets, and paste into the focused window.
#[cfg(desktop)]
fn start_dictation(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.busy_voice.swap(true, Ordering::SeqCst) {
        return;
    }
    let (tx, rx) = oneshot::channel();
    *lock(&st.dictating) = Some(tx);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let device = mic_device(&app).await;
        let mut duck = if st.cfg.prefs().duck_audio {
            sys::AudioDuck::start(0.25).await
        } else {
            None
        };
        let cap = voice::record_with_tail(device.as_deref(), rx, |_| {}).await;
        if let Some(ref mut d) = duck {
            d.restore().await;
        }
        let text = match cap {
            Ok(c) if c.mic_silent() => {
                Err("Your microphone is sending silence; nothing was dictated.".to_string())
            }
            Ok(c) => voice::transcribe(st.llm.http(), &st.cfg, &c)
                .await
                .map_err(|e| format!("{e:#}")),
            Err(e) => Err(format!("{e:#}")),
        };
        st.busy_voice.store(false, Ordering::SeqCst);
        match text {
            Ok(raw) if !raw.trim().is_empty() => {
                let t = {
                    let p = st.cfg.prefs();
                    voice::format_dictation(&raw, &p.language, &p.replacements, p.strip_fillers)
                };
                if t.trim().is_empty() {
                    return;
                }
                let front = sys::active_window().await.1;
                if front.contains("Darling") {
                    let _ = app.emit(
                        "notice",
                        format!("Dictated (Darling had focus, so nothing was typed): {t}"),
                    );
                    return;
                }
                if !paste_dictation(&t, &front).await {
                    let _ = app.emit(
                        "notice",
                        "Copied dictation to clipboard (press Ctrl+V to paste).",
                    );
                }
            }
            Ok(_) => {}
            Err(e) => {
                let _ = app.emit("notice", e);
            }
        }
    });
}

#[cfg(desktop)]
fn stop_dictation(app: &AppHandle) {
    if let Some(tx) = lock(&app.state::<AppState>().dictating).take() {
        let _ = tx.send(());
    }
}

/// Records the app in front before Darling's HUD covers it (see `Tools::note_front_window`).
#[cfg(desktop)]
fn note_front(app: &AppHandle) {
    let title = tauri::async_runtime::block_on(sys::active_window()).1;
    // The pre-read is spawned onto Tokio; the shortcut handler isn't inside its runtime.
    let _rt = tauri::async_runtime::handle().inner().enter();
    app.state::<AppState>().tools.note_front_window(title);
}

/// The microphones on this computer, for the Settings picker.
#[tauri::command]
async fn list_mics() -> Vec<voice::MicDevice> {
    voice::microphones().await
}

#[tauri::command]
fn list_agents(app: AppHandle) -> Vec<jarvis_core::agents::JobView> {
    app.state::<AppState>().tools.agents.views()
}

#[tauri::command]
fn stop_agent(app: AppHandle, id: String) -> Result<(), String> {
    let st = app.state::<AppState>();
    if id.eq_ignore_ascii_case("all") {
        st.tools.agents.stop_all();
    } else {
        st.tools.agents.stop(&id)?;
    }
    let _ = app.emit("agents_updated", st.tools.agents.views());
    Ok(())
}

/// Captures one utterance on `mic`, transcribes it and acts on it. `busy_voice` must already be
/// set. `mic` is the wake listener's open stream, or None to open a fresh one.
fn spawn_voice_session(
    app: AppHandle,
    mic: Option<Mic>,
    vad: Vad,
    prefix: Vec<i16>,
    source: Source,
) {
    let st = app.state::<AppState>();
    // Barge-in: stop talking. Abandon the running request only if it isn't waiting on an
    // answer from the user — then the user is speaking to answer it.
    if st.awaiting_user() {
        st.speaker.stop();
    } else if source != Source::FollowUp {
        st.cancel();
    }
    let (tx, rx) = oneshot::channel();
    *lock(&st.recording) = Some(tx);
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let opened = match mic {
            Some(m) => Ok(m),
            None => {
                let device = mic_device(&app).await;
                Mic::open(device.as_deref())
            }
        };
        let mut mic = match opened {
            Ok(m) => m,
            Err(e) => {
                lock(&st.recording).take();
                st.busy_voice.store(false, Ordering::SeqCst);
                let _ = app.emit(
                    "voice",
                    json!({ "state": "idle", "error": format!("{e:#}") }),
                );
                return;
            }
        };
        let _ = app.emit(
            "voice",
            json!({
                "state": "listening",
                "wake": source == Source::Wake,
                "follow_up": source == Source::FollowUp,
            }),
        );
        let level_app = app.clone();
        let last = Mutex::new(std::time::Instant::now());
        let mut duck = if st.cfg.prefs().duck_audio {
            sys::AudioDuck::start(0.25).await
        } else {
            None
        };
        let cap = voice::capture(&mut mic, rx, vad, prefix, true, move |level| {
            let mut l = lock(&last);
            if l.elapsed() >= Duration::from_millis(33) {
                *l = std::time::Instant::now();
                let _ = level_app.emit("voice_level", level);
            }
        })
        .await;
        mic.close().await;
        if let Some(ref mut d) = duck {
            d.restore().await;
        }
        lock(&st.recording).take();
        let result = match cap {
            Ok(cap) if cap.mic_silent() && source != Source::FollowUp => Err(
                "Your microphone is sending silence: it may be muted, unplugged, or not the one you speak into. Pick it in Settings › Microphone.".to_string(),
            ),
            Ok(cap) if source == Source::FollowUp && !cap.heard_speech => Ok(String::new()),
            Ok(cap) => {
                let _ = app.emit("voice", json!({ "state": "transcribing" }));
                voice::transcribe(st.llm.http(), &st.cfg, &cap)
                    .await
                    .map_err(|e| format!("{e:#}"))
            }
            Err(e) => Err(format!("{e:#}")),
        };
        st.busy_voice.store(false, Ordering::SeqCst);
        // The mic caught Darling's own reply (loud speakers, no headset): not a request.
        let result = match result {
            Ok(t) if source != Source::Manual && st.speaker.echoes(&t) => {
                tracing::info!("ignored an echo of Darling's own speech");
                Ok(String::new())
            }
            r => r,
        };
        match result {
            Ok(text) if !text.is_empty() => {
                let _ = app.emit("voice", json!({ "state": "heard", "text": text }));
                if let Some(id) = st.pending_confirm() {
                    answer_by_voice(&app, id, &text);
                } else if let Some(id) = st.pending_question() {
                    // The words go back as they were said; the model has the choices.
                    st.answer_question(id, Some(text));
                } else {
                    let spoken = st.cfg.prefs().spoken;
                    run_ask(&app, text, spoken || source != Source::Manual, true);
                }
            }
            // The follow-up window heard nothing: the conversation is over, quietly.
            Ok(_) if source == Source::FollowUp => {
                if !st.awaiting_user() {
                    st.conversation.store(false, Ordering::SeqCst);
                }
                let _ = app.emit("voice", json!({ "state": "idle" }));
            }
            // "Hey Darling" on its own: give one follow-up turn without needing the wake word again.
            Ok(_) if source == Source::Wake => {
                let _ = app.emit("voice", json!({ "state": "idle" }));
                start_listening(&app);
            }
            Ok(_) => {
                let _ = app.emit(
                    "voice",
                    json!({ "state": "idle", "note": "I didn't catch anything." }),
                );
            }
            Err(e) => {
                st.conversation.store(false, Ordering::SeqCst);
                let _ = app.emit("voice", json!({ "state": "idle", "error": e }));
            }
        }
    });
}

/// Voice can confirm a question, but it cannot approve a machine action. The microphone may hear
/// Darling, a television or another person; an explicit on-screen choice is required.
fn answer_by_voice(app: &AppHandle, _id: u64, text: &str) {
    let st = app.state::<AppState>();
    match voice::parse_answer(text) {
        Answer::Unclear if text.split_whitespace().count() >= 4 => {
            let spoken = st.cfg.prefs().spoken;
            run_ask(app, text.to_string(), spoken, true);
        }
        Answer::Yes(_) | Answer::No(_) | Answer::Unclear => {
            st.speaker
                .say("Please review the request and choose Allow or Cancel on screen.");
        }
    }
}

/// Starts listening, or stops the capture in progress (the hotkey and the tray item).
#[cfg(desktop)]
fn toggle_listening(app: &AppHandle) {
    let st = app.state::<AppState>();
    if let Some(tx) = lock(&st.recording).take() {
        let _ = tx.send(());
    } else {
        start_listening(app);
    }
}

fn wake_dir(app: &AppHandle) -> Option<PathBuf> {
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets");
    if dev.join("hey_darling.onnx").exists() {
        return Some(dev);
    }
    let res = app.path().resource_dir().ok()?.join("wakeword");
    res.join("hey_darling.onnx").exists().then_some(res)
}

/// The `--wake-probe` child: 0 when the models load and run, 1 when they fail cleanly. A
/// CPU without the instructions ONNX Runtime needs kills the process instead (EricTechPro
/// #68: illegal instruction on an i5-3470S), which the parent sees as a crash.
pub fn wake_probe(dir: Option<&str>) -> i32 {
    let Some(dir) = dir else { return 1 };
    match WakeWord::load(std::path::Path::new(dir)) {
        Ok(mut w) => {
            let silence = vec![0i16; voice::RATE as usize / 50];
            for _ in 0..50 {
                if w.push(&silence).is_err() {
                    return 1;
                }
            }
            0
        }
        Err(_) => 1,
    }
}

/// Runs the probe once per Darling version and remembers a pass.
async fn wake_models_run_here(dir: &std::path::Path, data_dir: &std::path::Path) -> bool {
    let marker = data_dir.join(format!("wake-probe-{}.ok", env!("CARGO_PKG_VERSION")));
    if marker.exists() {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return true;
    };
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg("--wake-probe")
        .arg(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let ok = match tokio::time::timeout(Duration::from_secs(45), cmd.status()).await {
        Ok(Ok(status)) => status.success(),
        _ => false,
    };
    if ok {
        let _ = std::fs::write(&marker, "ok");
    }
    ok
}

/// The wake score needed while Darling is speaking.
fn barge_in_threshold(normal: f32) -> f32 {
    (normal + 0.2).clamp(0.85, 0.97)
}

/// Always-on "Hey Darling" listener. Pauses while Darling is listening or transcribing; while
/// it speaks, it keeps listening at a stricter threshold so the user can interrupt. On
/// detection the same mic stream continues into command capture, so words spoken straight
/// after the wake phrase are not lost.
fn spawn_wake_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(dir) = wake_dir(&app) else {
            tracing::warn!("wake-word models not found");
            return;
        };
        let data_dir = app.state::<AppState>().cfg.data_dir.clone();
        if !wake_models_run_here(&dir, &data_dir).await {
            tracing::warn!("wake-word probe failed; staying on the hotkey");
            let _ = app.emit(
                "notice",
                "The “Hey Darling” wake word can't run on this computer. Talk with Ctrl+Alt+Space or the mic button instead.",
            );
            return;
        }
        let mut ww = match tokio::task::spawn_blocking(move || WakeWord::load(&dir)).await {
            Ok(Ok(w)) => w,
            Ok(Err(e)) => {
                tracing::warn!("wake word unavailable: {e:#}");
                return;
            }
            Err(e) => {
                tracing::warn!("wake word loader crashed: {e}");
                return;
            }
        };
        let st = app.state::<AppState>();
        st.wake_ready.store(true, Ordering::SeqCst);
        let _ = app.emit("prefs", view(&st, &st.cfg.prefs()));
        // Listening goes on while Darling talks, so "Hey Darling" can interrupt it; only a
        // voice session of its own (which has the mic) pauses the wake loop.
        let can_listen =
            |st: &AppState| st.cfg.prefs().wake_word && !st.busy_voice.load(Ordering::SeqCst);

        let mut backoff_ms: u64 = 250;
        loop {
            if !can_listen(&st) {
                backoff_ms = 250;
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
            let device = mic_device(&app).await;
            let mut mic = match Mic::open(device.as_deref()) {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("wake mic: {e:#}");
                    tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                    backoff_ms = (backoff_ms * 2).min(30_000);
                    continue;
                }
            };
            let opened_at = std::time::Instant::now();
            ww.reset();
            let mut ring: VecDeque<i16> = VecDeque::with_capacity(voice::RATE as usize * 2);
            let mut levels: VecDeque<f32> = VecDeque::with_capacity(150);
            let mut frames = 0usize;
            let detected = loop {
                frames += 1;
                if frames.is_multiple_of(10) && !can_listen(&st) {
                    break false;
                }
                // While running on a fallback mic, check every ~30 s if the preferred mic returned.
                if frames.is_multiple_of(1500) && st.mic_missing.load(Ordering::SeqCst) {
                    let wanted = st.cfg.prefs().mic.clone();
                    if !wanted.trim().is_empty() {
                        let devs = voice::microphones().await;
                        if voice::pick_mic(&devs, &wanted).is_some() {
                            st.mic_missing.store(false, Ordering::SeqCst);
                            tracing::info!("preferred microphone reconnected; switching back");
                            break false;
                        }
                    }
                }
                let frame = match tokio::time::timeout(Duration::from_secs(4), mic.frame()).await {
                    Ok(Ok(Some(f))) => f,
                    Err(_) => {
                        tracing::warn!("wake mic stalled for 4 s; reopening");
                        break false;
                    }
                    _ => break false,
                };
                if levels.len() == 150 {
                    levels.pop_front();
                }
                levels.push_back(voice::frame_rms(&frame));
                for &s in &frame {
                    if ring.len() == voice::RATE as usize * 2 {
                        ring.pop_front();
                    }
                    ring.push_back(s);
                }
                let score = match tokio::task::block_in_place(|| ww.push(&frame)) {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::warn!("wake inference: {e:#}");
                        break false;
                    }
                };
                // While Darling speaks, the mic also hears its voice: demand a much surer
                // match so its own words never trigger it.
                let threshold = if st.speaking.load(Ordering::SeqCst) {
                    barge_in_threshold(st.cfg.wake_threshold())
                } else {
                    st.cfg.wake_threshold()
                };
                if score > threshold {
                    break true;
                }
            };
            if !detected || st.busy_voice.swap(true, Ordering::SeqCst) {
                mic.close().await;
                if !detected && can_listen(&st) {
                    if opened_at.elapsed() >= Duration::from_secs(8) {
                        backoff_ms = 250;
                    } else {
                        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                        backoff_ms = (backoff_ms * 2).min(30_000);
                    }
                }
                continue;
            }
            backoff_ms = 250;
            // Background level = 20th percentile of the last 3 s, so the VAD starts mid-speech correctly.
            let mut sorted: Vec<f32> = levels.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let floor = sorted.get(sorted.len() / 5).copied().unwrap_or(500.0);
            if st.speaking.load(Ordering::SeqCst) {
                st.speaker.stop();
            }
            ww.suppress(25);
            // Before the HUD comes forward: which app the user is in ("click Save here").
            st.tools.note_front_window(sys::active_window().await.1);
            show_main(&app);
            play(&st.earcon, 0.6);
            let prefix: Vec<i16> = ring.iter().copied().collect();
            spawn_voice_session(
                app.clone(),
                Some(mic),
                Vad::with_floor(floor),
                prefix,
                Source::Wake,
            );
        }
    });
}

// ------------------------------------------------------------------ app

fn project_dir() -> Option<PathBuf> {
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from);
    dev.filter(|d| d.join(".env").exists())
}

fn greeting(name: &str) -> String {
    use chrono::Timelike;
    let part = match chrono::Local::now().hour() {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    if name == "the user" {
        format!("{part}. Darling is online.")
    } else {
        format!("{part}, {name}. Darling is online.")
    }
}

/// The log file diagnostics read: the data folder's darling.log, started fresh when it
/// passes 2 MB so it never grows without bound.
fn log_file() -> Option<std::fs::File> {
    let dir = dirs::data_local_dir()?.join("darling");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("darling.log");
    let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() > 2_000_000);
    std::fs::OpenOptions::new()
        .create(true)
        .append(!fresh)
        .write(true)
        .truncate(fresh)
        .open(path)
        .ok()
}

/// The hotkeys: talk, show or hide, and hold to dictate.
#[cfg(desktop)]
fn hotkeys() -> (Shortcut, Shortcut, Shortcut, Shortcut) {
    (
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space),
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD),
        Shortcut::new(
            Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
            Code::Space,
        ),
        Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Escape),
    )
}

#[cfg(desktop)]
fn emergency_stop(app: &AppHandle) {
    app.state::<AppState>().cancel();
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
    let _ = app.emit("agent", json!({ "kind": "cancelled" }));
    let _ = app.emit("notice", "Stopped (Ctrl+Alt+Escape).");
}

/// One Darling per desktop session, and the global hotkeys.
#[cfg(desktop)]
fn desktop_plugins(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    let (talk, toggle, dictate, stop) = hotkeys();
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    // Dictation is hold-to-talk: pressed starts, released types it out.
                    if shortcut == &dictate {
                        match event.state() {
                            ShortcutState::Pressed => start_dictation(app),
                            ShortcutState::Released => stop_dictation(app),
                        }
                        return;
                    }
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut == &talk {
                        note_front(app);
                        show_main(app);
                        toggle_listening(app);
                    } else if shortcut == &toggle {
                        toggle_main(app);
                    } else if shortcut == &stop {
                        emergency_stop(app);
                    }
                })
                .build(),
        )
}

#[cfg(mobile)]
fn apply_season_icon(_app: &AppHandle, _season: jarvis_core::config::Season) {}

#[cfg(desktop)]
fn season_icon(
    app: &AppHandle,
    season: jarvis_core::config::Season,
) -> Option<tauri::image::Image<'static>> {
    let bytes: Option<&[u8]> = match season {
        jarvis_core::config::Season::Christmas => Some(include_bytes!("../icons/christmas.png")),
        jarvis_core::config::Season::NewYear => Some(include_bytes!("../icons/newyear.png")),
        jarvis_core::config::Season::Valentines => Some(include_bytes!("../icons/valentines.png")),
        jarvis_core::config::Season::Halloween => Some(include_bytes!("../icons/halloween.png")),
        jarvis_core::config::Season::None => None,
    };
    match bytes {
        Some(raw) => tauri::image::Image::from_bytes(raw)
            .ok()
            .map(|i| i.to_owned()),
        None => app
            .default_window_icon()
            .map(|i| tauri::image::Image::new_owned(i.rgba().to_vec(), i.width(), i.height())),
    }
}

#[cfg(desktop)]
fn apply_season_icon(app: &AppHandle, season: jarvis_core::config::Season) {
    let Some(icon) = season_icon(app, season) else {
        return;
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_icon(icon.clone());
    }
    if let Some(tray) = app.tray_by_id("darling") {
        let _ = tray.set_icon(Some(icon));
    }
}

#[cfg(desktop)]
fn season_loop(app: AppHandle) {
    let mut last = jarvis_core::config::current_season(app.state::<AppState>().cfg.prefs().theme);
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30 * 60)).await;
            let st = app.state::<AppState>();
            let p = st.cfg.prefs().clone();
            let now = jarvis_core::config::current_season(p.theme);
            if now != last {
                last = now;
                apply_season_icon(&app, now);
                let _ = app.emit("prefs", view(&st, &p));
            }
        }
    });
}

/// Registers the hotkeys and builds the tray (Darling keeps running when the window closes).
#[cfg(desktop)]
fn desktop_setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    if let Some(window) = app.get_webview_window("main") {
        window.set_title_bar_style(tauri::TitleBarStyle::Overlay)?;
    }
    let (talk, toggle, dictate, stop) = hotkeys();
    for (sc, name) in [
        (talk, "Ctrl+Alt+Space"),
        (toggle, "Ctrl+Alt+D"),
        (dictate, "Ctrl+Alt+Shift+Space"),
        (stop, "Ctrl+Alt+Escape"),
    ] {
        if let Err(e) = app.global_shortcut().register(sc) {
            tracing::warn!("could not register {name}: {e}");
        }
    }
    let show = MenuItemBuilder::with_id("show", "Show Darling").build(app)?;
    let listen = MenuItemBuilder::with_id("listen", "Listen  (Ctrl+Alt+Space)").build(app)?;
    let stop_item = MenuItemBuilder::with_id("stop", "Stop  (Ctrl+Alt+Escape)").build(app)?;
    let update_item = MenuItemBuilder::with_id("check_update", "Check for Updates").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quit Darling").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&show, &listen, &stop_item])
        .separator()
        .items(&[&update_item, &quit])
        .build()?;
    TrayIconBuilder::with_id("darling")
        .icon(app.default_window_icon().cloned().ok_or("missing icon")?)
        .tooltip("Darling")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => show_main(app),
            "listen" => {
                show_main(app);
                toggle_listening(app);
            }
            "stop" => emergency_stop(app),
            "check_update" => {
                let app2 = app.clone();
                tauri::async_runtime::spawn(async move {
                    let mut last = None;
                    match run_update_check(&app2, true, &mut last).await {
                        Ok(msg) => {
                            let _ = app2.emit("notice", msg);
                        }
                        Err(err) => {
                            let _ = app2.emit("notice", format!("Update check failed: {err}"));
                        }
                    }
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                toggle_main(tray.app_handle());
            }
        })
        .build(app)?;
    let initial_season =
        jarvis_core::config::current_season(app.state::<AppState>().cfg.prefs().theme);
    apply_season_icon(app.handle(), initial_season);
    season_loop(app.handle().clone());
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// `jarvis --import-keys [--yes] [--report FILE]`: the install scripts' key import (see
/// [`keyseek::import_cli`]). Returns the exit code.
pub fn import_keys_cli(args: &[String]) -> i32 {
    #[cfg(windows)]
    if !args.iter().any(|a| a == "--report") {
        // A Windows app has no console of its own: borrow the one it was started from.
        unsafe extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        // SAFETY: plain Win32 call; ATTACH_PARENT_PROCESS is (DWORD)-1.
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
    match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(keyseek::import_cli(args)),
        Err(_) => 1,
    }
}

pub fn run() {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "warn,jarvis_app=info,jarvis_core=info".into());
    match log_file() {
        Some(file) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::io::stderr.and(Mutex::new(file)))
            .init(),
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }

    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = desktop_plugins(builder).on_window_event(|window, event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            // Closing the HUD hides it; quit from the tray.
            api.prevent_close();
            let _ = window.hide();
        }
    });
    builder
        .setup(move |app| {
            // Core types spawn onto Tokio; give them Tauri's runtime.
            let _rt = tauri::async_runtime::handle().inner().enter();
            let handle = app.handle().clone();
            let cfg = Arc::new(Config::load(project_dir()));
            let llm = Arc::new(Llm::from_config(&cfg));
            let sudo = Arc::new(Sudo::new()?);
            let confirms = Arc::new(Confirmations::default());
            let host = Arc::new(TauriHost {
                app: handle.clone(),
                confirms: confirms.clone(),
            });
            let tools = Arc::new(Tools::new(cfg.clone(), llm.clone(), host, sudo.clone()));
            maintenance_loop(handle.clone(), tools.clone());
            let speaking = Arc::new(AtomicBool::new(false));
            let (speak_app, speak_flag) = (handle.clone(), speaking.clone());
            let follow_app = handle.clone();
            let notice_app = handle.clone();
            let speaker = Speaker::new(
                &cfg,
                llm.http().clone(),
                move |on| {
                    speak_flag.store(on, Ordering::SeqCst);
                    let _ = speak_app.emit("speech", on);
                    if !on {
                        // The reply finished: give the user the floor without the wake word.
                        let app = follow_app.clone();
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(150)).await;
                            follow_up(&app);
                        });
                    }
                },
                move |msg| {
                    let _ = notice_app.emit("notice", msg);
                },
            );
            let earcon = dirs::runtime_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("darling/listen.wav");
            let follow_earcon = earcon.with_file_name("follow.wav");
            let earcon = std::fs::write(&earcon, earcon_wav()).ok().map(|_| earcon);
            let follow_earcon = std::fs::write(&follow_earcon, follow_earcon_wav())
                .ok()
                .map(|_| follow_earcon);
            app.manage(AppState {
                cfg: cfg.clone(),
                tools: tools.clone(),
                llm: llm.clone(),
                sudo,
                agent: Arc::new(tokio::sync::Mutex::new(Agent::new(
                    llm.clone(),
                    tools.clone(),
                ))),
                speaker,
                confirms,
                task: Mutex::new(None),
                recording: Mutex::new(None),
                busy_voice: AtomicBool::new(false),
                speaking,
                wake_ready: AtomicBool::new(false),
                earcon,
                follow_earcon,
                conversation: AtomicBool::new(false),
                queued: Mutex::new(None),
                live_turn: AtomicU64::new(0),
                last_narration: Mutex::new(None),
                mic_missing: AtomicBool::new(false),
                announce: Mutex::new(VecDeque::new()),
                dictating: Mutex::new(None),
                seek: Mutex::new(None),
                shown: Mutex::new(None),
            });
            let st = handle.state::<AppState>();
            st.apply_speech_prefs(&cfg.prefs());
            watch_loop(handle.clone());
            focus_loop(handle.clone());
            schedule_loop(handle.clone());
            connectivity_loop(handle.clone());
            update_loop(handle.clone());

            #[cfg(desktop)]
            desktop_setup(app)?;

            let warm = llm.clone();
            tauri::async_runtime::spawn(async move { warm.warm_up().await });
            spawn_wake_loop(handle.clone());
            // Started at login: stay in the tray, quietly listening for the wake word.
            let background = std::env::args().any(|a| a == jarvis_core::autostart::BACKGROUND_FLAG);
            let prefs = cfg.prefs().clone();
            #[cfg(desktop)]
            if prefs.start_at_login
                && let Ok(exe) = std::env::current_exe()
                && !jarvis_core::autostart::is_on(&exe)
            {
                // The app moved (an update or a reinstall elsewhere): point the entry here.
                if let Err(e) = jarvis_core::autostart::set(true, &exe) {
                    tracing::warn!("start at login: {e}");
                }
            }
            if !background {
                if !cfg.providers.is_empty() && prefs.onboarded {
                    st.speaker.say(&greeting(prefs.title()));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ask,
            cancel,
            confirm_reply,
            answer_question,
            stats,
            set_volume,
            set_brightness,
            reset_conversation,
            get_prefs,
            ui_ready,
            get_memory,
            update_memory,
            save_prefs,
            preview_voice,
            unlock_admin,
            lock_admin,
            voice_start,
            keys_status,
            save_key,
            remove_key,
            local_servers,
            list_mics,
            list_agents,
            stop_agent,
            save_diagnostics,
            save_local_model,
            remove_local_model,
            restart_app,
            check_for_updates,
            open_key_page,
            report_problem,
            seek_keys,
            import_keys,
            open_shown,
            media_closed,
            voice_stop
        ])
        .build(tauri::generate_context!())
        .expect("error while building Darling")
        .run(|app, event| {
            // Dev servers and builds Darling started don't outlive it.
            if let tauri::RunEvent::Exit = event
                && let Some(st) = app.try_state::<AppState>()
            {
                st.tools.procs.kill_all();
            }
        });
}
