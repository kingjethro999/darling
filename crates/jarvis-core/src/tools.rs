//! Every action Darling can take. Each tool validates input, asks before risky work,
//! verifies its own outcome, and returns `{ ok, ... }` so the model never guesses.

use crate::{
    apps,
    config::{Config, Voice},
    llm::Llm,
    safety::{self, expand_path},
    screen,
    sudo::{self, Sudo},
    sys::{self, SHORT, run, run_cmd, run_opts},
};
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::time::sleep;

pub type BoxFut<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the desktop shell provides to tools.
pub trait Host: Send + Sync {
    /// Ask the user to approve a risky action. Must resolve to `false` on timeout.
    fn confirm(&self, title: String, detail: String) -> BoxFut<bool>;
    fn set_hud_visible(&self, visible: bool);
    fn start_timer(&self, seconds: u64, label: String);
    /// Switch the speaking voice (persisted by the host).
    fn set_voice(&self, voice: Voice);
}

pub struct Tools {
    pub cfg: Arc<Config>,
    pub llm: Arc<Llm>,
    pub host: Arc<dyn Host>,
    pub sudo: Arc<Sudo>,
}

pub const HUD_TITLE: &str = "Darling";

fn err(msg: impl Into<String>) -> Value {
    json!({ "ok": false, "error": msg.into() })
}
fn denied() -> Value {
    json!({ "ok": false, "denied": true, "note": "The user declined. Do not retry unless they ask again." })
}
fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
}
fn n(a: &Value, k: &str) -> Option<f64> {
    match a.get(k)? {
        Value::Number(x) => x.as_f64(),
        Value::String(x) => x.trim().trim_end_matches('%').parse().ok(),
        _ => None,
    }
}
fn b(a: &Value, k: &str) -> Option<bool> {
    match a.get(k)? {
        Value::Bool(x) => Some(*x),
        Value::String(x) => x.parse().ok(),
        _ => None,
    }
}
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max).collect();
    format!("{head}\n…[truncated]")
}

