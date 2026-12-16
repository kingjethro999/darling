//! Windows back ends for the desktop wrappers in [`crate::sys`], [`crate::screen`],
//! [`crate::apps`], [`crate::sudo`] and [`crate::voice`].
//!
//! Everything goes through PowerShell (always present on Windows 10/11) and FFmpeg, the same
//! subprocess-with-timeout approach as the Linux side, so there are no extra native
//! dependencies. The module compiles on every platform: the parsers and translators are
//! unit-tested on Linux CI too; only the call sites in other modules are `cfg(windows)`.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::sys::{Battery, Out, SHORT, Stats, Volume, Window, run};
use base64::Engine;
use serde_json::Value;
use std::time::Duration;

/// Runs a PowerShell script (passed encoded, so no quoting issues).
pub async fn ps(script: &str, timeout: Duration) -> Out {
    let encoded = encode_command(script);
    run(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        timeout,
    )
    .await
}

/// `-EncodedCommand` takes base64 of UTF-16LE text.
pub fn encode_command(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16)
}

/// A PowerShell single-quoted string literal.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

const USER32: &str = r#"Add-Type -Namespace D -Name W -MemberDefinition '
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr h, int c);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
';"#;

// ---------------------------------------------------------------- telemetry

const STATS: &str = r#"$os = Get-CimInstance Win32_OperatingSystem
$cpu = (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
$d = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'"
$b = Get-CimInstance Win32_Battery | Select-Object -First 1
[pscustomobject]@{
  cpu = $cpu; total_kb = $os.TotalVisibleMemorySize; free_kb = $os.FreePhysicalMemory
  disk_size = $d.Size; disk_free = $d.FreeSpace
  battery = $b.EstimatedChargeRemaining; battery_status = $b.BatteryStatus
  uptime_h = ((Get-Date) - $os.LastBootUpTime).TotalHours; host = $env:COMPUTERNAME
} | ConvertTo-Json -Compress"#;

pub fn parse_stats(json: &str) -> Stats {
    let v: Value = serde_json::from_str(json.trim()).unwrap_or_default();
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let mut s = Stats {
        cpu: f("cpu") as f32,
        uptime_h: f("uptime_h") as f32,
        host: v["host"].as_str().unwrap_or_default().to_string(),
        cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        ..Stats::default()
    };
    let (total, free) = (f("total_kb"), f("free_kb"));
    if total > 0.0 {
        s.ram = (100.0 * (1.0 - free / total)) as f32;
        s.ram_total_gb = (total / 1_048_576.0) as f32;
        s.ram_used_gb = ((total - free) / 1_048_576.0) as f32;
    }
    let (size, dfree) = (f("disk_size"), f("disk_free"));
    if size > 0.0 {
        s.disk = (100.0 * (1.0 - dfree / size)) as f32;
        s.disk_free_gb = (dfree / 1e9) as f32;
    }
    if let Some(p) = v["battery"].as_f64() {
        // Win32_Battery.BatteryStatus: 1 = discharging, 2 = on AC, 6-9 = charging.
        let status = match v["battery_status"].as_i64() {
            Some(1) => "Discharging",
            Some(3) => "Full",
            Some(6..=9) => "Charging",
            _ => "Not charging",
        };
        s.battery = Some(Battery {
            percent: p as u32,
            status: status.into(),
        });
    }
    s
}

pub async fn stats() -> Stats {
    let o = ps(STATS, Duration::from_secs(10)).await;
    let mut s = parse_stats(&o.stdout);
    let (v, b) = tokio::join!(volume(), brightness());
    s.volume = v;
    s.brightness = b;
    s
}

pub fn hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "this computer".into())
}

// ---------------------------------------------------------------- windows

const WINDOWS: &str = r#"Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object {
  [pscustomobject]@{ h = [int64]$_.MainWindowHandle; p = $_.ProcessName; t = $_.MainWindowTitle }
} | ConvertTo-Json -Compress"#;

