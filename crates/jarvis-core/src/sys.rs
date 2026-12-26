//! Thin, verified wrappers over the desktop: processes, windows, audio, brightness, media, stats.
//! Linux uses wmctrl/xdotool, PipeWire, GNOME D-Bus and /proc; Windows goes through
//! [`crate::win`] (PowerShell). Each public function picks its back end at compile time.
#![cfg_attr(
    any(windows, target_os = "macos"),
    allow(unreachable_code, unused_variables, dead_code, unused_imports)
)]

use serde::Serialize;
use std::{process::Stdio, sync::Mutex, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command, time::sleep};

#[derive(Debug, Clone, Default)]
pub struct Out {
    pub ok: bool,
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Runs a program without a shell. Never panics; failures come back in `Out`.
pub async fn run(program: &str, args: &[&str], timeout: Duration) -> Out {
    run_opts(program, args, timeout, None, None).await
}

pub async fn run_opts(
    program: &str,
    args: &[&str],
    timeout: Duration,
    cwd: Option<&std::path::Path>,
    stdin: Option<&[u8]>,
) -> Out {
    let mut cmd = Command::new(program);
    cmd.args(args);
    run_cmd(cmd, timeout, cwd, stdin).await
}

/// Runs a prepared command with captured output and a hard timeout.
pub async fn run_cmd(
    mut cmd: Command,
    timeout: Duration,
    cwd: Option<&std::path::Path>,
    stdin: Option<&[u8]>,
) -> Out {
    let program = cmd.as_std().get_program().to_string_lossy().into_owned();
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Out {
                ok: false,
                code: -1,
                stderr: format!("{program}: {e}"),
                ..Default::default()
            };
        }
    };
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(data).await;
    }
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(o)) => Out {
            ok: o.status.success(),
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).trim().to_string(),
            timed_out: false,
        },
        Ok(Err(e)) => Out {
            ok: false,
            code: -1,
            stderr: e.to_string(),
            ..Default::default()
        },
        Err(_) => Out {
            ok: false,
            code: -1,
            stderr: format!("timed out after {}s", timeout.as_secs()),
            timed_out: true,
            ..Default::default()
        },
    }
}

pub const SHORT: Duration = Duration::from_secs(8);

// ---------------- windows ----------------

#[derive(Debug, Clone, Serialize)]
pub struct Window {
    pub id: String,
    pub class: String,
    pub title: String,
}

impl Window {
    pub fn xid(&self) -> u64 {
        u64::from_str_radix(self.id.trim_start_matches("0x"), 16).unwrap_or(0)
    }
}

pub fn parse_wmctrl(out: &str) -> Vec<Window> {
    out.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let id = it.next()?.to_string();
            let desktop: i32 = it.next()?.parse().ok()?;
            let class = it.next()?.to_string();
            let _host = it.next()?;
            let title = it.collect::<Vec<_>>().join(" ");
            (desktop >= 0).then_some(Window { id, class, title })
        })
        .collect()
}

pub async fn windows() -> Vec<Window> {
    #[cfg(windows)]
    return crate::win::windows().await;
    #[cfg(target_os = "macos")]
    return crate::mac::windows().await;
    let o = run("wmctrl", &["-lx"], SHORT).await;
    if o.ok {
        let mut ws = parse_wmctrl(&o.stdout);
        if !ws.is_empty() || !crate::ui::is_wayland() {
            return ws;
        }
        ws.extend(
            crate::ui::atspi_windows()
                .await
                .into_iter()
                .map(|(w, _, _)| w),
        );
        return ws;
    }
    if crate::ui::is_wayland() {
        return crate::ui::atspi_windows()
            .await
            .into_iter()
            .map(|(w, _, _)| w)
            .collect();
    }
    vec![]
}

pub fn match_windows(wins: &[Window], q: &str) -> Vec<Window> {
    let q = q.to_lowercase();
    let mut hits: Vec<_> = wins
        .iter()
        .filter(|w| w.title.to_lowercase().contains(&q) || w.class.to_lowercase().contains(&q))
        .cloned()
        .collect();
    // Exact title or class matches first.
    hits.sort_by_key(|w| {
        !(w.title.to_lowercase() == q || w.class.to_lowercase().split('.').any(|c| c == q))
    });
    hits
}