pub fn schemas() -> Value {
    let f = |name: &str, desc: &str, params: Value| json!({ "type": "function", "function": { "name": name, "description": desc, "parameters": params } });
    let none = json!({ "type": "object", "properties": {} });
    json!([
        f(
            "system_status",
            "CPU, RAM, disk, battery, network speed, volume, brightness, Wi-Fi and uptime.",
            none.clone()
        ),
        f(
            "find_apps",
            "Search installed applications by name or purpose (e.g. 'browser', 'music').",
            json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]})
        ),
        f(
            "open_app",
            "Launch an installed application by name and verify its window appeared. If already running, focuses it.",
            json!({"type":"object","properties":{"name":{"type":"string","description":"e.g. 'Firefox', 'Terminal', 'VS Code'"}},"required":["name"]})
        ),
        f(
            "list_windows",
            "List open windows and which one is active.",
            none.clone()
        ),
        f(
            "focus_window",
            "Bring a window to the front, matched by title or app substring.",
            json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]})
        ),
        f(
            "window_action",
            "Minimize, maximize, unmaximize, toggle fullscreen, or close a window matched by title/app. Closing asks the user.",
            json!({"type":"object","properties":{"query":{"type":"string"},"action":{"type":"string","enum":["minimize","maximize","unmaximize","fullscreen","close"]}},"required":["query","action"]})
        ),
        f(
            "set_volume",
            "Set speaker volume (percent 0-100), change it relatively (change, e.g. -10), or mute/unmute. Verified by reading back.",
            json!({"type":"object","properties":{"percent":{"type":"number"},"change":{"type":"number"},"mute":{"type":"boolean"}}})
        ),
        f(
            "set_brightness",
            "Set screen brightness (percent 1-100) or change it relatively. Verified by reading back.",
            json!({"type":"object","properties":{"percent":{"type":"number"},"change":{"type":"number"}}})
        ),
        f(
            "media",
            "Control music/video players (Spotify, browser, VLC…).",
            json!({"type":"object","properties":{"action":{"type":"string","enum":["status","play","pause","play_pause","next","previous","stop"]},"player":{"type":"string"}},"required":["action"]})
        ),
        f(
            "open_url",
            "Open a web page in the default browser. For a browser search use https://www.google.com/search?q=… and for YouTube https://www.youtube.com/results?search_query=…",
            json!({"type":"object","properties":{"url":{"type":"string"}},"required":["url"]})
        ),
        f(
            "open_path",
            "Open a file or folder with its default application.",
            json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]})
        ),
        f(
            "web_search",
            "Search the internet for current facts (news, weather, prices, docs). Returns an answer and sources.",
            json!({"type":"object","properties":{"query":{"type":"string"}},"required":["query"]})
        ),
        f(
            "look_at_screen",
            "Screenshot the screen and answer a question about it (read text, spot errors, describe).",
            json!({"type":"object","properties":{"question":{"type":"string"}},"required":["question"]})
        ),
        f(
            "take_screenshot",
            "Save a screenshot to ~/Pictures/Darling.",
            none.clone()
        ),
        f(
            "type_text",
            "Type text into a window as if from the keyboard. The window is focused first.",
            json!({"type":"object","properties":{"text":{"type":"string"},"window":{"type":"string","description":"title/app substring"}},"required":["text","window"]})
        ),
        f(
            "press_keys",
            "Press key combos in a window, e.g. 'ctrl+s', 'ctrl+t', 'Return'. Space-separate for a sequence.",
            json!({"type":"object","properties":{"keys":{"type":"string"},"window":{"type":"string"}},"required":["keys","window"]})
        ),
        f(
            "clipboard",
            "Read or write the clipboard.",
            json!({"type":"object","properties":{"action":{"type":"string","enum":["read","write"]},"text":{"type":"string"}},"required":["action"]})
        ),
        f(
            "notify",
            "Show a desktop notification.",
            json!({"type":"object","properties":{"title":{"type":"string"},"body":{"type":"string"}},"required":["title"]})
        ),
        f(
            "set_timer",
            "Set a timer or reminder; Darling announces it when it fires. Lasts while Darling runs.",
            json!({"type":"object","properties":{"seconds":{"type":"number"},"label":{"type":"string"}},"required":["seconds"]})
        ),
        f(
            "list_dir",
            "List a folder's contents.",
            json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]})
        ),
        f(
            "read_file",
            "Read a text file (up to ~12k characters).",
            json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]})
        ),
        f(
            "write_file",
            "Create, overwrite or append to a text file. The user is asked first; result is verified by reading back.",
            json!({"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"},"append":{"type":"boolean"}},"required":["path","content"]})
        ),
        f(
            "run_shell",
            "Run a bash command in the home directory (120s limit). Read-only commands run at once; others ask the user first; destructive system commands are blocked. Prefix with sudo for admin tasks (works only when the user has unlocked admin access; always asks first). Never use interactive programs; pass -y where needed.",
            json!({"type":"object","properties":{"command":{"type":"string"},"reason":{"type":"string","description":"shown to the user"}},"required":["command"]})
        ),
        f(
            "processes",
            "Top processes by cpu or mem.",
            json!({"type":"object","properties":{"sort":{"type":"string","enum":["cpu","mem"]},"limit":{"type":"number"}}})
        ),
        f(
            "kill_process",
            "Terminate a process by exact name or PID. Asks the user first.",
            json!({"type":"object","properties":{"name":{"type":"string"},"pid":{"type":"number"}}})
        ),
        f(
            "network",
            "Wi-Fi / Bluetooth status and control. Turning radios off asks first.",
            json!({"type":"object","properties":{"action":{"type":"string","enum":["status","wifi_list","wifi_on","wifi_off","bluetooth_on","bluetooth_off"]}},"required":["action"]})
        ),
        f(
            "set_voice",
            "Change Darling's speaking voice.",
            json!({"type":"object","properties":{"voice":{"type":"string","enum":["female","male","friendly"]}},"required":["voice"]})
        ),
        f(
            "power",
            "Lock the screen, or suspend/logout/reboot/shutdown (asks first).",
            json!({"type":"object","properties":{"action":{"type":"string","enum":["lock","suspend","logout","reboot","shutdown"]}},"required":["action"]})
        ),
    ])
}

impl Tools {
    async fn confirm(&self, title: impl Into<String>, detail: impl Into<String>) -> bool {
        self.host.confirm(title.into(), detail.into()).await
    }

    /// Autopilot: the user unlocked admin access and left autopilot on, so reversible actions
    /// run without asking. Irreversible ones always ask.
    pub fn autopilot(&self) -> bool {
        self.sudo.unlocked() && self.cfg.prefs().autopilot
    }

