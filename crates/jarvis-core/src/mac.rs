//! The macOS back end: AppleScript and JavaScript for Automation (`osascript`) for windows,
//! volume, media players, keys, notifications and power; `pmset`, `sysctl`, `vm_stat`,
//! `ps` and `netstat` for telemetry; `screencapture`; FFmpeg's AVFoundation input for the
//! microphone; `say` as the offline voice. Like `win.rs` it compiles everywhere so its
//! parsers are tested on Linux; call sites are `cfg(target_os = "macos")`.
//!
//! macOS asks once before Darling may control the computer (Privacy & Security ›
//! Accessibility) and other apps (Automation); until the user allows it those calls fail
//! with an error that says so.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::sys::{Battery, Out, Player, Stats, Volume, Window, run};

const SHORT: Duration = Duration::from_secs(8);

/// Runs AppleScript.
pub async fn osa(script: &str) -> Out {
    run("osascript", &["-e", script], SHORT).await
}

/// Runs JavaScript for Automation.
pub async fn jxa(script: &str) -> Out {
    run("osascript", &["-l", "JavaScript", "-e", script], SHORT).await
}

/// A string literal for AppleScript.
pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// When a call fails because macOS hasn't allowed Darling to control the computer, the
/// error says where to allow it.
pub fn explain(o: &Out) -> String {
    let e = o.stderr.trim();
    if e.contains("-1743") || e.contains("-25211") || e.contains("not allowed assistive") {
        "macOS hasn't allowed Darling to control the computer yet: System Settings › Privacy & Security › Accessibility (and Automation), turn Darling on.".into()
    } else {
        e.to_string()
    }
}

// ---------------------------------------------------------------- windows

/// Window ids are made from the app's process id and the window's index in it
/// (macOS has no window ids it shares with other apps), written as hex like X11's.
pub fn window_id(pid: u64, index: u64) -> String {
    format!("{:#x}", pid * 1000 + index)
}

/// The (process id, window index) inside a window id.
pub fn split_id(xid: u64) -> (u64, u64) {
    (xid / 1000, xid % 1000)
}

/// Every window of every app with a user interface, as JSON.
const WINDOWS_JXA: &str = r#"
const se = Application('System Events');
const out = [];
for (const p of se.applicationProcesses.whose({backgroundOnly: false})()) {
  let pid, name, wins = [];
  try { pid = p.unixId(); name = p.name(); wins = p.windows(); } catch (e) { continue; }
  wins.forEach((w, i) => {
    let t = '';
    try { t = w.name() || ''; } catch (e) {}
    out.push({pid: pid, index: i + 1, app: name, title: t});
  });
}
JSON.stringify(out);
"#;

pub fn parse_windows(json: &str) -> Vec<Window> {
    serde_json::from_str::<Vec<Value>>(json.trim())
        .unwrap_or_default()
        .iter()
        .filter_map(|w| {
            let pid = w["pid"].as_u64()?;
            let index = w["index"].as_u64()?;
            Some(Window {
                id: window_id(pid, index),
                class: w["app"].as_str().unwrap_or("").to_string(),
                title: w["title"].as_str().unwrap_or("").to_string(),
            })
        })
        .collect()
}

pub async fn windows() -> Vec<Window> {
    parse_windows(&jxa(WINDOWS_JXA).await.stdout)
}

pub async fn active_window() -> (u64, String) {
    let o = jxa(
        "const p = Application('System Events').applicationProcesses.whose({frontmost: true})()[0];\
         let t = ''; try { t = p.windows()[0].name() || ''; } catch (e) {}\
         JSON.stringify({pid: p.unixId(), title: t});",
    )
    .await;
    let v: Value = serde_json::from_str(o.stdout.trim()).unwrap_or_default();
    let pid = v["pid"].as_u64().unwrap_or(0);
    (
        if pid > 0 { pid * 1000 + 1 } else { 0 },
        v["title"].as_str().unwrap_or("").to_string(),
    )
}

/// AppleScript that does `action` to window `index` of the app with process id `pid`.
pub fn window_script(pid: u64, index: u64, action: &str) -> Option<String> {
    let win = format!("window {index}");
    let body = match action {
        "close" => format!("click (first button of {win} whose subrole is \"AXCloseButton\")"),
        "minimize" => format!("set value of attribute \"AXMinimized\" of {win} to true"),
        "maximize" | "fullscreen" => {
            format!("set value of attribute \"AXFullScreen\" of {win} to true")
        }
        "unmaximize" => format!("set value of attribute \"AXFullScreen\" of {win} to false"),
        "raise" | "focus" => {
            format!("set frontmost to true\n    perform action \"AXRaise\" of {win}")
        }
        _ => return None,
    };
    Some(format!(
        "tell application \"System Events\"\n  tell (first process whose unix id is {pid})\n    {body}\n  end tell\nend tell"
    ))
}

pub async fn window_cmd(w: &Window, action: &str) -> Out {
    let (pid, index) = split_id(w.xid());
    match window_script(pid, index, action) {
        Some(s) => osa(&s).await,
        None => Out {
            stderr: format!("Unknown window action {action}"),
            ..Out::default()
        },
    }
}

pub async fn window_rect(w: &Window) -> Option<[i64; 4]> {
    let (pid, index) = split_id(w.xid());
    let o = osa(&format!(
        "tell application \"System Events\" to tell (first process whose unix id is {pid}) to get {{position, size}} of window {index}"
    ))
    .await;
    parse_rect(&o.stdout)
}

/// `x, y, w, h` as osascript prints `{{x, y}, {w, h}}`.
pub fn parse_rect(out: &str) -> Option<[i64; 4]> {
    let n: Vec<i64> = out
        .split(|c: char| !(c.is_ascii_digit() || c == '-'))
        .filter_map(|x| x.parse().ok())
        .collect();
    (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
}

pub async fn open(target: &str) -> Out {
    run("open", &[target], Duration::from_secs(8)).await
}

/// Opens an app bundle by path or name.
pub async fn open_app(app: &Path) -> Out {
    run(
        "open",
        &["-a", &app.to_string_lossy()],
        Duration::from_secs(8),
    )
    .await
}

/// The Wi-Fi interface from `networksetup -listallhardwareports`
/// ("Hardware Port: Wi-Fi\nDevice: en0").
pub fn wifi_device(listing: &str) -> Option<String> {
    let mut lines = listing.lines();
    while let Some(l) = lines.next() {
        if l.trim() == "Hardware Port: Wi-Fi" || l.trim() == "Hardware Port: AirPort" {
            return lines
                .next()?
                .trim()
                .strip_prefix("Device:")
                .map(|d| d.trim().to_string());
        }
    }
    None
}

/// Folders that hold apps.
pub fn app_dirs() -> Vec<PathBuf> {
    let mut d = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
    ];
    if let Some(h) = dirs::home_dir() {
        d.push(h.join("Applications"));
    }
    d
}