/// `ConvertTo-Json` prints a bare object for one item and an array for several.
fn items(json: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(json.trim()) {
        Ok(Value::Array(a)) => a,
        Ok(v @ Value::Object(_)) => vec![v],
        _ => vec![],
    }
}

pub fn parse_windows(json: &str) -> Vec<Window> {
    items(json)
        .into_iter()
        .filter_map(|w| {
            Some(Window {
                id: format!("0x{:x}", w["h"].as_i64()?),
                class: w["p"].as_str()?.to_string(),
                title: w["t"].as_str()?.to_string(),
            })
        })
        .collect()
}

pub async fn windows() -> Vec<Window> {
    parse_windows(&ps(WINDOWS, SHORT).await.stdout)
}

pub async fn active_window() -> (u64, String) {
    let script = format!(
        "{USER32}$h = [D.W]::GetForegroundWindow(); $p = Get-Process | Where-Object {{ $_.MainWindowHandle -eq $h }} | Select-Object -First 1; \"$([int64]$h)`t$($p.MainWindowTitle)\""
    );
    let o = ps(&script, SHORT).await;
    let (id, title) = o.stdout.split_once('\t').unwrap_or((o.stdout.as_str(), ""));
    (id.trim().parse().unwrap_or(0), title.trim().to_string())
}

/// A window's rectangle in physical pixels (DPI-aware, like the screenshot).
pub async fn window_rect(hwnd: u64) -> Option<[i64; 4]> {
    let script = format!(
        "Add-Type -Namespace D -Name R -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"user32.dll\")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r); public struct RECT {{ public int L; public int T; public int Rt; public int B; }}'; [void][D.R]::SetProcessDPIAware(); $r = New-Object D.R+RECT; if ([D.R]::GetWindowRect([IntPtr]{hwnd}, [ref]$r)) {{ \"$($r.L) $($r.T) $($r.Rt - $r.L) $($r.B - $r.T)\" }}"
    );
    let o = ps(&script, SHORT).await;
    let n: Vec<i64> = o
        .stdout
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
}

/// minimize, maximize, unmaximize, fullscreen (maximize), close, or raise.
pub async fn window_cmd(w: &Window, action: &str) -> Out {
    let h = w.xid();
    let body = match action {
        "minimize" => format!("[void][D.W]::ShowWindow([IntPtr]{h}, 6)"),
        "maximize" | "fullscreen" => format!("[void][D.W]::ShowWindow([IntPtr]{h}, 3)"),
        "unmaximize" => format!("[void][D.W]::ShowWindow([IntPtr]{h}, 9)"),
        "close" => {
            format!("[void][D.W]::PostMessage([IntPtr]{h}, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)")
        }
        _ => format!(
            "[void][D.W]::ShowWindow([IntPtr]{h}, 9); [void][D.W]::SetForegroundWindow([IntPtr]{h})"
        ),
    };
    ps(&format!("{USER32}{body}"), SHORT).await
}

// ---------------------------------------------------------------- audio

/// Core Audio volume through COM interop (the standard IAudioEndpointVolume binding).
const AUDIO: &str = r#"Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int f(); int g(); int h(); int i();
  int SetMasterVolumeLevelScalar(float fLevel, System.Guid pguidEventContext);
  int j();
  int GetMasterVolumeLevelScalar(out float pfLevel);
  int k(); int l(); int m(); int n();
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, System.Guid pguidEventContext);
  int GetMute(out bool pbMute);
}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice { int Activate(ref System.Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev); }
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator { int f(); int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint); }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject { }
public class DarlingAudio {
  static IAudioEndpointVolume Vol() {
    var e = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;
    IMMDevice dev = null;
    Marshal.ThrowExceptionForHR(e.GetDefaultAudioEndpoint(0, 1, out dev));
    IAudioEndpointVolume v = null;
    var id = typeof(IAudioEndpointVolume).GUID;
    Marshal.ThrowExceptionForHR(dev.Activate(ref id, 23, 0, out v));
    return v;
  }
  public static float Level { get { float v = -1; Marshal.ThrowExceptionForHR(Vol().GetMasterVolumeLevelScalar(out v)); return v; }
    set { Marshal.ThrowExceptionForHR(Vol().SetMasterVolumeLevelScalar(value, System.Guid.Empty)); } }
  public static bool Muted { get { bool m; Marshal.ThrowExceptionForHR(Vol().GetMute(out m)); return m; }
    set { Marshal.ThrowExceptionForHR(Vol().SetMute(value, System.Guid.Empty)); } }
}
'@
"#;