/// A window's rectangle on screen: x, y, width, height.
pub async fn window_rect(w: &Window) -> Option<[i64; 4]> {
    #[cfg(windows)]
    return crate::win::window_rect(w.xid()).await;
    #[cfg(target_os = "macos")]
    return crate::mac::window_rect(w).await;
    let o = run(
        "xdotool",
        &["getwindowgeometry", "--shell", &w.xid().to_string()],
        SHORT,
    )
    .await;
    if let Some(r) = parse_geometry(&o.stdout) {
        return Some(r);
    }
    if crate::ui::is_wayland() {
        return crate::ui::atspi_windows()
            .await
            .into_iter()
            .find(|(aw, _, _)| aw.title == w.title || aw.id == w.id)
            .and_then(|(_, _, r)| r);
    }
    None
}

/// `xdotool getwindowgeometry --shell` → [x, y, w, h].
pub fn parse_geometry(out: &str) -> Option<[i64; 4]> {
    let get = |k: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(k))
            .and_then(|v| v.trim().parse::<i64>().ok())
    };
    Some([get("X=")?, get("Y=")?, get("WIDTH=")?, get("HEIGHT=")?])
}

/// Rectangles of open password-manager and keyring windows, to black out of screenshots.
pub async fn sensitive_rects() -> Vec<[i64; 4]> {
    let mut out = vec![];
    for w in windows()
        .await
        .iter()
        .filter(|w| crate::safety::is_sensitive_window(&w.title, &w.class))
    {
        if let Some(r) = window_rect(w).await {
            out.push(r);
        }
    }
    out
}

pub async fn active_window() -> (u64, String) {
    #[cfg(windows)]
    return crate::win::active_window().await;
    #[cfg(target_os = "macos")]
    return crate::mac::active_window().await;
    let id = run("xdotool", &["getactivewindow"], SHORT).await;
    let name = run("xdotool", &["getactivewindow", "getwindowname"], SHORT).await;
    if name.ok && !name.stdout.trim().is_empty() {
        return (id.stdout.parse().unwrap_or(0), name.stdout);
    }
    if crate::ui::is_wayland()
        && let Some((w, _, _)) = crate::ui::atspi_windows()
            .await
            .into_iter()
            .find(|(_, active, _)| *active)
    {
        return (w.xid(), w.title);
    }
    (id.stdout.parse().unwrap_or(0), name.stdout)
}

/// Focuses the best-matching window and verifies it actually became active.
pub async fn focus(q: &str) -> Result<Window, String> {
    let wins = match_windows(&windows().await, q);
    let w = wins
        .into_iter()
        .next()
        .ok_or_else(|| format!("No open window matches \"{q}\"."))?;
    window_cmd(&w, "raise").await;
    for _ in 0..10 {
        sleep(Duration::from_millis(60)).await;
        if active_window().await.0 == w.xid() {
            return Ok(w);
        }
    }
    Err(format!("\"{}\" did not take focus.", w.title))
}

/// minimize, maximize, unmaximize, fullscreen, close, or raise (bring to front).
pub async fn window_cmd(w: &Window, action: &str) -> Out {
    #[cfg(windows)]
    return crate::win::window_cmd(w, action).await;
    #[cfg(target_os = "macos")]
    return crate::mac::window_cmd(w, action).await;
    match action {
        "close" => run("wmctrl", &["-i", "-c", &w.id], SHORT).await,
        "minimize" => run("xdotool", &["windowminimize", &w.xid().to_string()], SHORT).await,
        "maximize" => {
            run(
                "wmctrl",
                &["-i", "-r", &w.id, "-b", "add,maximized_vert,maximized_horz"],
                SHORT,
            )
            .await
        }
        "unmaximize" => {
            run(
                "wmctrl",
                &[
                    "-i",
                    "-r",
                    &w.id,
                    "-b",
                    "remove,maximized_vert,maximized_horz",
                ],
                SHORT,
            )
            .await
        }
        "fullscreen" => {
            run(
                "wmctrl",
                &["-i", "-r", &w.id, "-b", "toggle,fullscreen"],
                SHORT,
            )
            .await
        }
        _ => run("wmctrl", &["-i", "-a", &w.id], SHORT).await,
    }
}

/// Opens a file, folder or URL with the default application.
pub async fn open(target: &str) -> Out {
    #[cfg(windows)]
    return crate::win::open(target).await;
    #[cfg(target_os = "macos")]
    return crate::mac::open(target).await;
    run("xdg-open", &[target], Duration::from_secs(5)).await
}