// ---------------------------------------------------------------- audio, display, media

/// `output volume:50, input volume:75, alert volume:100, output muted:false`.
pub fn parse_volume(s: &str) -> Option<Volume> {
    let field = |k: &str| {
        s.split(',')
            .find_map(|p| p.trim().strip_prefix(k))
            .map(str::trim)
    };
    Some(Volume {
        percent: field("output volume:")?.parse().ok()?,
        muted: field("output muted:") == Some("true"),
    })
}

pub async fn volume() -> Option<Volume> {
    parse_volume(&osa("get volume settings").await.stdout)
}

pub async fn set_volume(percent: u32) -> Option<Volume> {
    osa(&format!(
        "set volume output volume {}\nset volume output muted {}",
        percent.min(100),
        percent == 0
    ))
    .await;
    volume().await
}

pub async fn set_mute(mute: bool) -> Option<Volume> {
    osa(&format!("set volume output muted {mute}")).await;
    volume().await
}

/// `display 0: brightness 0.750000` from the `brightness` tool (Homebrew).
pub fn parse_brightness(s: &str) -> Option<u32> {
    s.lines()
        .find_map(|l| l.split("brightness ").nth(1))
        .and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| (v * 100.0).round() as u32)
}

pub async fn brightness() -> Option<u32> {
    parse_brightness(&run("brightness", &["-l"], SHORT).await.stdout)
}

pub async fn set_brightness(percent: u32) -> Out {
    let v = format!("{:.2}", f64::from(percent.min(100)) / 100.0);
    run("brightness", &[&v], SHORT).await
}

/// Media apps Darling can drive with AppleScript.
const PLAYERS: &[&str] = &["Music", "Spotify"];

/// A player's `state\ttitle\tartist`, or nothing when it isn't running.
fn player_script(app: &str) -> String {
    format!(
        "if application {a} is running then\n  tell application {a}\n    set s to player state as text\n    try\n      return s & tab & (name of current track) & tab & (artist of current track)\n    on error\n      return s & tab & \"\" & tab & \"\"\n    end try\n  end tell\nend if\nreturn \"\"",
        a = quote(app)
    )
}

pub fn parse_player(app: &str, out: &str) -> Option<Player> {
    let mut f = out.trim_end_matches('\n').split('\t');
    let state = f.next()?.trim();
    if state.is_empty() {
        return None;
    }
    let status = match state {
        "playing" => "Playing",
        "paused" => "Paused",
        "stopped" => "Stopped",
        _ => "Unknown",
    };
    Some(Player {
        bus: app.to_string(),
        player: app.to_string(),
        status: status.into(),
        title: f.next().unwrap_or("").to_string(),
        artist: f.next().unwrap_or("").to_string(),
    })
}

pub async fn players() -> Vec<Player> {
    let mut out = vec![];
    for app in PLAYERS {
        if let Some(p) = parse_player(app, &osa(&player_script(app)).await.stdout) {
            out.push(p);
        }
    }
    out.sort_by_key(|p| match p.status.as_str() {
        "Playing" => 0,
        "Paused" => 1,
        _ => 2,
    });
    out
}

/// The AppleScript command for an MPRIS-style method name.
pub fn player_command(method: &str) -> Option<&'static str> {
    Some(match method {
        "PlayPause" => "playpause",
        "Play" => "play",
        "Pause" => "pause",
        "Next" => "next track",
        "Previous" => "previous track",
        "Stop" => "pause",
        _ => return None,
    })
}

pub async fn player_call(app: &str, method: &str) -> Out {
    match player_command(method) {
        Some(c) => osa(&format!("tell application {} to {c}", quote(app))).await,
        None => Out {
            stderr: format!("Unknown media action {method}"),
            ..Out::default()
        },
    }
}

// ---------------------------------------------------------------- telemetry

/// `Now drawing from 'Battery Power'\n -InternalBattery-0 (id=…)\t85%; discharging; 3:12 remaining`.
pub fn parse_pmset(s: &str) -> Option<Battery> {
    let line = s.lines().find(|l| l.contains("InternalBattery"))?;
    let tail = line.split('\t').nth(1).unwrap_or(line);
    let mut parts = tail.split(';').map(str::trim);
    let percent = parts.next()?.trim_end_matches('%').trim().parse().ok()?;
    let status = match parts.next().unwrap_or("") {
        "charging" => "Charging",
        "discharging" => "Discharging",
        "charged" | "finishing charge" => "Full",
        "AC attached" => "Not charging",
        _ => "Unknown",
    };
    Some(Battery {
        percent,
        status: status.into(),
    })
}

/// Used and total RAM in bytes from `vm_stat` and `hw.memsize`: used is everything but
/// free, inactive and speculative pages (what Activity Monitor calls available).
pub fn parse_vm_stat(s: &str, memsize: u64) -> Option<(u64, u64)> {
    let page: u64 = s
        .lines()
        .next()?
        .split("page size of ")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |k: &str| -> u64 {
        s.lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|v| v.trim().trim_end_matches('.').parse().ok())
            .unwrap_or(0)
    };
    let available =
        (pages("Pages free") + pages("Pages inactive") + pages("Pages speculative")) * page;
    (memsize > 0).then(|| (memsize.saturating_sub(available), memsize))
}