pub fn parse_volume(out: &str) -> Option<Volume> {
    let (level, muted) = out.trim().split_once(' ')?;
    Some(Volume {
        percent: level.trim().parse::<f64>().ok()?.round() as u32,
        muted: muted.trim().eq_ignore_ascii_case("true"),
    })
}

const READ_VOLUME: &str =
    "\"$([math]::Round([DarlingAudio]::Level * 100)) $([DarlingAudio]::Muted)\"";

pub async fn volume() -> Option<Volume> {
    parse_volume(&ps(&format!("{AUDIO}{READ_VOLUME}"), SHORT).await.stdout)
}

pub async fn set_volume(percent: u32) -> Option<Volume> {
    let p = percent.min(100);
    let unmute = if p > 0 {
        "[DarlingAudio]::Muted = $false; "
    } else {
        ""
    };
    let script = format!(
        "{AUDIO}[DarlingAudio]::Level = {:.2}; {unmute}{READ_VOLUME}",
        p as f32 / 100.0
    );
    parse_volume(&ps(&script, SHORT).await.stdout)
}

pub async fn set_mute(mute: bool) -> Option<Volume> {
    let script = format!("{AUDIO}[DarlingAudio]::Muted = ${mute}; {READ_VOLUME}");
    parse_volume(&ps(&script, SHORT).await.stdout)
}

// ---------------------------------------------------------------- brightness (laptop panels)

pub async fn brightness() -> Option<u32> {
    let o = ps("(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness", SHORT).await;
    o.stdout.trim().parse().ok()
}

pub async fn set_brightness(percent: u32) -> Out {
    let script = format!(
        "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1; Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness=[byte]{}}} | Out-Null",
        percent.clamp(1, 100)
    );
    ps(&script, SHORT).await
}

// ---------------------------------------------------------------- media keys

/// Windows routes media keys to whichever app owns the session (Spotify, browser, VLC…).
pub fn media_key(method: &str) -> Option<u8> {
    Some(match method {
        "Play" | "Pause" | "PlayPause" => 0xB3,
        "Next" => 0xB0,
        "Previous" => 0xB1,
        "Stop" => 0xB2,
        _ => return None,
    })
}

pub async fn press_vk(vk: u8) -> Out {
    ps(&format!("{USER32}[D.W]::keybd_event({vk}, 0, 0, [UIntPtr]::Zero); [D.W]::keybd_event({vk}, 0, 2, [UIntPtr]::Zero)"), SHORT).await
}

// ---------------------------------------------------------------- keyboard

/// Escapes text for `SendKeys`, where `+^%~(){}[]` are control characters.
pub fn sendkeys_text(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '+' | '^' | '%' | '~' | '(' | ')' | '{' | '}' | '[' | ']' => format!("{{{c}}}"),
            '\n' => "{ENTER}".into(),
            '\t' => "{TAB}".into(),
            c => c.to_string(),
        })
        .collect()
}

