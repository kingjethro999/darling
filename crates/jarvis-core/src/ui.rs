//! Working inside other apps: read a window's controls through the accessibility tree and
//! click, type and focus them by id.
//!
//! The approach Google's answer on Skydive called "accessibility first, vision second", and
//! EricTechPro's `read_window` / `act_in_app` without its Linux gap: on Linux the AT-SPI bus
//! (through a small Python helper on PyGObject, which Ubuntu ships), on Windows UI
//! Automation (through PowerShell), and on macOS System Events Accessibility (through JXA). The model sees a compact indexed list, `[3] button
//! "Save"`, and acts by id, so it never guesses pixel coordinates; Darling keeps each
//! control's real handle and checks it is still the same control before acting. Every
//! action reads the window again, so the model sees what actually happened. When an app
//! shows no controls (a canvas, a game, Chromium with accessibility off) the fallback is
//! `look_at_screen` plus a click at a point on a 0–1000 grid.

use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Element {
    /// The number the model uses (1-based, per read).
    pub id: usize,
    /// The platform handle: AT-SPI {pid, w, path}, UIA {hwnd, rid}, or OCR {ocr: true, rect}.
    pub key: Value,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub states: Vec<String>,
    /// Screen rectangle: x, y, width, height.
    pub rect: Option<[i64; 4]>,
    pub secret: bool,
    pub automation_id: Option<String>,
    pub class_name: Option<String>,
    pub actions: Vec<String>,
    pub on_screen: bool,
    pub ocr: bool,
}

impl Element {
    pub fn center(&self) -> Option<(i64, i64)> {
        self.rect
            .filter(|r| r[2] > 0 && r[3] > 0)
            .map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2))
    }

    pub fn selector(&self) -> Selector {
        Selector {
            role: self.role.clone(),
            automation_id: self.automation_id.clone(),
            name: (!self.name.is_empty()).then(|| self.name.clone()),
            rect_hint: self.rect,
        }
    }
}

/// Multi-attribute selector used to re-resolve a control if its platform handle goes stale.
#[derive(Clone, Debug, Default)]
pub struct Selector {
    pub role: String,
    pub automation_id: Option<String>,
    pub name: Option<String>,
    pub rect_hint: Option<[i64; 4]>,
}

/// Simple case-insensitive `*` / `?` glob matcher for selectors and `wait_for`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut match_i) = (0usize, 0usize, None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_i = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            match_i += 1;
            ti = match_i;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn rect_distance(a: Option<[i64; 4]>, b: Option<[i64; 4]>) -> i64 {
    match (a, b) {
        (Some(x), Some(y)) => {
            let (ax, ay) = (x[0] + x[2] / 2, x[1] + x[3] / 2);
            let (bx, by) = (y[0] + y[2] / 2, y[1] + y[3] / 2);
            (ax - bx).abs() + (ay - by).abs()
        }
        _ => i64::MAX / 2,
    }
}