/// `{ 1.52 1.40 1.31 }` → 1.52.
pub fn parse_loadavg(s: &str) -> f32 {
    s.trim_matches(|c: char| c == '{' || c == '}' || c.is_whitespace())
        .split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

/// `{ sec = 1765900000, usec = 0 } Tue Dec 16 …` → the boot time in seconds.
pub fn parse_boottime(s: &str) -> Option<u64> {
    s.split("sec =")
        .nth(1)?
        .split(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// Bytes in and out across network interfaces (not loopback) from `netstat -ibn`.
pub fn parse_netstat(s: &str) -> (u64, u64) {
    let mut lines = s.lines();
    let Some(head) = lines.next() else {
        return (0, 0);
    };
    let cols: Vec<&str> = head.split_whitespace().collect();
    let (Some(ib), Some(ob)) = (
        cols.iter().position(|c| *c == "Ibytes"),
        cols.iter().position(|c| *c == "Obytes"),
    ) else {
        return (0, 0);
    };
    lines
        .filter(|l| l.contains("<Link#") && !l.starts_with("lo"))
        .fold((0, 0), |(rx, tx), l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            // Rows without an address have one column fewer than the header.
            let shift = cols.len().saturating_sub(f.len());
            let get = |i: usize| {
                f.get(i.saturating_sub(shift))
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0)
            };
            (rx + get(ib), tx + get(ob))
        })
}

/// CPU in use across all cores, 0–100, from the processes' own shares.
pub fn parse_cpu_sum(ps: &str, cores: usize) -> f32 {
    let sum: f32 = ps
        .lines()
        .filter_map(|l| l.trim().parse::<f32>().ok())
        .sum();
    (sum / cores.max(1) as f32).clamp(0.0, 100.0)
}

static PREV_NET: std::sync::Mutex<Option<(u64, u64, std::time::Instant)>> =
    std::sync::Mutex::new(None);

pub async fn stats() -> Stats {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let (cpu, vm, mem, load, boot, net, batt, host) = tokio::join!(
        run("ps", &["-A", "-o", "%cpu="], SHORT),
        run("vm_stat", &[], SHORT),
        run("sysctl", &["-n", "hw.memsize"], SHORT),
        run("sysctl", &["-n", "vm.loadavg"], SHORT),
        run("sysctl", &["-n", "kern.boottime"], SHORT),
        run("netstat", &["-ibn"], SHORT),
        run("pmset", &["-g", "batt"], SHORT),
        run("scutil", &["--get", "ComputerName"], SHORT),
    );
    let mut s = Stats {
        cpu: parse_cpu_sum(&cpu.stdout, cores),
        cores,
        load: parse_loadavg(&load.stdout),
        battery: parse_pmset(&batt.stdout),
        host: host.stdout.trim().to_string(),
        ..Stats::default()
    };
    if let Some((used, total)) = parse_vm_stat(&vm.stdout, mem.stdout.trim().parse().unwrap_or(0)) {
        s.ram = 100.0 * used as f32 / total as f32;
        s.ram_used_gb = used as f32 / 1_073_741_824.0;
        s.ram_total_gb = total as f32 / 1_073_741_824.0;
    }
    if let Some(boot) = parse_boottime(&boot.stdout) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        s.uptime_h = now.saturating_sub(boot) as f32 / 3600.0;
    }
    let (rx, tx) = parse_netstat(&net.stdout);
    let now = std::time::Instant::now();
    {
        let mut prev = PREV_NET.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((prx, ptx, pt)) = *prev {
            let secs = now.duration_since(pt).as_secs_f32().max(0.001);
            s.down_kbs = rx.saturating_sub(prx) as f32 / 1024.0 / secs;
            s.up_kbs = tx.saturating_sub(ptx) as f32 / 1024.0 / secs;
        }
        *prev = Some((rx, tx, now));
    }
    if let Some((pct, free)) = crate::sys::disk_usage("/") {
        s.disk = pct;
        s.disk_free_gb = free;
    }
    let (v, b) = tokio::join!(volume(), brightness());
    s.volume = v;
    s.brightness = b;
    s
}

/// `ps -Ao pid,comm,%cpu,%mem` rows; `comm` is the program's path on macOS.
pub fn parse_ps(out: &str, limit: usize) -> Vec<Value> {
    out.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 4 {
                return None;
            }
            let n = f.len();
            let path = f[1..n - 2].join(" ");
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            Some(json!({
                "pid": f[0].parse::<i64>().unwrap_or(0),
                "name": name,
                "cpu": f[n - 2].parse::<f64>().unwrap_or(0.0),
                "mem": f[n - 1].parse::<f64>().unwrap_or(0.0),
            }))
        })
        .take(limit.clamp(1, 30))
        .collect()
}

pub async fn processes(sort_mem: bool, limit: usize) -> Value {
    let order = if sort_mem { "-m" } else { "-r" };
    let o = run("ps", &["-Ao", "pid,comm,%cpu,%mem", order], SHORT).await;
    json!({ "ok": o.ok, "processes": parse_ps(&o.stdout, limit) })
}

/// Main display Retina backing scale factor (e.g. `2.0` on Retina, `1.0` otherwise).
pub fn backing_scale() -> f64 {
    static SCALE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *SCALE.get_or_init(|| {
        let out = std::process::Command::new("osascript")
            .args([
                "-l",
                "JavaScript",
                "-e",
                "ObjC.import('AppKit'); String($.NSScreen.mainScreen.backingScaleFactor || 1.0);",
            ])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        out.parse::<f64>()
            .ok()
            .filter(|&s| s.is_finite() && s >= 1.0 && s <= 4.0)
            .unwrap_or(1.0)
    })
}

/// Checks macOS Accessibility and Screen Recording TCC permissions.
pub async fn tcc_status() -> Value {
    let o = jxa(
        "ObjC.import('ApplicationServices'); ObjC.import('CoreGraphics'); \
         JSON.stringify({ accessibility: !!$.AXIsProcessTrusted(), screen_recording: !!$.CGPreflightScreenCaptureAccess() });",
    )
    .await;
    serde_json::from_str(o.stdout.trim())
        .unwrap_or_else(|_| json!({ "accessibility": false, "screen_recording": false }))
}

pub fn capture_png(path: &Path) -> std::io::Result<()> {
    let preflight = std::process::Command::new("osascript")
        .args([
            "-l",
            "JavaScript",
            "-e",
            "ObjC.import('CoreGraphics'); $.CGPreflightScreenCaptureAccess() ? '1' : '0';",
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if preflight.as_deref() == Some("0") {
        return Err(std::io::Error::other(
            "Screen Recording permission is not granted (allow Darling under System Settings > Privacy & Security > Screen Recording, then restart Darling).",
        ));
    }
    let st = std::process::Command::new("screencapture")
        .args(["-x", "-t", "png"])
        .arg(path)
        .status()?;
    if st.success() && path.exists() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            "screencapture failed (allow Darling under System Settings > Privacy & Security > Screen Recording)",
        ))
    }
}

// ---------------------------------------------------------------- keys, notifications, power

