//! Desktop shell: window, tray, hotkeys, wake word, and the bridge between the HUD and the core.

use jarvis_core::{
    agent::{Agent, Event},
    config::{Config, Prefs, TtsMode, Voice},
    llm::Llm,
    sudo::Sudo,
    sys,
    tools::{BoxFut, Host, Tools},
    voice::{self, Mic, Speaker, Vad},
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
use tauri::{
    AppHandle, Emitter, Manager, WindowEvent,
    async_runtime::JoinHandle,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tokio::sync::oneshot;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------ confirmations

#[derive(Default)]
struct Confirmations {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
}

#[derive(Clone, Serialize)]
struct ConfirmRequest {
    id: u64,
    title: String,
    detail: String,
}

struct TauriHost {
    app: AppHandle,
    confirms: Arc<Confirmations>,
}

impl Host for TauriHost {
    fn confirm(&self, title: String, detail: String) -> BoxFut<bool> {
        let id = self.confirms.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = oneshot::channel();
        lock(&self.confirms.pending).insert(id, tx);
        show_main(&self.app);
        let _ = self
            .app
            .emit("confirm", ConfirmRequest { id, title, detail });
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

    fn set_hud_visible(&self, visible: bool) {
        if let Some(w) = self.app.get_webview_window("main") {
            let _ = if visible { w.show() } else { w.hide() };
        }
    }

    fn start_timer(&self, seconds: u64, label: String) {
        let app = self.app.clone();
        let _ = app.emit(
            "timer",
            json!({ "label": label, "seconds": seconds, "state": "set" }),
        );
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(seconds)).await;
            let _ = app.emit(
                "timer",
                json!({ "label": label, "seconds": seconds, "state": "fired" }),
            );
            let _ = sys::run(
                "notify-send",
                &["-a", "Darling", "-u", "critical", "Timer", &label],
                sys::SHORT,
            )
            .await;
            let st = app.state::<AppState>();
            let name = st.cfg.prefs().title().to_string();
            let who = if name == "the user" {
                String::new()
            } else {
                format!("{name}, ")
            };
            st.speaker.say(&format!("{who}your timer is up: {label}."));
        });
    }

    fn set_voice(&self, voice: Voice) {
        let st = self.app.state::<AppState>();
        st.speaker.set_voice(voice);
        if let Ok(p) = st.cfg.update_prefs(|p| p.voice = voice) {
            let _ = self.app.emit("prefs", view(&st, &p));
        }
    }
}

// ------------------------------------------------------------------ state

struct AppState {
    cfg: Arc<Config>,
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
}

impl AppState {
    fn deny_all_pending(&self) {
        for (_, tx) in lock(&self.confirms.pending).drain() {
            let _ = tx.send(false);
        }
    }