/// Finds the best matching element in `snap` for a resilient `Selector`.
pub fn match_selector<'a>(snap: &'a Snapshot, sel: &Selector) -> Option<&'a Element> {
    if let Some(aid) = sel.automation_id.as_deref().filter(|s| !s.is_empty()) {
        let mut by_aid: Vec<&Element> = snap
            .elements
            .iter()
            .filter(|e| e.automation_id.as_deref() == Some(aid))
            .filter(|e| sel.role.is_empty() || e.role == sel.role)
            .collect();
        if !by_aid.is_empty() {
            by_aid.sort_by_key(|e| rect_distance(e.rect, sel.rect_hint));
            return Some(by_aid[0]);
        }
    }
    if let Some(name) = sel.name.as_deref().filter(|s| !s.is_empty()) {
        let mut by_name: Vec<&Element> = snap
            .elements
            .iter()
            .filter(|e| sel.role.is_empty() || e.role == sel.role)
            .filter(|e| glob_match(name, &e.name))
            .collect();
        if !by_name.is_empty() {
            by_name.sort_by_key(|e| rect_distance(e.rect, sel.rect_hint));
            return Some(by_name[0]);
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub window: String,
    pub app: String,
    pub elements: Vec<Element>,
    pub text: Vec<String>,
    pub partial: bool,
}

fn rect_of(v: &Value) -> Option<[i64; 4]> {
    let a = v.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let n: Vec<i64> = a
        .iter()
        .filter_map(|x| x.as_f64().map(|f| f as i64))
        .collect();
    (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
}

/// Reads the helper's JSON (same shape from AT-SPI and UI Automation).
pub fn parse_snapshot(v: &Value) -> Result<Snapshot, String> {
    if v["ok"] != json!(true) {
        return Err(v["error"]
            .as_str()
            .unwrap_or("Couldn't read that window.")
            .to_string());
    }
    let elements = v["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, e)| Element {
            id: i + 1,
            key: e["key"].clone(),
            role: e["role"].as_str().unwrap_or("").to_string(),
            name: e["name"].as_str().unwrap_or("").trim().to_string(),
            value: e["value"].as_str().map(str::to_string),
            states: e["states"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect(),
            rect: rect_of(&e["rect"]),
            secret: e["secret"] == json!(true),
            automation_id: e["automation_id"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            class_name: e["class_name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            actions: e["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect(),
            on_screen: e["on_screen"].as_bool().unwrap_or(true),
            ocr: e["ocr"] == json!(true) || e.pointer("/key/ocr") == Some(&json!(true)),
        })
        .collect();
    Ok(Snapshot {
        window: v["window"].as_str().unwrap_or("").to_string(),
        app: v["app"].as_str().unwrap_or("").to_string(),
        elements,
        text: v["text"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_string))
            .collect(),
        partial: v["partial"] == json!(true),
    })
}

fn clip(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    if s.chars().count() <= max {
        return s;
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// The compact listing the model reads: one control per line (collapsing consecutive
/// identical `(role, name)` entries with `×N`), then visible text.
pub fn render(s: &Snapshot, max_chars: usize) -> String {
    let mut out = format!("Window: {} ({})\n", clip(&s.window, 100), s.app);
    let mut i = 0;
    while i < s.elements.len() {
        let e = &s.elements[i];
        let mut run = 1usize;
        if e.value.is_none() && e.states.is_empty() && !e.ocr {
            while i + run < s.elements.len() {
                let n = &s.elements[i + run];
                if n.role == e.role
                    && n.name == e.name
                    && n.value.is_none()
                    && n.states.is_empty()
                    && !n.ocr
                {
                    run += 1;
                } else {
                    break;
                }
            }
        }
        let mut line = if run >= 3 {
            let last = &s.elements[i + run - 1];
            format!(
                "[{}..{}] {} \"{}\" ×{run}",
                e.id,
                last.id,
                e.role,
                clip(&e.name, 70)
            )
        } else {
            run = 1;
            format!("[{}] {} \"{}\"", e.id, e.role, clip(&e.name, 70))
        };
        if let Some(v) = &e.value {
            line.push_str(&format!(" = \"{}\"", clip(v, 80)));
        }
        if !e.states.is_empty() {
            line.push_str(&format!(" ({})", e.states.join(", ")));
        }
        if !e.on_screen {
            line.push_str(" (offscreen)");
        }
        line.push('\n');
        if out.len() + line.len() > max_chars {
            out.push_str("… more controls: read again after scrolling, or narrow the window\n");
            break;
        }
        out.push_str(&line);
        i += run;
    }
    if !s.text.is_empty() {
        let text = clip(
            &s.text.join(" · "),
            max_chars.saturating_sub(out.len()).min(2_000),
        );
        if !text.is_empty() {
            out.push_str(&format!("Text: {text}\n"));
        }
    }
    if s.elements.len() < 3 {
        out.push_str(&format!("Note: {}\n", FEW_CONTROLS));
    }
    out
}

const FEW_CONTROLS: &str = "this app shows few or no controls to the accessibility tree (a canvas, a game, or a Chromium/Electron app with accessibility off). Use look_at_screen to find what you need, then click_at. On GNOME, Chromium and Electron apps expose controls after `gsettings set org.gnome.desktop.interface toolkit-accessibility true` and an app restart (ask the user first).";

/// Clicks that can spend money, send something, destroy data or end a session: always
/// shown to the user first, autopilot or not (Skydive's "safety pause"; EricTechPro asks
/// before any click that could delete, pay, send or sign out).
pub fn risky(label: &str) -> Option<&'static str> {
    let l = label.to_lowercase();
    const RULES: &[(&[&str], &str)] = &[
        (
            &[
                "pay",
                "purchase",
                "buy",
                "checkout",
                "check out",
                "place order",
                "order now",
                "subscribe",
                "donate",
                "transfer",
                "book now",
                "reserve",
                "confirm booking",
                "confirm purchase",
                "add card",
            ],
            "This may spend money.",
        ),
        (
            &[
                "send",
                "submit",
                "post",
                "publish",
                "tweet",
                "reply all",
                "share",
                "invite",
            ],
            "This sends or publishes something to other people.",
        ),
        (
            &[
                "delete",
                "remove",
                "erase",
                "discard",
                "trash",
                "empty",
                "uninstall",
                "format",
                "factory reset",
                "reset",
                "wipe",
                "overwrite",
                "revoke",
            ],
            "This may delete or change data for good.",
        ),
        (
            &[
                "sign out",
                "log out",
                "logout",
                "sign off",
                "close account",
                "deactivate",
            ],
            "This ends a session or affects an account.",
        ),
    ];
    let words: Vec<&str> = l
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for (triggers, why) in RULES {
        for t in *triggers {
            let hit = if t.contains(' ') {
                l.contains(t)
            } else {
                words.iter().any(|w| w == t)
            };
            if hit {
                return Some(why);
            }
        }
    }
    None
}

/// A point on the 0–1000 grid → screen pixels.
pub fn grid_to_screen(x: f64, y: f64, width: u32, height: u32) -> (i64, i64) {
    let x = x.clamp(0.0, 1000.0) / 1000.0 * width as f64;
    let y = y.clamp(0.0, 1000.0) / 1000.0 * height as f64;
    (x.round() as i64, y.round() as i64)
}

// ------------------------------------------------------------------ platform helpers

#[cfg(not(any(windows, target_os = "macos")))]
const ATSPI_HELPER: &str = include_str!("ui_atspi.py");

#[cfg(not(any(windows, target_os = "macos")))]
fn helper_path() -> std::path::PathBuf {
    let dir = dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("darling");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("ui_atspi-{}.py", env!("CARGO_PKG_VERSION")));
    if std::fs::read_to_string(&path).ok().as_deref() != Some(ATSPI_HELPER) {
        let _ = std::fs::write(&path, ATSPI_HELPER);
    }
    path
}

#[cfg(not(any(windows, target_os = "macos")))]
async fn helper(cmd: &str, args: &Value) -> Value {
    let path = helper_path();
    let o = crate::sys::run(
        "python3",
        &[&path.to_string_lossy(), cmd, &args.to_string()],
        Duration::from_secs(12),
    )
    .await;
    if o.timed_out {
        return json!({ "ok": false, "error": "The app took too long to answer the accessibility request." });
    }
    serde_json::from_str(o.stdout.lines().last().unwrap_or("")).unwrap_or_else(|_| {
        json!({ "ok": false, "error": format!("Accessibility helper failed: {}", o.stderr.lines().rev().find(|l| !l.contains("WARNING")).unwrap_or("python3 with PyGObject (python3-gi, gir1.2-atspi-2.0) is needed")) })
    })
}

/// macOS: System Events Accessibility tree via JavaScript for Automation (`osascript`).
#[cfg(target_os = "macos")]
async fn helper(cmd: &str, args: &Value) -> Value {
    crate::mac::ui_helper(cmd, args).await
}

#[cfg(windows)]
async fn helper(cmd: &str, args: &Value) -> Value {
    let script = crate::win::uia_script(cmd, &args.to_string());
    let o = crate::win::ps(&script, Duration::from_secs(15)).await;
    if o.timed_out {
        return json!({ "ok": false, "error": "The app took too long to answer UI Automation." });
    }
    serde_json::from_str(o.stdout.lines().last().unwrap_or("")).unwrap_or_else(|_| {
        json!({ "ok": false, "error": format!("UI Automation failed: {}", o.stderr.lines().next().unwrap_or("no output")) })
    })
}

/// Reads a window (the front one, or the best match for `window`).
pub async fn read(window: Option<&str>) -> Result<Snapshot, String> {
    let target = match window.map(str::trim).filter(|w| !w.is_empty()) {
        Some(w) => w.to_string(),
        // The X11 front window's title picks the right AT-SPI frame even when the
        // accessibility tree's own "active" flag is stale.
        None => crate::sys::active_window().await.1,
    };
    let v = helper("read", &json!({ "window": target, "budget": 5 })).await;
    parse_snapshot(&v)
}

/// Top-level windows from AT-SPI2 (Wayland fallback for `sys::windows`/`active_window`/`sensitive_rects`).
#[cfg(not(any(windows, target_os = "macos")))]
pub async fn atspi_windows() -> Vec<(crate::sys::Window, bool, Option<[i64; 4]>)> {
    let v = helper("windows", &json!({})).await;
    v["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let win = crate::sys::Window {
                id: w["id"].as_str()?.to_string(),
                class: w["class"].as_str().unwrap_or("").to_string(),
                title: w["title"].as_str().unwrap_or("").to_string(),
            };
            Some((
                win,
                w["active"].as_bool().unwrap_or(false),
                rect_of(&w["rect"]),
            ))
        })
        .collect()
}

#[cfg(any(windows, target_os = "macos"))]
pub async fn atspi_windows() -> Vec<(crate::sys::Window, bool, Option<[i64; 4]>)> {
    vec![]
}

/// Fuses OCR-detected words into a snapshot as clickable `[id] ocr_text "..."` controls,
/// deduplicating against existing accessibility rects (IoU > 0.5).
pub fn fuse_ocr_elements(
    snap: &mut Snapshot,
    ocr: &crate::ocr::OcrResult,
    origin: (i64, i64),
    scale: f64,
) {
    let existing: Vec<[i64; 4]> = snap.elements.iter().filter_map(|e| e.rect).collect();
    let mut next_id = snap.elements.len() + 1;
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    for w in ocr.words.iter().take(120) {
        let r = [
            origin.0 + (w.left as f64 / s).round() as i64,
            origin.1 + (w.top as f64 / s).round() as i64,
            (w.width as f64 / s).round().max(1.0) as i64,
            (w.height as f64 / s).round().max(1.0) as i64,
        ];
        if existing.iter().any(|er| iou(*er, r) > 0.5) {
            continue;
        }
        snap.elements.push(Element {
            id: next_id,
            key: json!({ "ocr": true, "rect": r }),
            role: "ocr_text".into(),
            name: w.text.clone(),
            value: None,
            states: vec![],
            rect: Some(r),
            secret: false,
            automation_id: None,
            class_name: None,
            actions: vec!["click".into()],
            on_screen: true,
            ocr: true,
        });
        next_id += 1;
    }
}

fn iou(a: [i64; 4], b: [i64; 4]) -> f64 {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    let inter = ((x1 - x0).max(0) * (y1 - y0).max(0)) as f64;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a[2].max(0) * a[3].max(0)) as f64;
    let area_b = (b[2].max(0) * b[3].max(0)) as f64;
    inter / (area_a + area_b - inter).max(1.0)
}