/// Translates xdotool-style combos ("ctrl+s", "ctrl+shift+t Return") to SendKeys syntax.
pub fn sendkeys_combo(keys: &str) -> String {
    keys.split_whitespace()
        .map(|combo| {
            let parts: Vec<&str> = combo.split('+').collect();
            let (mods, key) = parts.split_at(parts.len().saturating_sub(1));
            let mut out = String::new();
            for m in mods {
                out.push_str(match m.to_lowercase().as_str() {
                    "ctrl" | "control" => "^",
                    "alt" => "%",
                    "shift" => "+",
                    _ => "",
                });
            }
            let key = key.first().copied().unwrap_or("");
            let named = match key.to_lowercase().as_str() {
                "return" | "enter" => "{ENTER}".into(),
                "tab" => "{TAB}".into(),
                "escape" | "esc" => "{ESC}".into(),
                "backspace" => "{BACKSPACE}".into(),
                "delete" => "{DELETE}".into(),
                "space" => " ".into(),
                "up" => "{UP}".into(),
                "down" => "{DOWN}".into(),
                "left" => "{LEFT}".into(),
                "right" => "{RIGHT}".into(),
                "home" => "{HOME}".into(),
                "end" => "{END}".into(),
                "page_up" | "prior" => "{PGUP}".into(),
                "page_down" | "next" => "{PGDN}".into(),
                f if f.len() <= 3 && f.starts_with('f') && f[1..].parse::<u8>().is_ok() => {
                    format!("{{{}}}", f.to_uppercase())
                }
                _ if key.chars().count() == 1 => sendkeys_text(&key.to_lowercase()),
                _ => format!("{{{}}}", key.to_uppercase()),
            };
            out.push_str(&named);
            out
        })
        .collect()
}

pub async fn send_keys(keys: &str) -> Out {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait({})",
        quote(keys)
    );
    ps(&script, Duration::from_secs(60)).await
}

// ---------------------------------------------------------------- notifications, opening, power

pub async fn notify(title: &str, body: &str) -> Out {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $n = New-Object System.Windows.Forms.NotifyIcon; $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; $n.ShowBalloonTip(6000, {}, {}, 'Info'); Start-Sleep -Seconds 7; $n.Dispose()",
        quote(title),
        quote(if body.is_empty() { " " } else { body })
    );
    ps(&script, Duration::from_secs(12)).await
}

/// Opens a file, folder, URL or shortcut with its default handler.
pub async fn open(target: &str) -> Out {
    ps(
        &format!("Start-Process -FilePath {}", quote(target)),
        Duration::from_secs(8),
    )
    .await
}

pub fn power_script(action: &str) -> Option<&'static str> {
    Some(match action {
        "lock" => "rundll32.exe user32.dll,LockWorkStation",
        // SC_MONITORPOWER 2 = off, posted (not sent) so a hung window can't block it.
        "screen_off" => {
            "Add-Type -Namespace D -Name M -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool PostMessage(int h, int m, int w, int l);'; [void][D.M]::PostMessage(0xFFFF, 0x0112, 0xF170, 2)"
        }
        "suspend" => {
            "Add-Type -AssemblyName System.Windows.Forms; [void][System.Windows.Forms.Application]::SetSuspendState('Suspend', $false, $false)"
        }
        "logout" => "shutdown.exe /l",
        "reboot" => "shutdown.exe /r /t 0",
        "shutdown" => "shutdown.exe /s /t 0",
        _ => return None,
    })
}

// ---------------------------------------------------------------- processes

pub async fn processes(sort_mem: bool, limit: usize) -> Value {
    let key = if sort_mem { "WorkingSet64" } else { "CPU" };
    let script = format!(
        "Get-Process | Sort-Object -Property {key} -Descending | Select-Object -First {} | ForEach-Object {{ [pscustomobject]@{{ pid = $_.Id; name = $_.ProcessName; cpu_s = [math]::Round($_.CPU, 1); mem_mb = [math]::Round($_.WorkingSet64 / 1MB) }} }} | ConvertTo-Json -Compress",
        limit.clamp(1, 30)
    );
    let o = ps(&script, SHORT).await;
    serde_json::json!({ "ok": o.ok, "processes": items(&o.stdout) })
}

pub async fn process_exists(name: &str) -> bool {
    !ps(&format!("Get-Process -Name {} -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Id", quote(name)), SHORT)
        .await
        .stdout
        .trim()
        .is_empty()
}