// ---------------- audio ----------------

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Volume {
    pub percent: u32,
    pub muted: bool,
}

pub fn parse_wpctl_volume(s: &str) -> Option<Volume> {
    let v: f64 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(Volume {
        percent: (v * 100.0).round() as u32,
        muted: s.contains("MUTED"),
    })
}

pub async fn volume() -> Option<Volume> {
    #[cfg(windows)]
    return crate::win::volume().await;
    #[cfg(target_os = "macos")]
    return crate::mac::volume().await;
    parse_wpctl_volume(
        &run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"], SHORT)
            .await
            .stdout,
    )
}

/// Sets absolute volume (0-100) and verifies by reading it back.
pub async fn set_volume(percent: u32) -> Result<Volume, String> {
    let p = percent.min(100);
    #[cfg(windows)]
    return match crate::win::set_volume(p).await {
        Some(v) if v.percent.abs_diff(p) <= 1 => Ok(v),
        Some(v) => Err(format!("Volume reads {}% after setting {p}%.", v.percent)),
        None => Err("Could not reach the Windows audio device.".into()),
    };
    #[cfg(target_os = "macos")]
    return match crate::mac::set_volume(p).await {
        Some(v) if v.percent.abs_diff(p) <= 1 => Ok(v),
        Some(v) => Err(format!("Volume reads {}% after setting {p}%.", v.percent)),
        None => Err("Could not read the volume back (osascript).".into()),
    };
    let arg = format!("{p}%");
    run(
        "wpctl",
        &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &arg],
        SHORT,
    )
    .await;
    if p > 0 {
        run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"], SHORT).await;
    }
    let v = volume()
        .await
        .ok_or("Could not read volume back from PipeWire.")?;
    if v.percent.abs_diff(p) <= 1 {
        Ok(v)
    } else {
        Err(format!("Volume reads {}% after setting {p}%.", v.percent))
    }
}

/// Computes a ducked target volume while listening or dictating (Hex's `output_ducking.rs`).
/// Returns `None` when muted or already quiet (<= 15%).
pub fn duck_target(vol: &Volume, factor: f32) -> Option<u32> {
    if vol.muted || vol.percent <= 15 {
        return None;
    }
    let scaled = (vol.percent as f32 * factor.clamp(0.1, 0.8)).round() as u32;
    Some(scaled.clamp(5, vol.percent.saturating_sub(5)))
}

/// Restores only if the output wasn't muted or manually adjusted by the user during capture.
pub fn should_restore_duck(current: Option<&Volume>, lowered_to: u32) -> bool {
    matches!(current, Some(v) if !v.muted && v.percent.abs_diff(lowered_to) <= 3)
}

/// Lowers system output volume during voice capture and restores it afterward.
pub struct AudioDuck {
    original: u32,
    lowered_to: u32,
    restored: bool,
}

impl AudioDuck {
    pub async fn start(factor: f32) -> Option<Self> {
        let vol = volume().await?;
        let target = duck_target(&vol, factor)?;
        set_volume(target).await.ok()?;
        Some(Self {
            original: vol.percent,
            lowered_to: target,
            restored: false,
        })
    }

    pub async fn restore(&mut self) {
        if self.restored {
            return;
        }
        self.restored = true;
        let current = volume().await;
        if should_restore_duck(current.as_ref(), self.lowered_to) {
            let _ = set_volume(self.original).await;
        }
    }
}

pub async fn set_mute(mute: bool) -> Result<Volume, String> {
    #[cfg(windows)]
    return match crate::win::set_mute(mute).await {
        Some(v) if v.muted == mute => Ok(v),
        Some(_) => Err("Mute state did not change.".into()),
        None => Err("Could not reach the Windows audio device.".into()),
    };
    #[cfg(target_os = "macos")]
    return match crate::mac::set_mute(mute).await {
        Some(v) if v.muted == mute => Ok(v),
        Some(_) => Err("Mute state did not change.".into()),
        None => Err("Could not read the volume back (osascript).".into()),
    };
    run(
        "wpctl",
        &[
            "set-mute",
            "@DEFAULT_AUDIO_SINK@",
            if mute { "1" } else { "0" },
        ],
        SHORT,
    )
    .await;
    let v = volume().await.ok_or("Could not read volume back.")?;
    if v.muted == mute {
        Ok(v)
    } else {
        Err("Mute state did not change.".into())
    }
}

// ---------------- brightness ----------------