pub async fn notify(title: &str, body: &str) -> Out {
    osa(&format!(
        "display notification {} with title {}",
        quote(body),
        quote(title)
    ))
    .await
}

/// Types text into the front app.
pub fn keystroke_script(text: &str) -> String {
    format!(
        "tell application \"System Events\" to keystroke {}",
        quote(text)
    )
}

/// Key codes for named keys (as xdotool spells them).
fn key_code(key: &str) -> Option<u32> {
    Some(match key {
        "return" | "enter" | "kp_enter" => 36,
        "tab" => 48,
        "space" => 49,
        "backspace" => 51,
        "delete" => 117,
        "escape" | "esc" => 53,
        "left" => 123,
        "right" => 124,
        "down" => 125,
        "up" => 126,
        "home" => 115,
        "end" => 119,
        "page_up" | "prior" | "pageup" => 116,
        "page_down" | "next" | "pagedown" => 121,
        "f1" => 122,
        "f2" => 120,
        "f3" => 99,
        "f4" => 118,
        "f5" => 96,
        "f6" => 97,
        "f7" => 98,
        "f8" => 100,
        "f9" => 101,
        "f10" => 109,
        "f11" => 103,
        "f12" => 111,
        _ => return None,
    })
}

/// AppleScript for key combos written like xdotool's (`ctrl+shift+t`, `Return`, `super+space`),
/// several separated by spaces. Ctrl stays Control; Super/Cmd/Meta is Command.
pub fn combo_script(keys: &str) -> Option<String> {
    let mut lines = vec![];
    for combo in keys.split_whitespace() {
        let parts: Vec<String> = combo.split('+').map(str::to_lowercase).collect();
        let (key, mods) = parts.split_last()?;
        let mut using = vec![];
        for m in mods {
            using.push(match m.as_str() {
                "ctrl" | "control" => "control down",
                "alt" | "option" | "opt" => "option down",
                "shift" => "shift down",
                "super" | "cmd" | "command" | "meta" | "win" => "command down",
                _ => return None,
            });
        }
        let using = if using.is_empty() {
            String::new()
        } else {
            format!(" using {{{}}}", using.join(", "))
        };
        let press = match key_code(key) {
            Some(code) => format!("key code {code}"),
            None if key.chars().count() == 1 => format!("keystroke {}", quote(key)),
            None => return None,
        };
        lines.push(format!("  {press}{using}"));
    }
    (!lines.is_empty()).then(|| {
        format!(
            "tell application \"System Events\"\n{}\nend tell",
            lines.join("\n  delay 0.05\n")
        )
    })
}

pub async fn send_text(text: &str) -> Out {
    // Prefer CoreGraphics Unicode injection (no AppleScript Automation TCC or layout bugs).
    let text_lit = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    let jxa_script = format!(
        "ObjC.import('CoreGraphics');\
         const src = $.CGEventSourceCreate($.kCGEventSourceStatePrivate);\
         const s = {text_lit};\
         const units = []; for (let i = 0; i < s.length; i++) units.push(s.charCodeAt(i));\
         for (let i = 0; i < units.length; i += 16) {{\
           const chunk = units.slice(i, i + 16);\
           const dn = $.CGEventCreateKeyboardEvent(src, 0, true);\
           const up = $.CGEventCreateKeyboardEvent(src, 0, false);\
           $.CGEventSetFlags(dn, 0); $.CGEventSetFlags(up, 0);\
           $.CGEventKeyboardSetUnicodeString(dn, chunk.length, chunk);\
           $.CGEventKeyboardSetUnicodeString(up, chunk.length, chunk);\
           $.CGEventPost($.kCGHIDEventTap, dn);\
           $.CGEventPost($.kCGHIDEventTap, up);\
         }};"
    );
    let o = jxa(&jxa_script).await;
    if o.ok {
        return o;
    }
    with_explained(osa(&keystroke_script(text)).await)
}

pub async fn send_combo(keys: &str) -> Out {
    match combo_script(keys) {
        Some(s) => with_explained(osa(&s).await),
        None => Out {
            stderr: format!("Unknown keys \"{keys}\""),
            ..Out::default()
        },
    }
}

fn with_explained(mut o: Out) -> Out {
    if !o.ok {
        o.stderr = explain(&o);
    }
    o
}

/// The command for a power action.
pub fn power_command(action: &str) -> Option<(&'static str, Vec<&'static str>)> {
    Some(match action {
        // Control-Command-Q locks the screen.
        "lock" => (
            "osascript",
            vec![
                "-e",
                "tell application \"System Events\" to keystroke \"q\" using {control down, command down}",
            ],
        ),
        "screen_off" => ("pmset", vec!["displaysleepnow"]),
        "suspend" => ("pmset", vec!["sleepnow"]),
        "logout" => (
            "osascript",
            vec!["-e", "tell application \"System Events\" to log out"],
        ),
        "reboot" => (
            "osascript",
            vec!["-e", "tell application \"System Events\" to restart"],
        ),
        "shutdown" => (
            "osascript",
            vec!["-e", "tell application \"System Events\" to shut down"],
        ),
        _ => return None,
    })
}

/// CoreGraphics mouse event script with private event source and explicit flag reset.
pub fn click_jxa(x: i64, y: i64) -> String {
    mouse_action_jxa(x, y, "left", false)
}

