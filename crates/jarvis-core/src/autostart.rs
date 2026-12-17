//! Start Darling when the user logs in, so "Hey Darling" works after a reboot without
//! opening the app first (EricTechPro/jarvis's autostart; isair/jarvis starts with the
//! system too). Linux: an XDG autostart entry; Windows: the per-user Run key; macOS: a
//! LaunchAgent in ~/Library/LaunchAgents. Darling then
//! starts hidden in the tray (`--background`). Every change is read back.

use std::path::{Path, PathBuf};

/// The flag the login entry passes: start in the tray, window hidden, no greeting.
pub const BACKGROUND_FLAG: &str = "--background";

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "Darling";

/// `~/.config/autostart/darling.desktop`.
pub fn desktop_file() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("autostart")
            .join("darling.desktop"),
    )
}

/// The autostart entry for this executable. Paths with spaces are quoted, as the
/// Desktop Entry spec requires.
pub fn desktop_entry(exe: &Path) -> String {
    let exe = exe.to_string_lossy();
    let exec = if exe.contains([' ', '"', '\\']) {
        format!("\"{}\"", exe.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        exe.into_owned()
    };
    format!(
        "[Desktop Entry]\nType=Application\nName=Darling\nComment=Desktop AI assistant: say \"Hey Darling\"\nExec={exec} {BACKGROUND_FLAG}\nIcon=jarvis\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=5\n"
    )
}

/// The command the Windows Run key holds.
pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {BACKGROUND_FLAG}", exe.display())
}

/// Whether Darling starts at login, pointing at `exe`.
pub fn is_on(exe: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE])
            .output()
            .is_ok_and(|o| {
                o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&run_command(exe))
            })
    }
    #[cfg(target_os = "macos")]
    {
        crate::mac::launch_agent_path()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .is_some_and(|s| s == crate::mac::launch_agent(exe))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        desktop_file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .is_some_and(|s| s == desktop_entry(exe))
    }
}

/// Turns starting at login on or off for `exe`, then reads it back.
pub fn set(enabled: bool, exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let out = if enabled {
            std::process::Command::new("reg")
                .args(["add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d"])
                .arg(run_command(exe))
                .arg("/f")
                .output()
        } else {
            std::process::Command::new("reg")
                .args(["delete", RUN_KEY, "/v", VALUE, "/f"])
                .output()
        };
        // Deleting a value that isn't there fails; that's already the wanted state.
        if let Err(e) = out {
            return Err(e.to_string());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let file = crate::mac::launch_agent_path().ok_or("No home folder")?;
        if enabled {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&file, crate::mac::launch_agent(exe)).map_err(|e| e.to_string())?;
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let file = desktop_file().ok_or("No config folder")?;
        if enabled {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&file, desktop_entry(exe)).map_err(|e| e.to_string())?;
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        }
    }
    if is_on(exe) == enabled {
        Ok(())
    } else {
        Err(format!(
            "Starting at login is still {} after the change.",
            if enabled { "off" } else { "on" }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_runs_in_the_background_and_quotes_spaces() {
        let e = desktop_entry(Path::new("/usr/bin/jarvis"));
        assert!(e.starts_with("[Desktop Entry]\n"));
        assert!(e.contains("\nExec=/usr/bin/jarvis --background\n"));
        assert!(e.contains("X-GNOME-Autostart-enabled=true"));
        let spaced = desktop_entry(Path::new("/opt/My Apps/jarvis"));
        assert!(spaced.contains("Exec=\"/opt/My Apps/jarvis\" --background"));
        assert_eq!(
            run_command(Path::new(r"C:\Program Files\Darling\jarvis.exe")),
            r#""C:\Program Files\Darling\jarvis.exe" --background"#
        );
    }
}