/// Clicks, focuses, toggles, selects, expands, collapses, scrolls into view, or sets text/value.
/// Falls back to physical mouse/keyboard when the control lacks an accessible action, and
/// re-resolves once via `Selector` if the element handle went stale.
pub async fn act(el: &Element, op: &str, text: Option<&str>) -> Value {
    act_with_opts(el, op, text, None, None).await
}

pub async fn act_resilient(
    window: &str,
    el: &Element,
    op: &str,
    text: Option<&str>,
    value: Option<f64>,
    checked: Option<bool>,
) -> Value {
    let v = act_with_opts(el, op, text, value, checked).await;
    let stale = v["ok"] != json!(true)
        && v["error"].as_str().is_some_and(|e| {
            e.contains("changed") || e.contains("gone") || e.contains("no longer")
        });
    if !stale {
        return v;
    }
    if let Ok(fresh) = read(Some(window)).await
        && let Some(rel) = match_selector(&fresh, &el.selector())
    {
        return act_with_opts(rel, op, text, value, checked).await;
    }
    v
}

pub async fn act_with_opts(
    el: &Element,
    op: &str,
    text: Option<&str>,
    value: Option<f64>,
    checked: Option<bool>,
) -> Value {
    if el.ocr {
        let Some((x, y)) = el.center() else {
            return json!({ "ok": false, "error": "OCR target has no position." });
        };
        let clicked = click_point(x, y).await;
        if clicked["ok"] != json!(true) {
            return clicked;
        }
        if op == "set_text"
            && let Some(t) = text
        {
            let o = type_here(t).await;
            return json!({ "ok": o, "via": "ocr+mouse+keyboard", "at": [x, y] });
        }
        return json!({ "ok": true, "via": "ocr+mouse", "at": [x, y] });
    }
    let mut args =
        json!({ "key": el.key, "op": op, "expect": { "role": el.role, "name": el.name } });
    if let Some(t) = text {
        args["text"] = json!(t);
    }
    if let Some(val) = value {
        args["value"] = json!(val);
    }
    if let Some(c) = checked {
        args["checked"] = json!(c);
    }
    let v = helper("act", &args).await;
    if v["ok"] == json!(true) || v.get("via") != Some(&json!("none")) {
        return v;
    }
    // No accessible action: use the mouse.
    let rect = rect_of(&v["rect"]).or(el.rect);
    let Some((x, y)) = rect.map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2)) else {
        return json!({ "ok": false, "error": "That control can't be clicked: it has no action and no position." });
    };
    let clicked = click_point(x, y).await;
    if clicked["ok"] != json!(true) {
        return clicked;
    }
    if op == "set_text"
        && let Some(t) = text
    {
        let o = type_here(t).await;
        return json!({ "ok": o, "via": "mouse+keyboard", "note": "Typed with the keyboard; check the value in the fresh read." });
    }
    json!({ "ok": true, "via": "mouse", "at": [x, y] })
}