pub async fn process_name(pid: i64) -> String {
    ps(
        &format!("(Get-Process -Id {pid} -ErrorAction SilentlyContinue).ProcessName"),
        SHORT,
    )
    .await
    .stdout
    .trim()
    .to_string()
}

pub async fn kill(name: Option<&str>, pid: Option<i64>) -> Out {
    let target = match (pid, name) {
        (Some(p), _) => format!("-Id {p}"),
        (None, Some(n)) => format!("-Name {}", quote(n)),
        _ => return Out::default(),
    };
    ps(&format!("Stop-Process {target} -ErrorAction Stop"), SHORT).await
}

// ---------------------------------------------------------------- screen

/// Captures every monitor to a PNG at `path` (synchronous: called from a blocking task).
pub fn capture_png(path: &std::path::Path) -> std::io::Result<()> {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); $bmp.Save({}, [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()",
        quote(&path.to_string_lossy())
    );
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encode_command(&script),
        ])
        .status()?;
    if status.success() && path.exists() {
        Ok(())
    } else {
        Err(std::io::Error::other("screen capture failed"))
    }
}

// ---------------------------------------------------------------- apps (Start menu shortcuts)

pub fn start_menu_dirs() -> Vec<std::path::PathBuf> {
    let mut v = vec![];
    for var in ["ProgramData", "APPDATA"] {
        if let Ok(base) = std::env::var(var) {
            v.push(std::path::Path::new(&base).join("Microsoft\\Windows\\Start Menu\\Programs"));
        }
    }
    v
}

/// Shortcuts that are installers' clutter rather than apps.
pub fn is_noise_shortcut(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "uninstall",
        "readme",
        "release notes",
        "documentation",
        "help",
        "website",
        "license",
    ]
    .iter()
    .any(|w| n.contains(w))
}

// ---------------------------------------------------------------- administrator (UAC)

/// Wraps `command` so it runs elevated: Windows shows its own permission prompt (UAC), the
/// command's output is captured through a temp file, and the exit code is passed back.
/// A leading `sudo ` (the model's habit from Linux) is dropped.
pub fn elevated_script(command: &str, out_file: &str) -> String {
    let cmd = command
        .trim()
        .strip_prefix("sudo ")
        .unwrap_or(command.trim());
    let inner = format!("& {{ {cmd} }} *> {}; exit $LASTEXITCODE", quote(out_file));
    format!(
        "try {{ $p = Start-Process -FilePath powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-EncodedCommand','{}' }} catch {{ Write-Error 'The administrator prompt was declined.'; exit 1223 }}; if (Test-Path {q}) {{ Get-Content -Raw {q}; Remove-Item {q} -Force }}; exit $p.ExitCode",
        encode_command(&inner),
        q = quote(out_file)
    )
}

// ---------------------------------------------------------------- microphone (FFmpeg dshow)

/// First audio capture device from `ffmpeg -list_devices true -f dshow -i dummy` (stderr).
pub fn parse_dshow_audio(listing: &str) -> Option<String> {
    parse_dshow_audio_all(listing).into_iter().next()
}

/// Every DirectShow audio capture device FFmpeg lists, in order.
pub fn parse_dshow_audio_all(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter(|l| l.contains("(audio)"))
        .filter_map(|l| l.split('"').nth(1).map(str::to_string))
        .collect()
}

pub fn default_microphone() -> Option<String> {
    microphones().into_iter().next()
}

pub fn microphones() -> Vec<String> {
    let Ok(out) = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-list_devices",
            "true",
            "-f",
            "dshow",
            "-i",
            "dummy",
        ])
        .output()
    else {
        return vec![];
    };
    parse_dshow_audio_all(&String::from_utf8_lossy(&out.stderr))
}

/// The system voice (SAPI) as the last-resort speaker.
pub fn say_script(text: &str, male: bool) -> String {
    let gender = if male { "Male" } else { "Female" };
    format!(
        "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; try {{ $s.SelectVoiceByHints('{gender}') }} catch {{}}; $s.Speak({})",
        quote(text)
    )
}