    fn cancel(&self) {
        if let Some(t) = lock(&self.task).take() {
            t.abort();
        }
        self.deny_all_pending();
        self.speaker.stop();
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
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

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
fn run_ask(app: &AppHandle, text: String, spoken: bool) {
    let st = app.state::<AppState>();
    st.cancel();
    let app2 = app.clone();
    let agent = st.agent.clone();
    let handle = tauri::async_runtime::spawn(async move {
        let st = app2.state::<AppState>();
        let mut agent = agent.lock().await;
        // One voice request per reply: the free cloud voice allows ~50 requests a day,
        // and replies are 1–3 sentences, so per-sentence requests would burn it quickly.
        let emit = |e: Event| {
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
        agent.ask(&text, &emit).await;
    });
    *lock(&st.task) = Some(handle);
}

// ------------------------------------------------------------------ prefs view

#[derive(Serialize, Clone)]
struct PrefsView {
    name: String,
    voice: Voice,
    wake_word: bool,
    spoken: bool,
    onboarded: bool,
    admin: bool,
    wake_ready: bool,
    voice_input: bool,
    providers: Vec<String>,
}

fn view(st: &AppState, p: &Prefs) -> PrefsView {
    PrefsView {
        name: p.name.clone(),
        voice: p.voice,
        wake_word: p.wake_word,
        spoken: p.spoken,
        onboarded: p.onboarded,
        admin: st.sudo.unlocked(),
        wake_ready: st.wake_ready.load(Ordering::SeqCst),
        voice_input: st.cfg.groq_key.is_some(),
        providers: st
            .cfg
            .providers
            .iter()
            .map(|p| p.name.to_string())
            .collect(),
    }
}

#[derive(Deserialize, Default)]
struct PrefsPatch {
    name: Option<String>,
    voice: Option<Voice>,
    wake_word: Option<bool>,
    spoken: Option<bool>,
    onboarded: Option<bool>,
}

// ------------------------------------------------------------------ commands

#[tauri::command]
fn ask(app: AppHandle, text: String, spoken: bool) -> Result<(), String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("Empty request".into());
    }
    run_ask(&app, text, spoken);
    Ok(())
}

#[tauri::command]
fn cancel(app: AppHandle) {
    app.state::<AppState>().cancel();
    let _ = app.emit("agent", json!({ "kind": "cancelled" }));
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
fn save_prefs(app: AppHandle, patch: PrefsPatch) -> Result<PrefsView, String> {
    let st = app.state::<AppState>();
    let p = st
        .cfg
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
            if let Some(s) = patch.spoken {
                p.spoken = s;
            }
            if let Some(o) = patch.onboarded {
                p.onboarded = o;
            }
        })
        .map_err(|e| format!("Could not save preferences: {e}"))?;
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

#[tauri::command]
fn lock_admin(app: AppHandle) -> PrefsView {
    let st = app.state::<AppState>();
    st.sudo.lock();
    let v = view(&st, &st.cfg.prefs());
    let _ = app.emit("prefs", &v);
    v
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

fn play_earcon(st: &AppState) {
    if let Some(path) = &st.earcon {
        let _ = std::process::Command::new("pw-play")
            .arg("--volume=0.6")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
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

/// Manual listening (button / hotkey): fresh mic, calibrating VAD. Safe to call from any thread.
fn start_listening(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.busy_voice.swap(true, Ordering::SeqCst) {
        return;
    }
    play_earcon(&st);
    spawn_voice_session(app.clone(), None, Vad::default(), vec![], false);
}

/// Captures one utterance on `mic`, transcribes it and runs it. `busy_voice` must already be set.
/// `mic` is the wake listener's open stream, or None to open a fresh one.
fn spawn_voice_session(
    app: AppHandle,
    mic: Option<Mic>,
    vad: Vad,
    prefix: Vec<i16>,
    from_wake: bool,
) {
    let st = app.state::<AppState>();
    st.cancel(); // barge-in: stop talking and abandon the current request
    let (tx, rx) = oneshot::channel();
    *lock(&st.recording) = Some(tx);
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let mut mic = match mic.map(Ok).unwrap_or_else(Mic::open) {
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
        let _ = app.emit("voice", json!({ "state": "listening", "wake": from_wake }));
        let level_app = app.clone();
        let last = Mutex::new(std::time::Instant::now());
        let cap = voice::capture(&mut mic, rx, vad, prefix, true, move |level| {
            let mut l = lock(&last);
            if l.elapsed() >= Duration::from_millis(33) {
                *l = std::time::Instant::now();
                let _ = level_app.emit("voice_level", level);
            }
        })
        .await;
        mic.close().await;
        lock(&st.recording).take();
        let result = match cap {
            Ok(cap) => {
                let _ = app.emit("voice", json!({ "state": "transcribing" }));
                voice::transcribe(st.llm.http(), &st.cfg, &cap)
                    .await
                    .map_err(|e| format!("{e:#}"))
            }
            Err(e) => Err(format!("{e:#}")),
        };
        st.busy_voice.store(false, Ordering::SeqCst);
        match result {
            Ok(text) if !text.is_empty() => {
                let _ = app.emit("voice", json!({ "state": "heard", "text": text }));
                let spoken = st.cfg.prefs().spoken;
                run_ask(&app, text, spoken || from_wake);
            }
            // "Hey Darling" on its own: give one follow-up turn without needing the wake word again.
            Ok(_) if from_wake => {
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
                let _ = app.emit("voice", json!({ "state": "idle", "error": e }));
            }
        }
    });
}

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

/// Always-on "Hey Darling" listener. Pauses while Darling is listening, transcribing or speaking,
/// so it never hears itself. On detection the same mic stream continues into command capture,
/// so words spoken straight after the wake phrase are not lost.
fn spawn_wake_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(dir) = wake_dir(&app) else {
            tracing::warn!("wake-word models not found");
            return;
        };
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
        let can_listen = |st: &AppState| {
            st.cfg.prefs().wake_word
                && !st.busy_voice.load(Ordering::SeqCst)
                && !st.speaking.load(Ordering::SeqCst)
        };

        loop {
            if !can_listen(&st) {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
            let mut mic = match Mic::open() {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("wake mic: {e:#}");
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                }
            };
            ww.reset();
            let mut ring: VecDeque<i16> = VecDeque::with_capacity(voice::RATE as usize * 2);
            let mut levels: VecDeque<f32> = VecDeque::with_capacity(150);
            let mut frames = 0usize;
            let detected = loop {
                frames += 1;
                if frames.is_multiple_of(10) && !can_listen(&st) {
                    break false;
                }
                let frame = match mic.frame().await {
                    Ok(Some(f)) => f,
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
                if score > st.cfg.wake_threshold() {
                    break true;
                }
            };
            if !detected || st.busy_voice.swap(true, Ordering::SeqCst) {
                mic.close().await;
                continue;
            }
            // Background level = 20th percentile of the last 3 s, so the VAD starts mid-speech correctly.
            let mut sorted: Vec<f32> = levels.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let floor = sorted.get(sorted.len() / 5).copied().unwrap_or(500.0);
            ww.suppress(25);
            show_main(&app);
            play_earcon(&st);
            let prefix: Vec<i16> = ring.iter().copied().collect();
            spawn_voice_session(app.clone(), Some(mic), Vad::with_floor(floor), prefix, true);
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

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,jarvis_app=info,jarvis_core=info".into()),
        )
        .init();

    let talk = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);
    let toggle = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyD);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut == &talk {
                        show_main(app);
                        toggle_listening(app);
                    } else if shortcut == &toggle {
                        toggle_main(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            // Core types spawn onto Tokio; give them Tauri's runtime.
            let _rt = tauri::async_runtime::handle().inner().enter();
            let handle = app.handle().clone();
            let cfg = Arc::new(Config::load(project_dir()));
            let llm = Arc::new(Llm::new(cfg.providers.clone()));
            let sudo = Arc::new(Sudo::new()?);
            let confirms = Arc::new(Confirmations::default());
            let host = Arc::new(TauriHost {
                app: handle.clone(),
                confirms: confirms.clone(),
            });
            let tools = Arc::new(Tools {
                cfg: cfg.clone(),
                llm: llm.clone(),
                host,
                sudo: sudo.clone(),
            });
            let speaking = Arc::new(AtomicBool::new(false));
            let (speak_app, speak_flag) = (handle.clone(), speaking.clone());
            let notice_app = handle.clone();
            let speaker = Speaker::new(
                &cfg,
                llm.http().clone(),
                move |on| {
                    speak_flag.store(on, Ordering::SeqCst);
                    let _ = speak_app.emit("speech", on);
                },
                move |msg| {
                    let _ = notice_app.emit("notice", msg);
                },
            );
            let earcon = dirs::runtime_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("darling/listen.wav");
            let earcon = std::fs::write(&earcon, earcon_wav()).ok().map(|_| earcon);
            app.manage(AppState {
                cfg: cfg.clone(),
                llm: llm.clone(),
                sudo,
                agent: Arc::new(tokio::sync::Mutex::new(Agent::new(llm.clone(), tools))),
                speaker,
                confirms,
                task: Mutex::new(None),
                recording: Mutex::new(None),
                busy_voice: AtomicBool::new(false),
                speaking,
                wake_ready: AtomicBool::new(false),
                earcon,
            });
            let st = handle.state::<AppState>();
            st.apply_speech_prefs(&cfg.prefs());

            for (sc, name) in [(talk, "Ctrl+Alt+Space"), (toggle, "Ctrl+Alt+D")] {
                if let Err(e) = app.global_shortcut().register(sc) {
                    tracing::warn!("could not register {name}: {e}");
                }
            }

            // Tray: Darling keeps running in the background when the window is closed.
            let show = MenuItemBuilder::with_id("show", "Show Darling").build(app)?;
            let listen =
                MenuItemBuilder::with_id("listen", "Listen  (Ctrl+Alt+Space)").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Quit Darling").build(app)?;
            let menu = MenuBuilder::new(app)
                .items(&[&show, &listen])
                .separator()
                .items(&[&quit])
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

            let warm = llm.clone();
            tauri::async_runtime::spawn(async move { warm.warm_up().await });
            spawn_wake_loop(handle.clone());
            if let Some(w) = app.get_webview_window("main") {
                w.show()?;
                w.set_focus()?;
            }
            let prefs = cfg.prefs().clone();
            if !cfg.providers.is_empty() && prefs.onboarded {
                st.speaker.say(&greeting(prefs.title()));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Closing the HUD hides it; quit from the tray.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            ask,
            cancel,
            confirm_reply,
            stats,
            set_volume,
            set_brightness,
            reset_conversation,
            get_prefs,
            save_prefs,
            preview_voice,
            unlock_admin,
            lock_admin,
            voice_start,
            voice_stop
        ])
        .run(tauri::generate_context!())
        .expect("error while running Darling");
}