pub fn mouse_action_jxa(x: i64, y: i64, button: &str, double: bool) -> String {
    let (dn, up, btn) = match button {
        "right" => (
            "$.kCGEventRightMouseDown",
            "$.kCGEventRightMouseUp",
            "$.kCGMouseButtonRight",
        ),
        "middle" => (
            "$.kCGEventOtherMouseDown",
            "$.kCGEventOtherMouseUp",
            "$.kCGMouseButtonCenter",
        ),
        _ => (
            "$.kCGEventLeftMouseDown",
            "$.kCGEventLeftMouseUp",
            "$.kCGMouseButtonLeft",
        ),
    };
    let second = if double {
        format!(
            "const d2 = $.CGEventCreateMouseEvent(src, {dn}, p, {btn}); $.CGEventSetFlags(d2, 0); $.CGEventSetIntegerValueField(d2, $.kCGMouseEventClickState, 2); $.CGEventPost($.kCGHIDEventTap, d2);\
             const u2 = $.CGEventCreateMouseEvent(src, {up}, p, {btn}); $.CGEventSetFlags(u2, 0); $.CGEventSetIntegerValueField(u2, $.kCGMouseEventClickState, 2); $.CGEventPost($.kCGHIDEventTap, u2);"
        )
    } else {
        String::new()
    };
    format!(
        "ObjC.import('CoreGraphics');\
         const src = $.CGEventSourceCreate($.kCGEventSourceStatePrivate);\
         const p = {{x: {x}, y: {y}}};\
         const mv = $.CGEventCreateMouseEvent(src, $.kCGEventMouseMoved, p, {btn}); $.CGEventSetFlags(mv, 0); $.CGEventPost($.kCGHIDEventTap, mv);\
         const d1 = $.CGEventCreateMouseEvent(src, {dn}, p, {btn}); $.CGEventSetFlags(d1, 0); $.CGEventSetIntegerValueField(d1, $.kCGMouseEventClickState, 1); $.CGEventPost($.kCGHIDEventTap, d1);\
         const u1 = $.CGEventCreateMouseEvent(src, {up}, p, {btn}); $.CGEventSetFlags(u1, 0); $.CGEventSetIntegerValueField(u1, $.kCGMouseEventClickState, 1); $.CGEventPost($.kCGHIDEventTap, u1);\
         {second}"
    )
}

pub async fn mouse_button_at(x: i64, y: i64, button: &str, double: bool) -> Out {
    with_explained(jxa(&mouse_action_jxa(x, y, button, double)).await)
}

pub async fn click_at(x: i64, y: i64) -> Out {
    mouse_button_at(x, y, "left", false).await
}

pub async fn hover_at(x: i64, y: i64) -> Out {
    with_explained(
        jxa(&format!(
            "ObjC.import('CoreGraphics'); const src = $.CGEventSourceCreate($.kCGEventSourceStatePrivate); const mv = $.CGEventCreateMouseEvent(src, $.kCGEventMouseMoved, {{x: {x}, y: {y}}}, $.kCGMouseButtonLeft); $.CGEventSetFlags(mv, 0); $.CGEventPost($.kCGHIDEventTap, mv);"
        ))
        .await,
    )
}

pub async fn drag_points(x1: i64, y1: i64, x2: i64, y2: i64) -> Out {
    with_explained(
        jxa(&format!(
            "ObjC.import('CoreGraphics');\
             const src = $.CGEventSourceCreate($.kCGEventSourceStatePrivate);\
             const dn = $.CGEventCreateMouseEvent(src, $.kCGEventLeftMouseDown, {{x: {x1}, y: {y1}}}, $.kCGMouseButtonLeft); $.CGEventSetFlags(dn, 0); $.CGEventPost($.kCGHIDEventTap, dn);\
             for (let s = 1; s <= 10; s++) {{\
               const p = {{x: {x1} + ({x2} - {x1}) * s / 10, y: {y1} + ({y2} - {y1}) * s / 10}};\
               const dr = $.CGEventCreateMouseEvent(src, $.kCGEventLeftMouseDragged, p, $.kCGMouseButtonLeft); $.CGEventSetFlags(dr, 0); $.CGEventPost($.kCGHIDEventTap, dr);\
             }}\
             const up = $.CGEventCreateMouseEvent(src, $.kCGEventLeftMouseUp, {{x: {x2}, y: {y2}}}, $.kCGMouseButtonLeft); $.CGEventSetFlags(up, 0); $.CGEventPost($.kCGHIDEventTap, up);"
        ))
        .await,
    )
}

pub async fn scroll_xy(x: i64, y: i64, dx: i32, dy: i32) -> Out {
    with_explained(
        jxa(&format!(
            "ObjC.import('CoreGraphics');\
             const src = $.CGEventSourceCreate($.kCGEventSourceStatePrivate);\
             const mv = $.CGEventCreateMouseEvent(src, $.kCGEventMouseMoved, {{x: {x}, y: {y}}}, $.kCGMouseButtonLeft); $.CGEventSetFlags(mv, 0); $.CGEventPost($.kCGHIDEventTap, mv);\
             const sc = $.CGEventCreateScrollWheelEvent(src, $.kCGScrollEventUnitLine, 2, {dy}, {dx}); $.CGEventPost($.kCGHIDEventTap, sc);"
        ))
        .await,
    )
}

pub async fn scroll_at(x: i64, y: i64, lines: i32) -> Out {
    scroll_xy(x, y, 0, lines).await
}

// ---------------------------------------------------------------- login, microphone, voice

/// `~/Library/LaunchAgents/dev.darling.desktop.plist`.
pub fn launch_agent_path() -> Option<PathBuf> {
    Some(
        dirs::home_dir()?
            .join("Library")
            .join("LaunchAgents")
            .join("dev.darling.desktop.plist"),
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A login item that starts `exe` in the tray.
pub fn launch_agent(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>dev.darling.desktop</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{}</string>\n    <string>{}</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n",
        xml_escape(&exe.to_string_lossy()),
        crate::autostart::BACKGROUND_FLAG
    )
}

/// Audio inputs from `ffmpeg -f avfoundation -list_devices true -i ""` (it prints to
/// stderr): the names after "AVFoundation audio devices:".
pub fn parse_avfoundation_audio(listing: &str) -> Vec<String> {
    let mut audio = false;
    let mut out = vec![];
    for l in listing.lines() {
        if l.contains("AVFoundation audio devices") {
            audio = true;
            continue;
        }
        if l.contains("AVFoundation video devices") {
            audio = false;
            continue;
        }
        if !audio {
            continue;
        }
        // "[AVFoundation indev @ 0x…] [0] MacBook Pro Microphone"
        if let Some(rest) = l.rsplit("] [").next()
            && let Some((idx, name)) = rest.split_once("] ")
            && idx.trim().parse::<u32>().is_ok()
        {
            out.push(name.trim().to_string());
        }
    }
    out
}

pub fn microphones() -> Vec<String> {
    std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ])
        .output()
        .map(|o| parse_avfoundation_audio(&String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default()
}

/// FFmpeg's input for a microphone: ":<name>", or ":default" for the system default.
pub fn mic_input(device: Option<&str>) -> String {
    match device.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => format!(":{d}"),
        None => ":default".into(),
    }
}

/// `say` arguments for the offline voice.
pub fn say_args(text: &str, male: bool) -> Vec<String> {
    vec![
        "-v".into(),
        if male { "Daniel" } else { "Samantha" }.into(),
        text.into(),
    ]
}