/// Where the mouse pointer is now, in screen pixels.
pub async fn pointer() -> Option<(i64, i64)> {
    #[cfg(windows)]
    {
        let o = crate::win::ps(
            "Add-Type -AssemblyName System.Windows.Forms; Add-Type -Namespace D -Name P -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();'; [void][D.P]::SetProcessDPIAware(); $p = [System.Windows.Forms.Cursor]::Position; \"$($p.X) $($p.Y)\"",
            crate::sys::SHORT,
        )
        .await;
        let mut it = o.stdout.split_whitespace().filter_map(|n| n.parse().ok());
        return Some((it.next()?, it.next()?));
    }
    #[cfg(target_os = "macos")]
    {
        let o = crate::mac::jxa(
            "ObjC.import('CoreGraphics'); const p = $.CGEventGetLocation($.CGEventCreate(null)); Math.round(p.x) + ' ' + Math.round(p.y);",
        )
        .await;
        let mut it = o.stdout.split_whitespace().filter_map(|n| n.parse().ok());
        return Some((it.next()?, it.next()?));
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let o = crate::sys::run(
            "xdotool",
            &["getmouselocation", "--shell"],
            crate::sys::SHORT,
        )
        .await;
        parse_mouse_location(&o.stdout)
    }
}

/// `xdotool getmouselocation --shell` output → (x, y).
pub fn parse_mouse_location(out: &str) -> Option<(i64, i64)> {
    let get = |k: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(k))
            .and_then(|v| v.trim().parse::<i64>().ok())
    };
    Some((get("X=")?, get("Y=")?))
}