    /// The single approval gate for side effects.
    async fn approve(
        &self,
        irreversible: bool,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> bool {
        if !irreversible && self.autopilot() {
            return true;
        }
        self.confirm(title, detail).await
    }

    pub async fn call(&self, name: &str, args: &Value) -> Value {
        let started = std::time::Instant::now();
        let result = self.dispatch(name, args).await;
        safety::audit(
            &self.cfg.data_dir,
            json!({ "tool": name, "args": args, "ok": result["ok"], "denied": result.get("denied"), "ms": started.elapsed().as_millis() as u64 }),
        );
        result
    }

    async fn dispatch(&self, name: &str, a: &Value) -> Value {
        match name {
            "system_status" => self.system_status().await,
            "find_apps" => {
                let apps: Vec<_> = apps::find_apps(s(a, "query").unwrap_or(""), 10)
                    .into_iter()
                    .map(|(app, _)| app)
                    .collect();
                json!({ "ok": true, "apps": apps })
            }
            "open_app" => match s(a, "name") {
                Some(q) => self.open_app(q).await,
                None => err("name is required"),
            },
            "list_windows" => {
                let (_, active) = sys::active_window().await;
                json!({ "ok": true, "active": active, "windows": sys::windows().await })
            }
            "focus_window" => match sys::focus(s(a, "query").unwrap_or("")).await {
                Ok(w) => json!({ "ok": true, "verified": true, "window": w.title }),
                Err(e) => err(e),
            },
            "window_action" => {
                self.window_action(s(a, "query").unwrap_or(""), s(a, "action").unwrap_or(""))
                    .await
            }
            "set_volume" => self.set_volume(a).await,
            "set_brightness" => self.set_brightness(a).await,
            "media" => {
                self.media(s(a, "action").unwrap_or("status"), s(a, "player"))
                    .await
            }
            "open_url" => self.open_url(s(a, "url").unwrap_or("")).await,
            "open_path" => {
                let p = expand_path(s(a, "path").unwrap_or(""));
                if !p.exists() {
                    return err(format!("Path does not exist: {}", p.display()));
                }
                let o = run("xdg-open", &[&p.to_string_lossy()], Duration::from_secs(5)).await;
                json!({ "ok": o.ok || o.timed_out, "path": p })
            }
            "web_search" => self.web_search(s(a, "query").unwrap_or("")).await,
            "look_at_screen" => {
                self.look(s(a, "question").unwrap_or("Describe what is on the screen."))
                    .await
            }
            "take_screenshot" => match self.capture().await {
                Ok(shot) => {
                    json!({ "ok": shot.path.exists(), "path": shot.path, "size": format!("{}x{}", shot.width, shot.height) })
                }
                Err(e) => err(e),
            },
            "type_text" => {
                self.type_text(s(a, "text").unwrap_or(""), s(a, "window").unwrap_or(""))
                    .await
            }
            "press_keys" => {
                self.press_keys(s(a, "keys").unwrap_or(""), s(a, "window").unwrap_or(""))
                    .await
            }
            "clipboard" => self.clipboard(
                s(a, "action").unwrap_or("read"),
                a.get("text").and_then(Value::as_str),
            ),
            "notify" => {
                let o = run(
                    "notify-send",
                    &[
                        "-a",
                        "Darling",
                        s(a, "title").unwrap_or("Darling"),
                        s(a, "body").unwrap_or(""),
                    ],
                    SHORT,
                )
                .await;
                json!({ "ok": o.ok })
            }
            "set_timer" => {
                let secs = n(a, "seconds").unwrap_or(0.0).round();
                if !(1.0..=604_800.0).contains(&secs) {
                    return err("Timer must be between 1 second and 7 days.");
                }
                self.host
                    .start_timer(secs as u64, s(a, "label").unwrap_or("Timer").to_string());
                let at = chrono::Local::now() + chrono::Duration::seconds(secs as i64);
                json!({ "ok": true, "fires_at": at.format("%H:%M:%S").to_string() })
            }
            "list_dir" => self.list_dir(s(a, "path").unwrap_or("~")),
            "read_file" => self.read_file(s(a, "path").unwrap_or("")).await,
            "write_file" => {
                self.write_file(
                    s(a, "path").unwrap_or(""),
                    a.get("content").and_then(Value::as_str).unwrap_or(""),
                    b(a, "append").unwrap_or(false),
                )
                .await
            }
            "run_shell" => {
                self.run_shell(s(a, "command").unwrap_or(""), s(a, "reason"))
                    .await
            }
            "processes" => {
                self.processes(
                    s(a, "sort").unwrap_or("cpu"),
                    n(a, "limit").unwrap_or(10.0) as usize,
                )
                .await
            }
            "kill_process" => {
                self.kill_process(s(a, "name"), n(a, "pid").map(|p| p as i64))
                    .await
            }
            "network" => self.network(s(a, "action").unwrap_or("status")).await,
            "power" => self.power(s(a, "action").unwrap_or("")).await,
            "set_voice" => match s(a, "voice").and_then(Voice::parse) {
                Some(v) => {
                    self.host.set_voice(v);
                    json!({ "ok": true, "voice": format!("{v:?}").to_lowercase() })
                }
                None => err("voice must be female, male or friendly"),
            },
            other => err(format!("Unknown tool {other}")),
        }
    }

    async fn system_status(&self) -> Value {
        let (st, wifi) = tokio::join!(
            sys::stats(),
            run(
                "nmcli",
                &["-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi"],
                SHORT
            )
        );
        let wifi = wifi
            .stdout
            .lines()
            .find(|l| l.starts_with("yes:"))
            .map(|l| {
                let p: Vec<_> = l.split(':').collect();
                json!({ "ssid": p.get(1), "signal": p.get(2) })
            });
        let mut v = serde_json::to_value(st).unwrap_or_default();
        v["ok"] = json!(true);
        v["wifi"] = json!(wifi);
        v
    }

    async fn open_app(&self, q: &str) -> Value {
        let hits = apps::find_apps(q, 5);
        let Some((app, score)) = hits.first().cloned() else {
            return err(format!("No installed app matches \"{q}\". Try find_apps."));
        };
        if score < 60 && hits.len() > 1 {
            return json!({ "ok": false, "error": format!("\"{q}\" is ambiguous."), "candidates": hits.iter().map(|(a, _)| &a.name).collect::<Vec<_>>() });
        }
        let hints: Vec<String> = [
            app.wm_class.clone(),
            app.id
                .trim_end_matches(".desktop")
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_string(),
            app.name.split(' ').next().unwrap_or("").to_string(),
        ]
        .into_iter()
        .filter(|h| h.len() > 1)
        .map(|h| h.to_lowercase())
        .collect();
        let matches_app = |w: &sys::Window| {
            let (c, t) = (w.class.to_lowercase(), w.title.to_lowercase());
            hints
                .iter()
                .any(|h| c.contains(h.as_str()) || t.contains(h.as_str()))
        };
        let before = sys::windows().await;
        let before_ids: std::collections::HashSet<_> =
            before.iter().map(|w| w.id.clone()).collect();

        let o = run(
            "gio",
            &["launch", &app.file.to_string_lossy()],
            Duration::from_secs(8),
        )
        .await;
        if !o.ok && !o.timed_out {
            return err(format!("Launch of {} failed: {}", app.name, o.stderr));
        }
        for _ in 0..40 {
            sleep(Duration::from_millis(200)).await;
            let now = sys::windows().await;
            let fresh: Vec<_> = now.iter().filter(|w| !before_ids.contains(&w.id)).collect();
            if let Some(w) = fresh.iter().find(|w| matches_app(w)).or(fresh.first()) {
                return json!({ "ok": true, "verified": true, "app": app.name, "window": w.title });
            }
        }
        if let Some(w) = before.iter().find(|w| matches_app(w)) {
            run("wmctrl", &["-i", "-a", &w.id], SHORT).await;
            return json!({ "ok": true, "verified": true, "app": app.name, "window": w.title, "note": "Already running; focused its window." });
        }
        json!({ "ok": true, "verified": false, "app": app.name, "note": "Launched, but no window appeared within 8s. It may still be starting or run in the background." })
    }

    async fn window_action(&self, q: &str, action: &str) -> Value {
        let wins = sys::match_windows(&sys::windows().await, q);
        let Some(w) = wins.first().cloned() else {
            return err(format!("No open window matches \"{q}\"."));
        };
        match action {
            "close" => {
                if wins.len() > 1 && !w.title.eq_ignore_ascii_case(q) {
                    return json!({ "ok": false, "error": "Several windows match; be specific.", "windows": wins.iter().map(|w| &w.title).collect::<Vec<_>>() });
                }
                if !self
                    .approve(
                        false,
                        format!("Close “{}”?", w.title),
                        "Unsaved work in that window may be lost.",
                    )
                    .await
                {
                    return denied();
                }
                run("wmctrl", &["-i", "-c", &w.id], SHORT).await;
                sleep(Duration::from_millis(1200)).await;
                let still = sys::windows().await.iter().any(|x| x.id == w.id);
                json!({ "ok": !still, "verified": true, "window": w.title, "note": if still { "Still open — it may be asking to save." } else { "Closed." } })
            }
            "minimize" => {
                let o = run("xdotool", &["windowminimize", &w.xid().to_string()], SHORT).await;
                json!({ "ok": o.ok, "window": w.title })
            }
            "maximize" | "unmaximize" | "fullscreen" => {
                let prop = match action {
                    "maximize" => "add,maximized_vert,maximized_horz",
                    "unmaximize" => "remove,maximized_vert,maximized_horz",
                    _ => "toggle,fullscreen",
                };
                let o = run("wmctrl", &["-i", "-r", &w.id, "-b", prop], SHORT).await;
                json!({ "ok": o.ok, "window": w.title })
            }
            _ => err("Unknown window action."),
        }
    }

    async fn set_volume(&self, a: &Value) -> Value {
        if let Some(m) = b(a, "mute")
            && n(a, "percent").is_none()
            && n(a, "change").is_none()
        {
            return match sys::set_mute(m).await {
                Ok(v) => {
                    json!({ "ok": true, "verified": true, "volume": v.percent, "muted": v.muted })
                }
                Err(e) => err(e),
            };
        }
        let current = sys::volume()
            .await
            .map(|v| v.percent as f64)
            .unwrap_or(50.0);
        let target = match (n(a, "percent"), n(a, "change")) {
            (Some(p), _) => p,
            (None, Some(c)) => current + c,
            _ => return err("Give percent, change, or mute."),
        };
        match sys::set_volume(target.clamp(0.0, 100.0).round() as u32).await {
            Ok(v) => json!({ "ok": true, "verified": true, "volume": v.percent, "muted": v.muted }),
            Err(e) => err(e),
        }
    }

    async fn set_brightness(&self, a: &Value) -> Value {
        let Some(cur) = sys::brightness().await else {
            return err("Brightness control is not available.");
        };
        let target = match (n(a, "percent"), n(a, "change")) {
            (Some(p), _) => p,
            (None, Some(c)) => cur as f64 + c,
            _ => return err("Give percent or change."),
        };
        match sys::set_brightness(target.clamp(1.0, 100.0).round() as u32).await {
            Ok(v) => json!({ "ok": true, "verified": true, "brightness": v }),
            Err(e) => err(e),
        }
    }

    async fn media(&self, action: &str, player: Option<&str>) -> Value {
        let mut ps = sys::players().await;
        if let Some(p) = player {
            let p = p.to_lowercase();
            ps.retain(|x| x.player.to_lowercase().contains(&p));
        }
        if ps.is_empty() {
            return err("No media player is running.");
        }
        if action == "status" {
            return json!({ "ok": true, "players": ps });
        }
        let method = match action {
            "play" => "Play",
            "pause" => "Pause",
            "play_pause" => "PlayPause",
            "next" => "Next",
            "previous" => "Previous",
            "stop" => "Stop",
            _ => return err("Unknown media action."),
        };
        let p = &ps[0];
        let o = sys::player_call(&p.bus, method).await;
        if !o.ok {
            return err(o.stderr);
        }
        sleep(Duration::from_millis(400)).await;
        let now = sys::players().await.into_iter().find(|x| x.bus == p.bus);
        json!({ "ok": true, "verified": true, "player": p.player, "now": now })
    }

    async fn open_url(&self, url: &str) -> Value {
        let url = if url.contains("://") {
            url.to_string()
        } else {
            format!("https://{url}")
        };
        let Ok(u) = reqwest::Url::parse(&url) else {
            return err("Invalid URL.");
        };
        if !matches!(u.scheme(), "http" | "https") {
            return err("Only http(s) URLs are allowed.");
        }
        let o = run("xdg-open", &[u.as_str()], Duration::from_secs(5)).await;
        json!({ "ok": o.ok || o.timed_out, "url": u.as_str() })
    }

    async fn web_search(&self, query: &str) -> Value {
        let Some(key) = &self.cfg.tavily_key else {
            return err("No TAVILY_API_KEY set; use open_url with a Google search.");
        };
        let res = self
            .llm
            .http()
            .post("https://api.tavily.com/search")
            .bearer_auth(key)
            .json(&json!({ "query": query, "max_results": 5, "include_answer": true, "search_depth": "basic" }))
            .timeout(Duration::from_secs(20))
            .send()
            .await;
        let v: Value = match res {
            Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
            Ok(r) => return err(format!("Search failed: HTTP {}", r.status())),
            Err(e) => return err(format!("Search failed: {e}")),
        };
        let results: Vec<_> = v["results"]
            .as_array()
            .map(|rs| rs.iter().map(|r| json!({ "title": r["title"], "url": r["url"], "snippet": clip(r["content"].as_str().unwrap_or(""), 500) })).collect())
            .unwrap_or_default();
        json!({ "ok": true, "answer": v["answer"], "results": results })
    }

    async fn capture(&self) -> Result<screen::Shot, String> {
        self.host.set_hud_visible(false);
        sleep(Duration::from_millis(280)).await;
        let shot = tokio::task::spawn_blocking(screen::capture)
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| format!("{e:#}")));
        self.host.set_hud_visible(true);
        shot
    }

    async fn look(&self, question: &str) -> Value {
        let shot = match self.capture().await {
            Ok(s) => s,
            Err(e) => return err(e),
        };
        match self.llm.vision(question, &shot.data_url).await {
            Ok(answer) => json!({ "ok": true, "answer": answer, "screenshot": shot.path }),
            Err(e) => err(format!("{e:#}")),
        }
    }

    async fn ensure_target(&self, window: &str) -> Result<String, Value> {
        if window.is_empty() {
            return Err(err(
                "window is required so keystrokes go to the right place.",
            ));
        }
        let w = sys::focus(window).await.map_err(err)?;
        if sys::active_window().await.1.contains(HUD_TITLE) {
            return Err(err(
                "Darling itself is focused; refusing to send keystrokes to it.",
            ));
        }
        Ok(w.title)
    }

    async fn type_text(&self, text: &str, window: &str) -> Value {
        let title = match self.ensure_target(window).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        let o = run(
            "xdotool",
            &["type", "--delay", "6", "--", text],
            Duration::from_secs(90),
        )
        .await;
        json!({ "ok": o.ok, "window": title, "chars": text.chars().count(), "error": (!o.ok).then_some(o.stderr) })
    }

    async fn press_keys(&self, keys: &str, window: &str) -> Value {
        let lower = keys.to_lowercase();
        if (lower.contains("ctrl+alt+delete")
            || lower.contains("ctrl+alt+backspace")
            || lower.contains("super+l"))
            && !self
                .approve(
                    true,
                    format!("Press {keys}?"),
                    "This can end your session or lock the screen.",
                )
                .await
        {
            return denied();
        }
        let title = match self.ensure_target(window).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        let mut args = vec!["key", "--clearmodifiers"];
        args.extend(keys.split_whitespace());
        let o = run("xdotool", &args, SHORT).await;
        json!({ "ok": o.ok, "window": title, "keys": keys, "error": (!o.ok).then_some(o.stderr) })
    }

    fn clipboard(&self, action: &str, text: Option<&str>) -> Value {
        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => return err(format!("Clipboard unavailable: {e}")),
        };
        if action == "write" {
            let t = text.unwrap_or("");
            if let Err(e) = cb.set_text(t.to_string()) {
                return err(e.to_string());
            }
            let ok = cb.get_text().map(|r| r == t).unwrap_or(false);
            return json!({ "ok": ok, "verified": true });
        }
        match cb.get_text() {
            Ok(t) => json!({ "ok": true, "text": clip(&t, 4000) }),
            Err(e) => err(format!("Clipboard is empty or not text: {e}")),
        }
    }

    fn list_dir(&self, path: &str) -> Value {
        let p = expand_path(path);
        let rd = match std::fs::read_dir(&p) {
            Ok(r) => r,
            Err(e) => return err(format!("{}: {e}", p.display())),
        };
        let mut items: Vec<(bool, String, Option<u64>)> = rd
            .flatten()
            .map(|e| {
                let md = e.metadata().ok();
                let dir = md.as_ref().is_some_and(|m| m.is_dir());
                (
                    dir,
                    e.file_name().to_string_lossy().into_owned(),
                    md.filter(|m| m.is_file()).map(|m| m.len()),
                )
            })
            .collect();
        items.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        let count = items.len();
        let list: Vec<_> = items.into_iter().take(200).map(|(d, name, size)| json!({ "name": name, "type": if d { "dir" } else { "file" }, "size": size })).collect();
        json!({ "ok": true, "path": p, "count": count, "items": list })
    }

    async fn read_file(&self, path: &str) -> Value {
        let p = expand_path(path);
        let ps = p.to_string_lossy();
        if safety::is_sensitive_path(&ps)
            && !self
                .confirm(
                    format!("Read sensitive file {ps}?"),
                    "It may contain secrets, and its contents would be sent to the AI provider.",
                )
                .await
        {
            return denied();
        }
        let md = match std::fs::metadata(&p) {
            Ok(m) => m,
            Err(e) => return err(format!("{ps}: {e}")),
        };
        if !md.is_file() {
            return err("Not a regular file.");
        }
        if md.len() > 2_000_000 {
            return err(format!(
                "File is {:.1} MB; too large.",
                md.len() as f64 / 1e6
            ));
        }
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => return err(e.to_string()),
        };
        if bytes.iter().take(8000).any(|&c| c == 0) {
            return err("File looks binary.");
        }
        json!({ "ok": true, "path": ps, "size": md.len(), "content": clip(&String::from_utf8_lossy(&bytes), 12000) })
    }

    async fn write_file(&self, path: &str, content: &str, append: bool) -> Value {
        if path.is_empty() {
            return err("path is required");
        }
        let p = expand_path(path);
        let exists = p.exists();
        let verb = if append {
            "Append to"
        } else if exists {
            "Overwrite"
        } else {
            "Create"
        };
        if !self
            .approve(
                exists && !append,
                format!("{verb} {}?", p.display()),
                clip(content, 700),
            )
            .await
        {
            return denied();
        }
        let before = if append && exists {
            std::fs::read_to_string(&p).unwrap_or_default()
        } else {
            String::new()
        };
        if let Some(dir) = p.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            return err(e.to_string());
        }
        let res = if append {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&p)
                .and_then(|mut f| f.write_all(content.as_bytes()))
        } else {
            std::fs::write(&p, content)
        };
        if let Err(e) = res {
            return err(e.to_string());
        }
        let after = std::fs::read_to_string(&p).unwrap_or_default();
        let ok = after == format!("{before}{content}");
        json!({ "ok": ok, "verified": true, "path": p, "bytes": after.len() })
    }

    async fn run_shell(&self, command: &str, reason: Option<&str>) -> Value {
        if command.is_empty() {
            return err("command is required");
        }
        if safety::is_blocked(command) {
            return json!({ "ok": false, "blocked": true, "error": "Blocked: this could destroy the system or data. Not executed." });
        }
        let admin = sudo::uses_sudo(command);
        if command
            .split_whitespace()
            .any(|w| w == "su" || w == "pkexec")
        {
            return err("Use sudo instead of su/pkexec.");
        }
        if admin && !self.sudo.unlocked() {
            return err(
                "Admin access is locked. Ask the user to unlock it with their sudo password in Darling (the shield button), then try again.",
            );
        }
        if admin || !safety::is_safe_shell(command) {
            let title = if admin {
                "Run as administrator?"
            } else {
                "Run shell command?"
            };
            let mut detail = format!("$ {command}");
            if admin {
                detail.push_str("\n\nThis runs with root privileges.");
            }
            if let Some(r) = reason {
                detail.push_str(&format!("\n\n{r}"));
            }
            if !self
                .approve(safety::is_irreversible_shell(command), title, detail)
                .await
            {
                return denied();
            }
        }
        let home = dirs::home_dir();
        let timeout = Duration::from_secs(120);
        let o = if admin {
            match self.sudo.command(command) {
                Some(cmd) => run_cmd(cmd, timeout, home.as_deref(), None).await,
                None => return err("Admin access was locked before the command ran."),
            }
        } else {
            run_opts(
                "/bin/bash",
                &["-c", command],
                timeout,
                home.as_deref(),
                None,
            )
            .await
        };
        let mut stderr = o.stderr.clone();
        if admin
            && (stderr.contains("incorrect password")
                || stderr.contains("no password was provided"))
        {
            self.sudo.lock();
            stderr.push_str(
                "\n[Darling: the stored sudo password was rejected; admin access is now locked.]",
            );
        }
        json!({ "ok": o.ok, "admin": admin, "exit_code": o.code, "timed_out": o.timed_out, "stdout": clip(&o.stdout, 6000), "stderr": clip(&stderr, 2000) })
    }

    async fn processes(&self, sort: &str, limit: usize) -> Value {
        let key = if sort == "mem" {
            "--sort=-%mem"
        } else {
            "--sort=-%cpu"
        };
        let o = run("ps", &["-eo", "pid,comm,%cpu,%mem", key], SHORT).await;
        let rows: Vec<_> = o
            .stdout
            .lines()
            .skip(1)
            .take(limit.clamp(1, 30))
            .filter_map(|l| {
                let f: Vec<_> = l.split_whitespace().collect();
                (f.len() >= 4).then(|| json!({ "pid": f[0].parse::<i64>().unwrap_or(0), "name": f[1], "cpu": f[2].parse::<f64>().unwrap_or(0.0), "mem": f[3].parse::<f64>().unwrap_or(0.0) }))
            })
            .collect();
        json!({ "ok": o.ok, "processes": rows })
    }

    async fn kill_process(&self, name: Option<&str>, pid: Option<i64>) -> Value {
        const PROTECTED: &[&str] = &[
            "systemd",
            "init",
            "gnome-shell",
            "Xorg",
            "Xwayland",
            "gdm",
            "gdm3",
            "pipewire",
            "wireplumber",
            "dbus-daemon",
            "NetworkManager",
            "login",
            "sshd",
            "jarvis",
            "darling",
        ];
        let name = match (name, pid) {
            (_, Some(p)) => {
                if p <= 1 || p == std::process::id() as i64 {
                    return err("Refusing to kill that PID.");
                }
                let o = run("ps", &["-o", "comm=", "-p", &p.to_string()], SHORT).await;
                if o.stdout.is_empty() {
                    return err(format!("No process with PID {p}."));
                }
                o.stdout
            }
            (Some(n), None) => n.to_string(),
            _ => return err("Give a process name or pid."),
        };
        if PROTECTED.contains(&name.as_str()) {
            return err(format!("{name} is a core process; refusing."));
        }
        if pid.is_none() && run("pgrep", &["-x", &name], SHORT).await.stdout.is_empty() {
            return err(format!(
                "No process named exactly \"{name}\". Use processes to find it."
            ));
        }
        let what = pid
            .map(|p| format!("PID {p} ({name})"))
            .unwrap_or_else(|| format!("all “{name}” processes"));
        if !self
            .approve(
                false,
                format!("Terminate {what}?"),
                "Unsaved work in that program will be lost.",
            )
            .await
        {
            return denied();
        }
        let o = match pid {
            Some(p) => run("kill", &[&p.to_string()], SHORT).await,
            None => run("pkill", &["-x", &name], SHORT).await,
        };
        sleep(Duration::from_millis(900)).await;
        let still = match pid {
            Some(p) => run("ps", &["-p", &p.to_string()], SHORT).await.ok,
            None => !run("pgrep", &["-x", &name], SHORT).await.stdout.is_empty(),
        };
        json!({ "ok": o.ok && !still, "verified": true, "still_running": still })
    }

    async fn network(&self, action: &str) -> Value {
        match action {
            "status" => {
                let (d, bt) = tokio::join!(
                    run(
                        "nmcli",
                        &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "dev"],
                        SHORT
                    ),
                    run("bluetoothctl", &["show"], Duration::from_secs(4))
                );
                json!({ "ok": true, "devices": d.stdout.lines().collect::<Vec<_>>(), "bluetooth_powered": bt.stdout.contains("Powered: yes") })
            }
            "wifi_list" => {
                let o = run(
                    "nmcli",
                    &[
                        "-t",
                        "-f",
                        "IN-USE,SSID,SIGNAL,SECURITY",
                        "dev",
                        "wifi",
                        "list",
                    ],
                    Duration::from_secs(15),
                )
                .await;
                json!({ "ok": o.ok, "networks": o.stdout.lines().take(20).collect::<Vec<_>>() })
            }
            "wifi_on" | "wifi_off" => {
                let on = action == "wifi_on";
                if !on && !self.approve(false, "Turn Wi-Fi off?", "Darling needs the internet to think and will be offline until Wi-Fi is back.").await {
                    return denied();
                }
                run(
                    "nmcli",
                    &["radio", "wifi", if on { "on" } else { "off" }],
                    SHORT,
                )
                .await;
                let st = run("nmcli", &["radio", "wifi"], SHORT).await.stdout;
                json!({ "ok": st == if on { "enabled" } else { "disabled" }, "verified": true, "wifi": st })
            }
            "bluetooth_on" | "bluetooth_off" => {
                let on = action == "bluetooth_on";
                if !on
                    && !self
                        .approve(
                            false,
                            "Turn Bluetooth off?",
                            "Connected headphones, keyboards or mice will disconnect.",
                        )
                        .await
                {
                    return denied();
                }
                run(
                    "bluetoothctl",
                    &["power", if on { "on" } else { "off" }],
                    Duration::from_secs(6),
                )
                .await;
                let st = run("bluetoothctl", &["show"], Duration::from_secs(4))
                    .await
                    .stdout;
                json!({ "ok": st.contains("Powered: yes") == on, "verified": true })
            }
            _ => err("Unknown network action."),
        }
    }

    async fn power(&self, action: &str) -> Value {
        let (prog, args): (&str, &[&str]) = match action {
            "lock" => ("loginctl", &["lock-session"]),
            "suspend" => ("systemctl", &["suspend"]),
            "logout" => ("gnome-session-quit", &["--logout", "--no-prompt"]),
            "reboot" => ("systemctl", &["reboot"]),
            "shutdown" => ("systemctl", &["poweroff"]),
            _ => return err("Unknown power action."),
        };
        if action != "lock" {
            let title = format!(
                "{}{} the computer?",
                action[..1].to_uppercase(),
                &action[1..]
            );
            // Suspend resumes; logout, reboot and shutdown end every open session.
            if !self
                .approve(
                    action != "suspend",
                    title,
                    "Unsaved work in open apps may be lost.",
                )
                .await
            {
                return denied();
            }
        }
        let o = run(prog, args, SHORT).await;
        json!({ "ok": o.ok, "action": action, "error": (!o.ok).then_some(o.stderr) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_are_well_formed() {
        let s = schemas();
        let arr = s.as_array().unwrap();
        assert!(arr.len() >= 25);
        let mut names = std::collections::HashSet::new();
        for t in arr {
            let name = t["function"]["name"].as_str().unwrap();
            assert!(names.insert(name), "duplicate tool {name}");
            assert_eq!(t["function"]["parameters"]["type"], "object");
        }
    }

    /// Tool schemas ride along on every request; keep them small enough for free-tier token limits.
    #[test]
    fn schemas_fit_token_budget() {
        let chars = schemas().to_string().len();
        println!(
            "tool schemas: {chars} chars ≈ {} tokens",
            crate::llm::estimate_tokens(chars)
        );
        assert!(crate::llm::estimate_tokens(chars) < 2_600, "{chars} chars");
    }

    #[test]
    fn lenient_number_parsing() {
        let a = json!({ "a": 40, "b": "55%", "c": "x" });
        assert_eq!(n(&a, "a"), Some(40.0));
        assert_eq!(n(&a, "b"), Some(55.0));
        assert_eq!(n(&a, "c"), None);
    }
}