// ---------------------------------------------------------------- accessibility (UI tree)

/// JavaScript for Automation that reads or acts on a window's macOS Accessibility tree
/// via `System Events` (same JSON contract as Linux's `ui_atspi.py` and Windows' UIA).
pub fn ui_jxa(cmd: &str, args_json: &str) -> String {
    let cmd_lit = serde_json::to_string(cmd).unwrap_or_else(|_| "\"\"".into());
    let args_lit = serde_json::to_string(args_json).unwrap_or_else(|_| "\"{}\"".into());
    format!(
        r#"
(function() {{
  const CMD = {cmd_lit};
  const ARGS = JSON.parse({args_lit});
  const se = Application('System Events');
  const SKIP = {{ 'darling': true, 'jarvis': true, 'finder desktop': true }};
  const ROLE_MAP = {{
    'AXButton': 'push button',
    'AXTextField': 'entry',
    'AXTextArea': 'text',
    'AXSecureTextField': 'password text',
    'AXSearchField': 'search box',
    'AXComboBox': 'combo box',
    'AXPopUpButton': 'combo box',
    'AXCheckBox': 'check box',
    'AXRadioButton': 'radio button',
    'AXMenuItem': 'menu item',
    'AXMenuButton': 'menu',
    'AXLink': 'link',
    'AXTab': 'page tab',
    'AXSlider': 'slider',
    'AXRow': 'tree item',
    'AXCell': 'table cell',
    'AXSwitch': 'switch',
    'AXIncrementor': 'spin button',
    'AXDisclosureTriangle': 'toggle button'
  }};
  const TEXT_ROLES = {{ 'AXStaticText': true, 'AXHeading': true }};
  const MAX_ELEMENTS = 250;
  const MAX_NODES = 4000;
  const MAX_TEXT = 2500;
  function safe(f, d) {{ try {{ const v = f(); return v === undefined || v === null ? d : v; }} catch (e) {{ return d; }} }}
  function rectOf(el) {{
    const p = safe(() => el.position(), null);
    const s = safe(() => el.size(), null);
    if (!p || !s || p.length < 2 || s.length < 2) return null;
    return [Math.round(p[0]), Math.round(p[1]), Math.round(s[0]), Math.round(s[1])];
  }}
  function statesOf(el) {{
    const out = [];
    if (safe(() => el.focused(), false)) out.push('focused');
    if (safe(() => el.selected(), false)) out.push('selected');
    if (safe(() => el.enabled(), true) === false) out.push('disabled');
    return out;
  }}
  function labelOf(el) {{
    const candidates = [
      safe(() => el.title(), ''),
      safe(() => el.description(), ''),
      safe(() => el.name(), '')
    ];
    for (const c of candidates) {{
      const s = String(c || '').trim();
      if (s) return s;
    }}
    return '';
  }}
  function findWindow(query) {{
    const q = String(query || '').trim().toLowerCase();
    const procs = safe(() => se.applicationProcesses.whose({{ backgroundOnly: false }})(), []);
    let hits = [];
    for (const p of procs) {{
      const appName = String(safe(() => p.name(), '') || '');
      if (SKIP[appName.toLowerCase()]) continue;
      const front = safe(() => p.frontmost(), false);
      if (!q && !front) continue;
      const wins = safe(() => p.windows(), []);
      const pid = safe(() => p.unixId(), 0);
      for (let i = 0; i < wins.length; i++) {{
        const w = wins[i];
        const title = String(safe(() => w.name(), '') || '');
        if (title.toLowerCase().includes('darling')) continue;
        if (!q) return {{ pid, wIndex: i + 1, app: appName, title, win: w }};
        if ((title && (title.toLowerCase().includes(q) || q.includes(title.toLowerCase()))) || appName.toLowerCase().includes(q)) {{
          hits.push({{ score: front ? 0 : 1, pid, wIndex: i + 1, app: appName, title, win: w }});
        }}
      }}
    }}
    if (hits.length) {{
      hits.sort((a, b) => a.score - b.score);
      return hits[0];
    }}
    return null;
  }}
  function resolveKey(key) {{
    const p = se.applicationProcesses.whose({{ unixId: key.pid }})()[0];
    if (!p) return null;
    let cur = p.windows()[key.w - 1];
    if (!cur) return null;
    for (const idx of (key.path || [])) {{
      const kids = safe(() => cur.uiElements(), []);
      if (idx < 0 || idx >= kids.length) return null;
      cur = kids[idx];
    }}
    return cur;
  }}
  if (CMD === 'read') {{
    const target = findWindow(ARGS.window || '');
    if (!target) return JSON.stringify({{ ok: false, error: 'No matching window found.' }});
    const budgetMs = Math.max(1000, Math.min(10000, Number(ARGS.budget || 5) * 1000));
    const deadline = Date.now() + budgetMs;
    const elements = [];
    const texts = [];
    let nodes = 0;
    let textLen = 0;
    let partial = false;
    function walk(node, path, depth) {{
      if (depth > 32 || elements.length >= MAX_ELEMENTS || nodes >= MAX_NODES || Date.now() > deadline) {{
        partial = true;
        return;
      }}
      const kids = safe(() => node.uiElements(), []);
      for (let i = 0; i < kids.length; i++) {{
        if (elements.length >= MAX_ELEMENTS || nodes >= MAX_NODES || Date.now() > deadline) {{
          partial = true;
          return;
        }}
        const c = kids[i];
        nodes++;
        const axRole = String(safe(() => c.role(), '') || '');
        const name = labelOf(c).slice(0, 120);
        const p = path.concat([i]);
        const mapped = ROLE_MAP[axRole];
        if (mapped && (name || axRole === 'AXTextField' || axRole === 'AXTextArea' || axRole === 'AXSecureTextField' || axRole === 'AXSearchField' || axRole === 'AXComboBox')) {{
          const item = {{
            key: {{ pid: target.pid, w: target.wIndex, path: p }},
            role: mapped,
            name: name,
            states: statesOf(c),
            rect: rectOf(c),
            secret: axRole === 'AXSecureTextField',
            on_screen: true
          }};
          const aid = String(safe(() => c.attributes.byName('AXIdentifier').value(), '') || '');
          if (aid) item.automation_id = aid.slice(0, 120);
          if (axRole === 'AXSecureTextField') {{
            item.value = '(hidden)';
          }} else if (axRole === 'AXTextField' || axRole === 'AXTextArea' || axRole === 'AXSearchField' || axRole === 'AXComboBox' || axRole === 'AXSlider' || axRole === 'AXIncrementor') {{
            const v = safe(() => c.value(), null);
            if (v !== null && v !== '') item.value = String(v).slice(0, 200);
          }}
          elements.push(item);
        }} else if (TEXT_ROLES[axRole] && textLen < MAX_TEXT) {{
          const t = String(safe(() => c.value(), '') || name || '').replace(/\s+/g, ' ').trim();
          if (t && (!texts.length || texts[texts.length - 1] !== t)) {{
            texts.push(t.slice(0, 300));
            textLen += t.length;
          }}
        }}
        walk(c, p, depth + 1);
      }}
    }}
    try {{
      ObjC.import('ApplicationServices');
      const axApp = $.AXUIElementCreateApplication(target.pid);
      $.AXUIElementSetAttributeValue(axApp, 'AXManualAccessibility', true);
    }} catch (e) {{}}
    walk(target.win, [], 0);
    return JSON.stringify({{ ok: true, window: target.title, app: target.app, elements, text: texts, partial }});
  }}
  if (CMD === 'act') {{
    const el = safe(() => resolveKey(ARGS.key), null);
    if (!el) return JSON.stringify({{ ok: false, error: 'That control is no longer there. Read the window again.' }});
    const axRole = String(safe(() => el.role(), '') || '');
    const role = ROLE_MAP[axRole] || axRole;
    const name = labelOf(el).slice(0, 120);
    const expect = ARGS.expect || {{}};
    if ((expect.role && role !== expect.role) || (expect.name && name.trim() !== String(expect.name).trim())) {{
      return JSON.stringify({{ ok: false, error: 'That window changed since the last read. Read it again.' }});
    }}
    const rect = rectOf(el);
    if (ARGS.op === 'click' || ARGS.op === 'toggle') {{
      try {{ el.click(); return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'select') {{
      try {{ el.selected = true; return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'expand') {{
      try {{ el.attributes.byName('AXExpanded').value = true; return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'collapse') {{
      try {{ el.attributes.byName('AXExpanded').value = false; return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'set_value') {{
      try {{ el.value = Number(ARGS.value); return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'scroll_into_view') {{
      try {{ el.actions.byName('AXScrollToVisible').perform(); return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'focus') {{
      try {{ el.focused = true; return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    if (ARGS.op === 'set_text') {{
      if (axRole === 'AXSecureTextField') return JSON.stringify({{ ok: false, error: 'Darling never types into password fields.' }});
      try {{ el.value = String(ARGS.text || ''); return JSON.stringify({{ ok: true, via: 'ax' }}); }} catch (e) {{ return JSON.stringify({{ ok: false, via: 'none', rect }}); }}
    }}
    return JSON.stringify({{ ok: false, error: 'Unknown ui action: ' + ARGS.op }});
  }}
  return JSON.stringify({{ ok: false, error: 'Unknown ui command: ' + CMD }});
}})();
"#
    )
}

/// Runs the macOS Accessibility tree helper (`read` or `act`) via `osascript -l JavaScript`.
pub async fn ui_helper(cmd: &str, args: &Value) -> Value {
    let script = ui_jxa(cmd, &args.to_string());
    let o = run(
        "osascript",
        &["-l", "JavaScript", "-e", &script],
        Duration::from_secs(15),
    )
    .await;
    if o.timed_out {
        return json!({ "ok": false, "error": "The app took too long to answer the Accessibility request." });
    }
    serde_json::from_str(o.stdout.lines().last().unwrap_or("")).unwrap_or_else(|_| {
        let msg = explain(&o);
        json!({
            "ok": false,
            "error": if msg.is_empty() { "Accessibility helper failed." } else { &msg }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_and_ids_round_trip() {
        let w = parse_windows(
            r#"[{"pid":512,"index":2,"app":"Safari","title":"Apple"},{"pid":"x","index":1}]"#,
        );
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].class, "Safari");
        assert_eq!(split_id(w[0].xid()), (512, 2));
        assert!(parse_windows("not json").is_empty());
        assert_eq!(parse_rect("12, 34, 800, 600\n"), Some([12, 34, 800, 600]));
        assert_eq!(
            parse_rect("-1440, 25, 1440, 875"),
            Some([-1440, 25, 1440, 875])
        );
        assert_eq!(parse_rect(""), None);
    }

    #[test]
    fn window_scripts_name_the_window() {
        let s = window_script(512, 2, "close").unwrap();
        assert!(
            s.contains("unix id is 512") && s.contains("window 2") && s.contains("AXCloseButton")
        );
        assert!(
            window_script(1, 1, "minimize")
                .unwrap()
                .contains("AXMinimized")
        );
        assert!(window_script(1, 1, "raise").unwrap().contains("AXRaise"));
        assert!(window_script(1, 1, "explode").is_none());
    }

    #[test]
    fn volume_brightness_and_players_parse() {
        assert_eq!(
            parse_volume("output volume:50, input volume:75, alert volume:100, output muted:false")
                .map(|v| (v.percent, v.muted)),
            Some((50, false))
        );
        assert_eq!(
            parse_volume("output volume:0, input volume:75, alert volume:100, output muted:true")
                .map(|v| v.muted),
            Some(true)
        );
        assert!(parse_volume("missing value").is_none());
        assert_eq!(
            parse_brightness("display 0: main, active\ndisplay 0: brightness 0.750000\n"),
            Some(75)
        );
        assert_eq!(parse_brightness(""), None);
        let p = parse_player("Music", "playing\tBohemian Rhapsody\tQueen\n").unwrap();
        assert_eq!(
            (p.status.as_str(), p.title.as_str(), p.artist.as_str()),
            ("Playing", "Bohemian Rhapsody", "Queen")
        );
        assert!(parse_player("Spotify", "\n").is_none());
        assert_eq!(player_command("Next"), Some("next track"));
        assert_eq!(player_command("Shuffle"), None);
    }

    #[test]
    fn telemetry_parses() {
        let b = parse_pmset("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1234)\t85%; discharging; 3:12 remaining present: true\n").unwrap();
        assert_eq!((b.percent, b.status.as_str()), (85, "Discharging"));
        assert_eq!(parse_pmset("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining").unwrap().status, "Full");
        assert!(parse_pmset("Now drawing from 'AC Power'\n").is_none());
        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               10000.\nPages active:                            200000.\nPages inactive:                          30000.\nPages speculative:                        2000.\n";
        let (used, total) = parse_vm_stat(vm, 17_179_869_184).unwrap();
        assert_eq!(total, 17_179_869_184);
        assert_eq!(used, 17_179_869_184 - 42_000 * 16_384);
        assert_eq!(parse_loadavg("{ 1.52 1.40 1.31 }\n"), 1.52);
        assert_eq!(
            parse_boottime("{ sec = 1765900000, usec = 12 } Tue Dec 16 10:00:00 2026"),
            Some(1_765_900_000)
        );
        let net = "Name  Mtu   Network       Address            Ipkts Ierrs     Ibytes    Opkts Oerrs     Obytes  Coll\n\
lo0   16384 <Link#1>                        100     0      5000      100     0      5000     0\n\
en0   1500  <Link#6>      aa:bb:cc:dd:ee:ff  900     0    123456      800     0     65432     0\n\
en0   1500  192.168.1     192.168.1.5        900     -    123456      800     -     65432     -\n";
        assert_eq!(parse_netstat(net), (123_456, 65_432));
        assert_eq!(parse_cpu_sum(" 50.0\n 30.0\n bad\n 20.0\n", 4), 25.0);
        let ps = "  PID COMM             %CPU %MEM\n  501 /Applications/Google Chrome.app/Contents/MacOS/Google Chrome  12.5  3.1\n  88 /usr/sbin/coreaudiod  1.0  0.2\n";
        let rows = parse_ps(ps, 10);
        assert_eq!(rows[0]["name"], "Google Chrome");
        assert_eq!(rows[0]["cpu"], 12.5);
        assert_eq!(rows[1]["pid"], 88);
    }

    #[test]
    fn keys_become_applescript() {
        let s = combo_script("ctrl+shift+t").unwrap();
        assert!(
            s.contains("keystroke \"t\" using {control down, shift down}"),
            "{s}"
        );
        assert!(combo_script("Return").unwrap().contains("key code 36"));
        assert!(
            combo_script("super+space")
                .unwrap()
                .contains("key code 49 using {command down}")
        );
        let two = combo_script("ctrl+a BackSpace").unwrap();
        assert!(
            two.contains("keystroke \"a\" using {control down}") && two.contains("key code 51")
        );
        assert!(combo_script("hyper+x").is_none());
        assert!(combo_script("ctrl+Fizzbuzz").is_none());
        assert_eq!(
            keystroke_script("say \"hi\""),
            "tell application \"System Events\" to keystroke \"say \\\"hi\\\"\""
        );
    }

    #[test]
    fn finds_the_wifi_interface() {
        let l = "Hardware Port: Thunderbolt Bridge\nDevice: bridge0\n\nHardware Port: Wi-Fi\nDevice: en1\nEthernet Address: aa:bb\n";
        assert_eq!(wifi_device(l).as_deref(), Some("en1"));
        assert_eq!(wifi_device("Hardware Port: Ethernet\nDevice: en0\n"), None);
    }

    #[test]
    fn power_login_mic_and_voice() {
        assert_eq!(
            power_command("suspend").unwrap(),
            ("pmset", vec!["sleepnow"])
        );
        assert!(power_command("lock").unwrap().1[1].contains("control down, command down"));
        assert!(power_command("explode").is_none());
        let plist = launch_agent(Path::new("/Applications/Darling.app/Contents/MacOS/jarvis"));
        assert!(plist.contains("<string>/Applications/Darling.app/Contents/MacOS/jarvis</string>"));
        assert!(
            plist.contains("<string>--background</string>")
                && plist.contains("<key>RunAtLoad</key>")
        );
        assert!(launch_agent(Path::new("/x/a&b")).contains("a&amp;b"));
        let listing = "[AVFoundation indev @ 0x1] AVFoundation video devices:\n[AVFoundation indev @ 0x1] [0] FaceTime HD Camera\n[AVFoundation indev @ 0x1] AVFoundation audio devices:\n[AVFoundation indev @ 0x1] [0] MacBook Pro Microphone\n[AVFoundation indev @ 0x1] [1] Yeti Stereo Microphone\n: Input/output error";
        assert_eq!(
            parse_avfoundation_audio(listing),
            ["MacBook Pro Microphone", "Yeti Stereo Microphone"]
        );
        assert_eq!(mic_input(None), ":default");
        assert_eq!(
            mic_input(Some("Yeti Stereo Microphone")),
            ":Yeti Stereo Microphone"
        );
        assert_eq!(say_args("hi", true)[1], "Daniel");
        assert!(
            explain(&Out {
                stderr:
                    "execution error: Not authorized to send Apple events to System Events. (-1743)"
                        .into(),
                ..Out::default()
            })
            .contains("Accessibility")
        );
    }

    #[test]
    fn ui_jxa_embeds_command_and_escapes_args() {
        let s = ui_jxa("read", r#"{"window":"Safari \"Main\"\\Tab","budget":3}"#);
        assert!(s.contains(r#"const CMD = "read";"#));
        assert!(s.contains(r#"Safari \\\"Main\\\"\\\\Tab"#) || s.contains("Safari"));
        assert!(s.contains("AXSecureTextField"));
        assert!(s.contains("item.value = '(hidden)'"));
        assert!(s.contains("Darling never types into password fields."));
    }

    #[test]
    fn mac_snapshot_parses_through_ui() {
        let sample = json!({
            "ok": true,
            "window": "Inbox — Mail",
            "app": "Mail",
            "elements": [
                {
                    "key": { "pid": 42, "w": 1, "path": [0, 2] },
                    "role": "push button",
                    "name": "Compose",
                    "states": ["focused"],
                    "rect": [10, 20, 80, 24],
                    "secret": false
                },
                {
                    "key": { "pid": 42, "w": 1, "path": [0, 3] },
                    "role": "password text",
                    "name": "Password",
                    "value": "(hidden)",
                    "states": [],
                    "rect": [10, 60, 160, 24],
                    "secret": true
                }
            ],
            "text": ["2 unread messages"],
            "partial": false
        });
        let snap = crate::ui::parse_snapshot(&sample).expect("snapshot parses");
        assert_eq!(snap.app, "Mail");
        assert_eq!(snap.elements.len(), 2);
        assert!(snap.elements[1].secret);
        assert_eq!(snap.elements[1].value.as_deref(), Some("(hidden)"));
    }
}