/// True when running inside a Wayland session (`WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland`).
pub fn is_wayland() -> bool {
    is_wayland_env(
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
    )
}

fn is_wayland_env(wayland_display: Option<&std::ffi::OsStr>, session_type: Option<&str>) -> bool {
    wayland_display.is_some_and(|v| !v.is_empty())
        || session_type.is_some_and(|v| v.eq_ignore_ascii_case("wayland"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn wayland_click_error(action: &str, stderr: &str, wayland: bool) -> String {
    let base = stderr.trim();
    if !wayland {
        return base.to_string();
    }
    let hint = format!(
        "xdotool can't {action} native Wayland windows. Use ui click or ui type by control id (AT-SPI works natively on Wayland), or install ydotool for coordinate input."
    );
    if base.is_empty() {
        hint
    } else {
        format!("{base} — {hint}")
    }
}

#[cfg(all(test, not(any(windows, target_os = "macos"))))]
fn ydotool_click_args(x: i64, y: i64) -> [Vec<String>; 2] {
    [
        vec![
            "mousemove".into(),
            "-a".into(),
            "-x".into(),
            x.to_string(),
            "-y".into(),
            y.to_string(),
        ],
        vec!["click".into(), "0xC0".into()],
    ]
}

#[cfg(not(any(windows, target_os = "macos")))]
fn ydotool_scroll_args(x: i64, y: i64, down: bool, steps: u32) -> [Vec<String>; 2] {
    let delta = if down { -(steps as i32) } else { steps as i32 };
    [
        vec![
            "mousemove".into(),
            "-a".into(),
            "-x".into(),
            x.to_string(),
            "-y".into(),
            y.to_string(),
        ],
        vec![
            "mousemove".into(),
            "-w".into(),
            "--".into(),
            "0".into(),
            delta.to_string(),
        ],
    ]
}

#[cfg(not(any(windows, target_os = "macos")))]
async fn try_ydotool_scroll(x: i64, y: i64, down: bool, steps: u32) -> bool {
    for args in ydotool_scroll_args(x, y, down, steps) {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if !crate::sys::run("ydotool", &refs, crate::sys::SHORT)
            .await
            .ok
        {
            return false;
        }
    }
    true
}

/// The user moved the mouse since Darling's last action: they are taking over (Skydive
/// stops the moment the physical mouse moves).
pub fn took_over(expected: (i64, i64), now: (i64, i64)) -> bool {
    (expected.0 - now.0).abs() > TAKEOVER_PX || (expected.1 - now.1).abs() > TAKEOVER_PX
}

/// Pointer movement that counts as the user's hand, not jitter.
pub const TAKEOVER_PX: i64 = 40;

/// The screen size in pixels (for the 0–1000 grid).
pub async fn screen_size() -> Option<(u32, u32)> {
    #[cfg(windows)]
    {
        let vs = tokio::task::spawn_blocking(crate::win::virtual_screen_sync)
            .await
            .ok()
            .flatten()?;
        return Some((vs.2, vs.3));
    }
    #[cfg(target_os = "macos")]
    {
        // Points, the same space Core Graphics clicks in.
        let o = crate::mac::jxa(
            "ObjC.import('AppKit'); const f = $.NSScreen.mainScreen.frame; Math.round(f.size.width) + ' ' + Math.round(f.size.height);",
        )
        .await;
        let mut it = o.stdout.split_whitespace().filter_map(|n| n.parse().ok());
        return Some((it.next()?, it.next()?));
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let o = crate::sys::run("xdotool", &["getdisplaygeometry"], crate::sys::SHORT).await;
        let mut it = o.stdout.split_whitespace().filter_map(|n| n.parse().ok());
        Some((it.next()?, it.next()?))
    }
}

/// Mouse click with `button` (`"left"`, `"right"`, `"middle"`) and optional double click.
pub async fn mouse_button_point(x: i64, y: i64, button: &str, double: bool) -> Value {
    #[cfg(windows)]
    {
        let o = crate::win::mouse_button_at(x, y, button, double).await;
        return json!({ "ok": o.ok, "at": [x, y], "button": button, "double": double, "error": (!o.ok).then_some(o.stderr) });
    }
    #[cfg(target_os = "macos")]
    {
        let o = crate::mac::mouse_button_at(x, y, button, double).await;
        return json!({ "ok": o.ok, "at": [x, y], "button": button, "double": double, "error": (!o.ok).then_some(o.stderr) });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let (xbtn, ybtn) = match button {
            "right" => ("3", "0xC1"),
            "middle" => ("2", "0xC2"),
            _ => ("1", "0xC0"),
        };
        if is_wayland() {
            let mut ok = crate::sys::run(
                "ydotool",
                &[
                    "mousemove",
                    "-a",
                    "-x",
                    &x.to_string(),
                    "-y",
                    &y.to_string(),
                ],
                crate::sys::SHORT,
            )
            .await
            .ok;
            if ok {
                let mut args = vec!["click"];
                if double {
                    args.extend(["--repeat", "2", "--next-delay", "60"]);
                }
                args.push(ybtn);
                ok = crate::sys::run("ydotool", &args, crate::sys::SHORT)
                    .await
                    .ok;
            }
            if ok {
                return json!({ "ok": true, "at": [x, y], "via": "ydotool" });
            }
        }
        let mut args = vec![
            "mousemove".into(),
            "--sync".into(),
            x.to_string(),
            y.to_string(),
            "click".into(),
        ];
        if double {
            args.extend(["--repeat".into(), "2".into(), "--delay".into(), "60".into()]);
        }
        args.push(xbtn.into());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let o = crate::sys::run("xdotool", &refs, crate::sys::SHORT).await;
        json!({
            "ok": o.ok,
            "at": [x, y],
            "error": (!o.ok).then(|| wayland_click_error("click", &o.stderr, is_wayland()))
        })
    }
}

/// A left click at screen pixels.
pub async fn click_point(x: i64, y: i64) -> Value {
    mouse_button_point(x, y, "left", false).await
}

pub async fn right_click_point(x: i64, y: i64) -> Value {
    mouse_button_point(x, y, "right", false).await
}

pub async fn double_click_point(x: i64, y: i64) -> Value {
    mouse_button_point(x, y, "left", true).await
}

pub async fn hover_point(x: i64, y: i64) -> Value {
    #[cfg(windows)]
    {
        let o = crate::win::hover_at(x, y).await;
        return json!({ "ok": o.ok, "at": [x, y] });
    }
    #[cfg(target_os = "macos")]
    {
        let o = crate::mac::hover_at(x, y).await;
        return json!({ "ok": o.ok, "at": [x, y] });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if is_wayland()
            && crate::sys::run(
                "ydotool",
                &[
                    "mousemove",
                    "-a",
                    "-x",
                    &x.to_string(),
                    "-y",
                    &y.to_string(),
                ],
                crate::sys::SHORT,
            )
            .await
            .ok
        {
            return json!({ "ok": true, "at": [x, y], "via": "ydotool" });
        }
        let o = crate::sys::run(
            "xdotool",
            &["mousemove", "--sync", &x.to_string(), &y.to_string()],
            crate::sys::SHORT,
        )
        .await;
        json!({ "ok": o.ok, "at": [x, y], "error": (!o.ok).then(|| wayland_click_error("move pointer", &o.stderr, is_wayland())) })
    }
}

pub async fn drag_points(x1: i64, y1: i64, x2: i64, y2: i64) -> Value {
    #[cfg(windows)]
    {
        let o = crate::win::drag_points(x1, y1, x2, y2).await;
        return json!({ "ok": o.ok, "from": [x1, y1], "to": [x2, y2], "error": (!o.ok).then_some(o.stderr) });
    }
    #[cfg(target_os = "macos")]
    {
        let o = crate::mac::drag_points(x1, y1, x2, y2).await;
        return json!({ "ok": o.ok, "from": [x1, y1], "to": [x2, y2], "error": (!o.ok).then_some(o.stderr) });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if is_wayland()
            && crate::sys::run(
                "ydotool",
                &[
                    "mousemove",
                    "-a",
                    "-x",
                    &x1.to_string(),
                    "-y",
                    &y1.to_string(),
                ],
                crate::sys::SHORT,
            )
            .await
            .ok
            && crate::sys::run("ydotool", &["click", "0x40"], crate::sys::SHORT)
                .await
                .ok
            && crate::sys::run(
                "ydotool",
                &[
                    "mousemove",
                    "-a",
                    "-x",
                    &x2.to_string(),
                    "-y",
                    &y2.to_string(),
                ],
                crate::sys::SHORT,
            )
            .await
            .ok
            && crate::sys::run("ydotool", &["click", "0x80"], crate::sys::SHORT)
                .await
                .ok
        {
            return json!({ "ok": true, "from": [x1, y1], "to": [x2, y2], "via": "ydotool" });
        }
        let o = crate::sys::run(
            "xdotool",
            &[
                "mousemove",
                "--sync",
                &x1.to_string(),
                &y1.to_string(),
                "mousedown",
                "1",
                "mousemove",
                "--sync",
                &x2.to_string(),
                &y2.to_string(),
                "mouseup",
                "1",
            ],
            crate::sys::SHORT,
        )
        .await;
        json!({ "ok": o.ok, "from": [x1, y1], "to": [x2, y2], "error": (!o.ok).then(|| wayland_click_error("drag", &o.stderr, is_wayland())) })
    }
}

/// Scrolls with the wheel at a point: `down` true scrolls down, `steps` notches.
pub async fn scroll_at(x: i64, y: i64, down: bool, steps: u32) -> Value {
    let steps = steps.clamp(1, 30);
    #[cfg(windows)]
    {
        let o = crate::win::scroll_at(x, y, if down { -120 } else { 120 } * steps as i32).await;
        return json!({ "ok": o.ok });
    }
    #[cfg(target_os = "macos")]
    {
        let lines = if down { -(steps as i32) } else { steps as i32 };
        let o = crate::mac::scroll_at(x, y, lines * 3).await;
        return json!({ "ok": o.ok });
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if is_wayland() && try_ydotool_scroll(x, y, down, steps).await {
            return json!({ "ok": true, "via": "ydotool" });
        }
        let o = crate::sys::run(
            "xdotool",
            &[
                "mousemove",
                "--sync",
                &x.to_string(),
                &y.to_string(),
                "click",
                "--repeat",
                &steps.to_string(),
                "--delay",
                "40",
                if down { "5" } else { "4" },
            ],
            crate::sys::SHORT,
        )
        .await;
        json!({
            "ok": o.ok,
            "error": (!o.ok).then(|| wayland_click_error("scroll", &o.stderr, is_wayland()))
        })
    }
}

/// Converts xdotool-style chords (`"ctrl+s Return"`) into `wtype` arguments on Wayland.
pub fn wtype_chord_args(keys: &str) -> Option<Vec<String>> {
    let mut out = vec![];
    for combo in keys.split_whitespace() {
        let parts: Vec<&str> = combo.split('+').collect();
        let (mods, key_part) = parts.split_at(parts.len().saturating_sub(1));
        let key = key_part.first().copied()?.trim();
        if key.is_empty() {
            return None;
        }
        let mut wmods = vec![];
        for m in mods {
            wmods.push(match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => "ctrl",
                "alt" | "option" => "alt",
                "shift" => "shift",
                "super" | "meta" | "win" | "cmd" | "command" => "logo",
                _ => return None,
            });
        }
        for m in &wmods {
            out.push("-M".into());
            out.push((*m).into());
        }
        out.push("-k".into());
        out.push(key.into());
        for m in wmods.iter().rev() {
            out.push("-m".into());
            out.push((*m).into());
        }
    }
    (!out.is_empty()).then_some(out)
}

pub async fn type_here(text: &str) -> bool {
    #[cfg(windows)]
    {
        crate::win::send_unicode_text(text).await.ok
    }
    #[cfg(target_os = "macos")]
    {
        crate::mac::send_text(text).await.ok
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if is_wayland() {
            if crate::sys::run("wtype", &["--", text], Duration::from_secs(60))
                .await
                .ok
            {
                return true;
            }
            if crate::sys::run("ydotool", &["type", "--", text], Duration::from_secs(60))
                .await
                .ok
            {
                return true;
            }
        }
        crate::sys::run(
            "xdotool",
            &["type", "--delay", "6", "--", text],
            Duration::from_secs(60),
        )
        .await
        .ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap() -> Snapshot {
        parse_snapshot(&json!({
            "ok": true, "window": "Checkout — Firefox", "app": "firefox",
            "elements": [
                {"key": {"pid": 1, "w": 0, "path": [0, 2]}, "role": "entry", "name": "Email", "value": "", "states": ["focused"], "rect": [10, 20, 200, 30]},
                {"key": {"pid": 1, "w": 0, "path": [0, 3]}, "role": "password text", "name": "Password", "value": "(hidden)", "secret": true, "states": [], "rect": [10, 60, 200, 30]},
                {"key": {"pid": 1, "w": 0, "path": [0, 4]}, "role": "push button", "name": "Pay now", "states": [], "rect": [10, 100, 80, 30]}
            ],
            "text": ["Total: $420", "Iberia 06:15 MAD"]
        }))
        .unwrap()
    }

    #[test]
    fn renders_a_compact_indexed_listing() {
        let s = snap();
        let r = render(&s, 4_000);
        assert!(r.starts_with("Window: Checkout — Firefox (firefox)"));
        assert!(r.contains("[1] entry \"Email\" = \"\" (focused)"));
        assert!(r.contains("[3] push button \"Pay now\""));
        assert!(r.contains("Text: Total: $420 · Iberia 06:15 MAD"));
        assert_eq!(s.elements[2].center(), Some((50, 115)));
        assert!(s.elements[1].secret);
        assert!(parse_snapshot(&json!({"ok": false, "error": "No window"})).is_err());
    }

    #[test]
    fn few_controls_point_to_vision() {
        let s = parse_snapshot(
            &json!({"ok": true, "window": "Game", "app": "game", "elements": [], "text": []}),
        )
        .unwrap();
        assert!(render(&s, 4_000).contains("look_at_screen"));
    }

    #[test]
    fn risky_clicks_are_recognised() {
        assert!(risky("Pay now").is_some());
        assert!(risky("Place order").is_some());
        assert!(risky("Send").is_some());
        assert!(risky("Delete repository").is_some());
        assert!(risky("Sign out").is_some());
        assert!(risky("Search flights").is_none());
        assert!(risky("Sender settings").is_none(), "whole words only");
        assert!(risky("Next").is_none());
    }

    #[test]
    fn mouse_location_and_takeover() {
        assert_eq!(
            parse_mouse_location("X=812\nY=440\nSCREEN=0\nWINDOW=123\n"),
            Some((812, 440))
        );
        assert_eq!(parse_mouse_location("garbage"), None);
        assert!(!took_over((100, 100), (120, 90)), "jitter isn't a takeover");
        assert!(took_over((100, 100), (400, 100)));
    }

    #[test]
    fn grid_maps_to_pixels() {
        assert_eq!(grid_to_screen(500.0, 500.0, 1920, 1080), (960, 540));
        assert_eq!(grid_to_screen(2000.0, -5.0, 1920, 1080), (1920, 0));
        assert_eq!(
            wtype_chord_args("ctrl+s Return").unwrap(),
            vec!["-M", "ctrl", "-k", "s", "-m", "ctrl", "-k", "Return"]
        );
        assert!(wtype_chord_args("bogus+x").is_none());
    }

    #[test]
    fn selector_matching_glob_and_duplicate_collapse() {
        assert!(glob_match("Save*", "Save As..."));
        assert!(glob_match("item ?", "Item 2"));
        assert!(!glob_match("Cancel", "Save"));
        let s = parse_snapshot(&json!({
            "ok": true, "window": "Table", "app": "app",
            "elements": [
                {"key": {"pid": 1, "w": 0, "path": [0]}, "role": "list item", "name": "Row", "rect": [0, 0, 100, 20]},
                {"key": {"pid": 1, "w": 0, "path": [1]}, "role": "list item", "name": "Row", "rect": [0, 20, 100, 20]},
                {"key": {"pid": 1, "w": 0, "path": [2]}, "role": "list item", "name": "Row", "rect": [0, 40, 100, 20]},
                {"key": {"pid": 1, "w": 0, "path": [3]}, "role": "push button", "name": "Save", "automation_id": "btn-save", "rect": [10, 100, 80, 30]}
            ],
            "text": []
        }))
        .unwrap();
        let rendered = render(&s, 4_000);
        assert!(
            rendered.contains("[1..3] list item \"Row\" ×3"),
            "{rendered}"
        );
        let by_aid = match_selector(
            &s,
            &Selector {
                automation_id: Some("btn-save".into()),
                ..Default::default()
            },
        );
        assert_eq!(by_aid.map(|e| e.id), Some(4));
        let by_glob = match_selector(
            &s,
            &Selector {
                role: "push button".into(),
                name: Some("sav*".into()),
                ..Default::default()
            },
        );
        assert_eq!(by_glob.map(|e| e.id), Some(4));
    }

    #[test]
    fn ocr_fusion_dedups_existing_rects() {
        let mut s = snap();
        let before = s.elements.len();
        let ocr = crate::ocr::OcrResult {
            words: vec![
                // Overlaps [1] Email at [10,20,200,30]
                crate::ocr::OcrWord {
                    text: "Email".into(),
                    left: 10,
                    top: 20,
                    width: 200,
                    height: 30,
                },
                // Distinct canvas button
                crate::ocr::OcrWord {
                    text: "Accept".into(),
                    left: 300,
                    top: 400,
                    width: 60,
                    height: 24,
                },
            ],
            ..Default::default()
        };
        fuse_ocr_elements(&mut s, &ocr, (0, 0), 1.0);
        assert_eq!(s.elements.len(), before + 1);
        assert!(s.elements.last().unwrap().ocr);
        assert_eq!(s.elements.last().unwrap().name, "Accept");
    }

    #[test]
    fn detects_wayland_and_explains_input_limits() {
        assert!(is_wayland_env(
            Some(std::ffi::OsStr::new("wayland-0")),
            None
        ));
        assert!(is_wayland_env(None, Some("Wayland")));
        assert!(!is_wayland_env(Some(std::ffi::OsStr::new("")), Some("x11")));
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            assert!(wayland_click_error("click", "", true).contains("AT-SPI"));
            assert!(wayland_click_error("scroll", "boom", true).contains("boom"));
            assert_eq!(wayland_click_error("click", "xerr", false), "xerr");
            let click = ydotool_click_args(120, 340);
            assert_eq!(click[0], ["mousemove", "-a", "-x", "120", "-y", "340"]);
            assert_eq!(click[1], ["click", "0xC0"]);
            let scroll_down = ydotool_scroll_args(50, 60, true, 5);
            assert_eq!(scroll_down[0], ["mousemove", "-a", "-x", "50", "-y", "60"]);
            assert_eq!(scroll_down[1], ["mousemove", "-w", "--", "0", "-5"]);
            let scroll_up = ydotool_scroll_args(50, 60, false, 3);
            assert_eq!(scroll_up[1], ["mousemove", "-w", "--", "0", "3"]);
        }
    }
}

/// Live check against a real window (read-only): `cargo test -p jarvis-core --lib ui::live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn reads_a_real_window_and_focuses_a_control() {
        let snap = read(Some("Terminal")).await.expect("a Terminal window");
        println!("{}", render(&snap, 4_000));
        assert!(!snap.elements.is_empty());
        let el = snap
            .elements
            .iter()
            .find(|e| e.role.contains("button"))
            .unwrap();
        let v = act(el, "focus", None).await;
        println!("{v}");
        assert!(v.get("error").is_none(), "{v}");
    }
}