const PWR: [&str; 5] = [
    "--session",
    "--dest",
    "org.gnome.SettingsDaemon.Power",
    "--object-path",
    "/org/gnome/SettingsDaemon/Power",
];

fn sysfs_brightness() -> Option<u32> {
    let dir = std::fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .next()?
        .path();
    let cur: f64 = std::fs::read_to_string(dir.join("brightness"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    let max: f64 = std::fs::read_to_string(dir.join("max_brightness"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    (max > 0.0).then(|| (cur / max * 100.0).round() as u32)
}

pub async fn brightness() -> Option<u32> {
    #[cfg(windows)]
    return crate::win::brightness().await;
    #[cfg(target_os = "macos")]
    return crate::mac::brightness().await;
    let mut args = vec!["call"];
    args.extend(PWR);
    args.extend([
        "--method",
        "org.freedesktop.DBus.Properties.Get",
        "org.gnome.SettingsDaemon.Power.Screen",
        "Brightness",
    ]);
    let o = run("gdbus", &args, SHORT).await;
    let v = o
        .stdout
        .split('<')
        .nth(1)
        .and_then(|s| s.split('>').next())
        .and_then(|s| s.trim().parse::<i32>().ok());
    match v {
        Some(v) if v >= 0 => Some(v as u32),
        _ => sysfs_brightness(),
    }
}

pub async fn set_brightness(percent: u32) -> Result<u32, String> {
    let p = percent.clamp(1, 100); // never black out the panel entirely
    #[cfg(windows)]
    {
        let o = crate::win::set_brightness(p).await;
        if !o.ok {
            return Err("This screen's brightness can't be set from Windows (external monitors usually can't).".into());
        }
        sleep(Duration::from_millis(300)).await;
        let now = brightness()
            .await
            .ok_or("Could not read brightness back.")?;
        return if now.abs_diff(p) <= 2 {
            Ok(now)
        } else {
            Err(format!("Brightness reads {now}% after setting {p}%."))
        };
    }
    #[cfg(target_os = "macos")]
    {
        let o = crate::mac::set_brightness(p).await;
        if !o.ok {
            return Err("Setting brightness on a Mac needs the brightness tool (brew install brightness), or use the keyboard's brightness keys.".into());
        }
        sleep(Duration::from_millis(200)).await;
        let now = brightness()
            .await
            .ok_or("Could not read brightness back.")?;
        return if now.abs_diff(p) <= 2 {
            Ok(now)
        } else {
            Err(format!("Brightness reads {now}% after setting {p}%."))
        };
    }
    let val = format!("<int32 {p}>");
    let mut args = vec!["call"];
    args.extend(PWR);
    args.extend([
        "--method",
        "org.freedesktop.DBus.Properties.Set",
        "org.gnome.SettingsDaemon.Power.Screen",
        "Brightness",
        &val,
    ]);
    let o = run("gdbus", &args, SHORT).await;
    if !o.ok {
        return Err(format!("Brightness control unavailable: {}", o.stderr));
    }
    sleep(Duration::from_millis(150)).await;
    let now = brightness()
        .await
        .ok_or("Could not read brightness back.")?;
    if now.abs_diff(p) <= 2 {
        Ok(now)
    } else {
        Err(format!("Brightness reads {now}% after setting {p}%."))
    }
}

// ---------------- media (MPRIS over D-Bus) ----------------

#[derive(Debug, Clone, Serialize)]
pub struct Player {
    #[serde(skip)]
    pub bus: String,
    pub player: String,
    pub status: String,
    pub title: String,
    pub artist: String,
}

async fn mpris_get(bus: &str, prop: &str) -> String {
    run(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            bus,
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.mpris.MediaPlayer2.Player",
            prop,
        ],
        SHORT,
    )
    .await
    .stdout
}

fn quoted_after(s: &str, key: &str) -> String {
    s.find(key)
        .and_then(|i| s[i + key.len()..].split('\'').nth(1))
        .map(|v| v.to_string())
        .unwrap_or_default()
}

pub async fn players() -> Vec<Player> {
    #[cfg(target_os = "macos")]
    return crate::mac::players().await;
    // Windows routes media keys to whichever app holds the media session.
    #[cfg(windows)]
    return vec![Player {
        bus: "media-keys".into(),
        player: "System media".into(),
        status: "Unknown".into(),
        title: String::new(),
        artist: String::new(),
    }];
    let names = run(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.ListNames",
        ],
        SHORT,
    )
    .await
    .stdout;
    let mut out = vec![];
    for bus in names
        .split('\'')
        .filter(|s| s.starts_with("org.mpris.MediaPlayer2."))
    {
        let status = quoted_after(&mpris_get(bus, "PlaybackStatus").await, "<");
        let md = mpris_get(bus, "Metadata").await;
        out.push(Player {
            bus: bus.to_string(),
            player: bus
                .trim_start_matches("org.mpris.MediaPlayer2.")
                .to_string(),
            status: if status.is_empty() {
                "Unknown".into()
            } else {
                status
            },
            title: quoted_after(&md, "'xesam:title': <"),
            artist: quoted_after(&md, "'xesam:artist': <["),
        });
    }
    out.sort_by_key(|p| match p.status.as_str() {
        "Playing" => 0,
        "Paused" => 1,
        _ => 2,
    });
    out
}

pub async fn player_call(bus: &str, method: &str) -> Out {
    #[cfg(target_os = "macos")]
    return crate::mac::player_call(bus, method).await;
    #[cfg(windows)]
    return match crate::win::media_key(method) {
        Some(vk) => crate::win::press_vk(vk).await,
        None => Out {
            stderr: format!("Unknown media action {method}"),
            ..Out::default()
        },
    };
    let m = format!("org.mpris.MediaPlayer2.Player.{method}");
    run(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            bus,
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            &m,
        ],
        SHORT,
    )
    .await
}

// ---------------- stats for the HUD ----------------

#[derive(Debug, Clone, Serialize, Default)]
pub struct Battery {
    pub percent: u32,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Stats {
    pub cpu: f32,
    pub ram: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk: f32,
    pub disk_free_gb: f32,
    pub battery: Option<Battery>,
    pub down_kbs: f32,
    pub up_kbs: f32,
    pub volume: Option<Volume>,
    pub brightness: Option<u32>,
    pub load: f32,
    pub uptime_h: f32,
    pub host: String,
    pub cores: usize,
}

struct Prev {
    cpu: Option<(u64, u64)>,
    net: Option<(u64, u64, std::time::Instant)>,
}
static PREV: Mutex<Prev> = Mutex::new(Prev {
    cpu: None,
    net: None,
});

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn cpu_totals() -> Option<(u64, u64)> {
    let stat = read("/proc/stat");
    let f: Vec<u64> = stat
        .lines()
        .next()?
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    let idle = f.get(3)? + f.get(4).copied().unwrap_or(0);
    Some((idle, f.iter().sum()))
}

fn net_totals() -> (u64, u64) {
    read("/proc/net/dev")
        .lines()
        .skip(2)
        .fold((0, 0), |(rx, tx), l| {
            let Some((iface, rest)) = l.split_once(':') else {
                return (rx, tx);
            };
            if iface.trim() == "lo" {
                return (rx, tx);
            }
            let f: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            (
                rx + f.first().copied().unwrap_or(0),
                tx + f.get(8).copied().unwrap_or(0),
            )
        })
}

pub fn battery() -> Option<Battery> {
    let dir = std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("BAT"))?
        .path();
    Some(Battery {
        percent: std::fs::read_to_string(dir.join("capacity"))
            .ok()?
            .trim()
            .parse()
            .ok()?,
        status: std::fs::read_to_string(dir.join("status"))
            .unwrap_or_default()
            .trim()
            .to_string(),
    })
}

pub async fn stats() -> Stats {
    #[cfg(windows)]
    return crate::win::stats().await;
    #[cfg(target_os = "macos")]
    return crate::mac::stats().await;
    let mut s = Stats::default();
    {
        let mut prev = PREV.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((idle, total)) = cpu_totals() {
            if let Some((pi, pt)) = prev.cpu {
                let dt = total.saturating_sub(pt);
                if dt > 0 {
                    s.cpu = 100.0 * (1.0 - idle.saturating_sub(pi) as f32 / dt as f32);
                }
            }
            prev.cpu = Some((idle, total));
        }
        let (rx, tx) = net_totals();
        let now = std::time::Instant::now();
        if let Some((prx, ptx, pt)) = prev.net {
            let secs = now.duration_since(pt).as_secs_f32().max(0.001);
            s.down_kbs = rx.saturating_sub(prx) as f32 / 1024.0 / secs;
            s.up_kbs = tx.saturating_sub(ptx) as f32 / 1024.0 / secs;
        }
        prev.net = Some((rx, tx, now));
    }
    let meminfo = read("/proc/meminfo");
    let kb = |k: &str| -> f32 {
        meminfo
            .lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    };
    let (total, avail) = (kb("MemTotal:"), kb("MemAvailable:"));
    if total > 0.0 {
        s.ram = 100.0 * (1.0 - avail / total);
        s.ram_total_gb = total / 1_048_576.0;
        s.ram_used_gb = (total - avail) / 1_048_576.0;
    }
    if let Some(st) = disk_usage("/") {
        s.disk = st.0;
        s.disk_free_gb = st.1;
    }
    s.battery = battery();
    s.load = read("/proc/loadavg")
        .split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    s.uptime_h = read("/proc/uptime")
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(0.0)
        / 3600.0;
    s.host = read("/proc/sys/kernel/hostname").trim().to_string();
    s.cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let (v, b) = tokio::join!(volume(), brightness());
    s.volume = v;
    s.brightness = b;
    s
}

#[cfg(not(unix))]
pub(crate) fn disk_usage(_p: &str) -> Option<(f32, f32)> {
    None
}

/// (percent used, GB available to the user) for the filesystem holding `p`.
#[cfg(unix)]
pub(crate) fn disk_usage(p: &str) -> Option<(f32, f32)> {
    let st = nix::sys::statvfs::statvfs(p).ok()?;
    let frag = st.fragment_size() as f64;
    let (blocks, avail) = (st.blocks() as f64, st.blocks_available() as f64);
    (blocks > 0.0).then(|| {
        (
            (100.0 * (1.0 - avail / blocks)) as f32,
            (avail * frag / 1e9) as f32,
        )
    })
}

/// Reads plain text from the system clipboard, if available.
pub fn clipboard_get_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

/// Writes plain text to the system clipboard.
pub fn clipboard_set_text(text: &str) -> bool {
    arboard::Clipboard::new()
        .ok()
        .is_some_and(|mut cb| cb.set_text(text.to_string()).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_window_geometry() {
        assert_eq!(
            parse_geometry("WINDOW=1\nX=10\nY=20\nWIDTH=800\nHEIGHT=600\nSCREEN=0\n"),
            Some([10, 20, 800, 600])
        );
        assert_eq!(parse_geometry(""), None);
    }

    #[test]
    fn parses_wmctrl() {
        let w = parse_wmctrl(
            "0x03a00003  0 Navigator.firefox  host  Some Page — Mozilla Firefox\n0x01  -1 x.y host Desktop\n",
        );
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].title, "Some Page — Mozilla Firefox");
        assert_eq!(w[0].xid(), 0x03a00003);
    }

    #[test]
    fn parses_volume() {
        let v = parse_wpctl_volume("Volume: 0.45 [MUTED]").unwrap();
        assert_eq!(v.percent, 45);
        assert!(v.muted);
        assert!(!parse_wpctl_volume("Volume: 1.00").unwrap().muted);
    }

    #[test]
    fn quoted_after_extracts() {
        let md = "({'xesam:title': <'Song Name'>, 'xesam:artist': <['Band']>},)";
        assert_eq!(quoted_after(md, "'xesam:title': <"), "Song Name");
        assert_eq!(quoted_after(md, "'xesam:artist': <["), "Band");
    }

    #[test]
    fn audio_ducking_skips_quiet_or_muted_and_respects_user_changes() {
        assert_eq!(
            duck_target(
                &Volume {
                    percent: 80,
                    muted: false
                },
                0.25
            ),
            Some(20)
        );
        assert_eq!(
            duck_target(
                &Volume {
                    percent: 15,
                    muted: false
                },
                0.25
            ),
            None
        );
        assert_eq!(
            duck_target(
                &Volume {
                    percent: 60,
                    muted: true
                },
                0.25
            ),
            None
        );
        assert!(should_restore_duck(
            Some(&Volume {
                percent: 20,
                muted: false
            }),
            20
        ));
        assert!(should_restore_duck(
            Some(&Volume {
                percent: 22,
                muted: false
            }),
            20
        ));
        assert!(!should_restore_duck(
            Some(&Volume {
                percent: 50,
                muted: false
            }),
            20
        ));
        assert!(!should_restore_duck(
            Some(&Volume {
                percent: 20,
                muted: true
            }),
            20
        ));
        assert!(!should_restore_duck(None, 20));
    }
}