// ---------------------------------------------------------------- UI Automation (apps)

/// The UI Automation side of [`crate::ui`]: `read` lists the front (or named) window's
/// controls, `act` clicks, focuses or sets the text of one, both as one line of JSON in the
/// same shape the Linux AT-SPI helper prints. A control's key is the window handle plus its
/// RuntimeId, re-found before acting. Password fields are never read or typed into.
const UIA: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace D -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();'
[void][D.Dpi]::SetProcessDPIAware()
$AE = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]
$Keep = @('Button','CheckBox','ComboBox','Edit','Hyperlink','ListItem','MenuItem','RadioButton','Slider','Spinner','TabItem','TreeItem','SplitButton','DataItem','Document')
$Texty = @('Text','Header','HeaderItem','StatusBar','ToolTip','TitleBar','Group')
function Emit($o) { [Console]::Out.WriteLine(($o | ConvertTo-Json -Depth 6 -Compress)) }
function Rect($r) { if ($r.IsEmpty) { $null } else { @([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height) } }
function Win($q) {
  if ($q) {
    $all = $AE::RootElement.FindAll($Scope::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($w in $all) { if ($w.Current.Name -like "*$q*" -and $w.Current.Name -notlike '*Darling*') { return $w } }
    return $null
  }
  return $AE::FromHandle([D.Dpi]::GetForegroundWindow())
}
function ReadWin($a) {
  $w = Win $a.window
  if (-not $w) { return @{ ok = $false; error = "No window matches `"$($a.window)`"." } }
  $cr = New-Object System.Windows.Automation.CacheRequest
  foreach ($p in @($AE::NameProperty, $AE::ControlTypeProperty, $AE::BoundingRectangleProperty, $AE::IsOffscreenProperty, $AE::IsEnabledProperty, $AE::HasKeyboardFocusProperty, $AE::IsPasswordProperty, $AE::IsKeyboardFocusableProperty)) { $cr.Add($p) }
  $cr.Add([System.Windows.Automation.ValuePattern]::Pattern)
  $cr.Add([System.Windows.Automation.TogglePattern]::Pattern)
  $cr.Push()
  try { $found = $w.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition) } finally { $cr.Pop() }
  $hwnd = $w.Current.NativeWindowHandle
  $els = New-Object System.Collections.ArrayList
  $text = New-Object System.Collections.ArrayList
  $tlen = 0
  foreach ($e in $found) {
    if ($els.Count -ge 300) { break }
    $c = $e.Cached
    if ($c.IsOffscreen) { continue }
    $type = $c.ControlType.ProgrammaticName -replace '^ControlType\.', ''
    $name = "$($c.Name)".Trim()
    if ($Keep -contains $type -or ($c.IsKeyboardFocusable -and $name -and $type -ne 'Pane' -and $type -ne 'Window')) {
      if (-not $name -and $type -ne 'Edit' -and $type -ne 'Document') { continue }
      $states = @()
      if ($c.HasKeyboardFocus) { $states += 'focused' }
      if (-not $c.IsEnabled) { $states += 'disabled' }
      $el = @{ key = @{ hwnd = [int64]$hwnd; rid = @($e.GetRuntimeId()) }; role = $type.ToLower(); name = $name.Substring(0, [Math]::Min(120, $name.Length)); states = $states; rect = (Rect $c.BoundingRectangle) }
      if ($c.IsPassword) { $el.value = '(hidden)'; $el.secret = $true }
      elseif ($type -eq 'Edit' -or $type -eq 'ComboBox') {
        $vp = $null
        if ($e.TryGetCachedPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$vp)) { $v = "$($vp.Cached.Value)"; $el.value = $v.Substring(0, [Math]::Min(200, $v.Length)) }
      }
      $tp = $null
      if ($e.TryGetCachedPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$tp)) { if ("$($tp.Cached.ToggleState)" -eq 'On') { $el.states += 'checked' } }
      [void]$els.Add($el)
    } elseif ($Texty -contains $type -and $name -and $tlen -lt 2500) {
      [void]$text.Add($name.Substring(0, [Math]::Min(300, $name.Length))); $tlen += $name.Length
    }
  }
  return @{ ok = $true; window = $w.Current.Name; app = $w.Current.ClassName; elements = @($els); text = @($text); partial = $false }
}
function FindEl($key) {
  $w = $AE::FromHandle([IntPtr][int64]$key.hwnd)
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::RuntimeIdProperty, [int[]]@($key.rid))
  return $w.FindFirst($Scope::Descendants, $cond)
}
function ActOn($a) {
  try { $e = FindEl $a.key } catch { $e = $null }
  if (-not $e) { return @{ ok = $false; error = 'That control is gone; the window changed. Read it again.' } }
  $name = "$($e.Current.Name)".Trim()
  if ($a.expect.name -and $name.Substring(0, [Math]::Min(120, $name.Length)) -ne $a.expect.name) { return @{ ok = $false; error = 'The window changed since it was read. Read it again.' } }
  $out = @{ ok = $true; name = $name; role = ($e.Current.ControlType.ProgrammaticName -replace '^ControlType\.', '').ToLower() }
  $p = $null
  switch ($a.op) {
    'click' {
      if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); $out.via = 'invoke' }
      elseif ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $p.Toggle(); $out.via = 'toggle' }
      elseif ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $p.Select(); $out.via = 'select' }
      elseif ($e.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) { $p.Expand(); $out.via = 'expand' }
      else { $out.ok = $false; $out.via = 'none'; $out.rect = (Rect $e.Current.BoundingRectangle) }
    }
    'focus' { $e.SetFocus(); $out.via = 'focus' }
    'set_text' {
      if ($e.Current.IsPassword) { return @{ ok = $false; error = 'Darling never types into password fields; ask the user to type it.' } }
      if ($e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$p)) {
        $p.SetValue([string]$a.text); Start-Sleep -Milliseconds 150
        $out.value = "$($p.Current.Value)"; $out.ok = ($out.value -eq [string]$a.text); $out.via = 'value'
      } else { $out.ok = $false; $out.via = 'none'; $out.rect = (Rect $e.Current.BoundingRectangle) }
    }
    default { return @{ ok = $false; error = "unknown op $($a.op)" } }
  }
  Start-Sleep -Milliseconds 250
  return $out
}
try {
  $a = ConvertFrom-Json $ArgsJson
  if ($Cmd -eq 'read') { Emit (ReadWin $a) } else { Emit (ActOn $a) }
} catch { Emit @{ ok = $false; error = "$($_.Exception.Message)" } }
"#;

pub fn uia_script(cmd: &str, args_json: &str) -> String {
    format!(
        "$Cmd = {}\n$ArgsJson = {}\n{UIA}",
        quote(cmd),
        quote(args_json)
    )
}

const MOUSE: &str = r#"Add-Type -Namespace D -Name M -MemberDefinition '
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, System.UIntPtr e);
'; [void][D.M]::SetProcessDPIAware();"#;

/// A left click at physical screen pixels.
pub async fn click_at(x: i64, y: i64) -> Out {
    let script = format!(
        "{MOUSE} [void][D.M]::SetCursorPos({x}, {y}); Start-Sleep -Milliseconds 40; [D.M]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [D.M]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)"
    );
    ps(&script, Duration::from_secs(10)).await
}

/// The mouse wheel at a point; `delta` is in wheel units (120 per notch, negative = down).
pub async fn scroll_at(x: i64, y: i64, delta: i32) -> Out {
    let script = format!(
        "{MOUSE} [void][D.M]::SetCursorPos({x}, {y}); [D.M]::mouse_event(0x0800, 0, 0, {delta}, [UIntPtr]::Zero)"
    );
    ps(&script, Duration::from_secs(10)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uia_script_quotes_its_arguments() {
        let s = uia_script("read", r#"{"window":"it's Notepad"}"#);
        assert!(s.starts_with("$Cmd = 'read'\n$ArgsJson = '{\"window\":\"it''s Notepad\"}'"));
        assert!(s.contains("function ReadWin") && s.contains("SetProcessDPIAware"));
        assert!(!s.contains("function Find("), "Find would shadow find.exe");
    }

    #[test]
    fn encodes_utf16le_base64() {
        // "a" -> 61 00 -> YQA=
        assert_eq!(encode_command("a"), "YQA=");
        assert_eq!(quote("it's"), "'it''s'");
    }

    #[test]
    fn parses_cim_stats() {
        let s = parse_stats(
            r#"{"cpu":23,"total_kb":16777216,"free_kb":4194304,"disk_size":500000000000,"disk_free":50000000000,"battery":64,"battery_status":1,"uptime_h":5.5,"host":"PC"}"#,
        );
        assert_eq!(s.cpu, 23.0);
        assert!((s.ram - 75.0).abs() < 0.01);
        assert!((s.disk - 90.0).abs() < 0.01);
        assert_eq!(s.battery.as_ref().unwrap().status, "Discharging");
        assert_eq!(s.host, "PC");
        assert!(parse_stats(r#"{"cpu":1,"battery":null}"#).battery.is_none());
    }

    #[test]
    fn parses_window_lists_single_and_many() {
        let one = parse_windows(r#"{"h":132456,"p":"Code","t":"main.rs - VS Code"}"#);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].xid(), 132456);
        assert_eq!(
            parse_windows(r#"[{"h":1,"p":"a","t":"A"},{"h":2,"p":"b","t":"B"}]"#).len(),
            2
        );
        assert!(parse_windows("").is_empty());
    }

    #[test]
    fn parses_volume_line() {
        let v = parse_volume("45 False").unwrap();
        assert_eq!((v.percent, v.muted), (45, false));
        assert!(parse_volume("100 True").unwrap().muted);
        assert!(parse_volume("garbage").is_none());
    }

    #[test]
    fn translates_keys() {
        assert_eq!(sendkeys_combo("ctrl+s"), "^s");
        assert_eq!(sendkeys_combo("ctrl+shift+t Return"), "^+t{ENTER}");
        assert_eq!(sendkeys_combo("alt+F4"), "%{F4}");
        assert_eq!(sendkeys_combo("Escape"), "{ESC}");
        assert_eq!(sendkeys_text("1+1 (ok)\n"), "1{+}1 {(}ok{)}{ENTER}");
    }

    #[test]
    fn finds_dshow_microphone() {
        let listing = "[dshow @ 0x1] \"Integrated Camera\" (video)\n[dshow @ 0x1] \"Microphone Array (Realtek(R) Audio)\" (audio)\n[dshow @ 0x1]   Alternative name \"@device_cm_{x}\"\n";
        assert_eq!(
            parse_dshow_audio(listing).unwrap(),
            "Microphone Array (Realtek(R) Audio)"
        );
        assert!(parse_dshow_audio("nothing").is_none());
    }

    #[test]
    fn elevation_wraps_and_drops_sudo() {
        let s = elevated_script("sudo winget install x", "C:\\t\\o.txt");
        assert!(s.contains("-Verb RunAs"));
        assert!(s.contains("'C:\\t\\o.txt'"));
        // The inner command is encoded; decode and check it lost the sudo prefix.
        let b64 = s
            .split("'-EncodedCommand','")
            .nth(1)
            .unwrap()
            .split('\'')
            .next()
            .unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let u16s: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let inner = String::from_utf16(&u16s).unwrap();
        assert!(inner.starts_with("& { winget install x }"), "{inner}");
        assert!(media_key("PlayPause").is_some() && media_key("x").is_none());
        assert!(power_script("lock").is_some());
        assert!(is_noise_shortcut("Uninstall Foo") && !is_noise_shortcut("Spotify"));
    }
}
