//! Administrator access.
//!
//! Linux: the password lives only in process memory (zeroed on drop), is verified with
//! `sudo -v` before being kept, and is handed to `sudo` through a private askpass helper —
//! never on a command line, never on disk, never to the AI.
//!
//! Windows: there is no password at all. Unlocking turns admin mode on; each admin command
//! then runs through `Start-Process -Verb RunAs`, so Windows shows its own permission
//! prompt (UAC) and the user approves it there.
#![cfg_attr(windows, allow(unused_imports, dead_code))]

use anyhow::{Context, Result, bail};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{path::PathBuf, process::Stdio, sync::Mutex, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command};
use zeroize::Zeroizing;

const PW_ENV: &str = "DARLING_SUDO_PW";

pub struct Sudo {
    password: Mutex<Option<Zeroizing<String>>>,
    askpass: PathBuf,
}

fn runtime_dir() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("darling")
}

impl Sudo {
    #[cfg(windows)]
    pub fn new() -> Result<Self> {
        Ok(Sudo {
            password: Mutex::new(None),
            askpass: PathBuf::new(),
        })
    }

    #[cfg(unix)]
    pub fn new() -> Result<Self> {
        let dir = runtime_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        let askpass = dir.join("askpass");
        // Prints the password from the environment of the sudo process that runs it.
        std::fs::write(
            &askpass,
            format!("#!/bin/sh\nprintf '%s\\n' \"${PW_ENV}\"\n"),
        )?;
        std::fs::set_permissions(&askpass, std::fs::Permissions::from_mode(0o700))?;
        Ok(Sudo {
            password: Mutex::new(None),
            askpass,
        })
    }

    pub fn unlocked(&self) -> bool {
        self.password
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    pub fn lock(&self) {
        *self.password.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Windows: turns admin mode on. Each admin command still needs the user's yes in the
    /// Windows permission prompt, so nothing is stored.
    #[cfg(windows)]
    pub async fn unlock(&self, _password: String) -> Result<()> {
        *self.password.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Zeroizing::new(String::new()));
        Ok(())
    }

    /// Verifies the password with `sudo -k -S -v` and keeps it only if it is correct.
    #[cfg(unix)]
    pub async fn unlock(&self, password: String) -> Result<()> {
        let password = Zeroizing::new(password);
        if password.is_empty() {
            bail!("Password is empty.");
        }
        let mut child = Command::new("sudo")
            .args(["-k", "-S", "-p", "", "-v"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("sudo is not available")?;
        if let Some(mut stdin) = child.stdin.take() {
            let line = Zeroizing::new(format!("{}\n", password.as_str()));
            stdin.write_all(line.as_bytes()).await?;
        }
        let out = tokio::time::timeout(Duration::from_secs(10), child.wait_with_output())
            .await
            .context("sudo timed out")??;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            if err.contains("not in the sudoers") {
                bail!("This account is not allowed to use sudo.");
            }
            bail!("Incorrect password.");
        }
        *self.password.lock().unwrap_or_else(|e| e.into_inner()) = Some(password);
        Ok(())
    }

    /// Builds an elevated PowerShell run of `command` (Windows asks the user via UAC).
    /// Returns None if admin mode is off.
    #[cfg(windows)]
    pub fn command(&self, command: &str) -> Option<Command> {
        if !self.unlocked() {
            return None;
        }
        let out = std::env::temp_dir().join(format!(
            "darling-admin-{}-{}.txt",
            std::process::id(),
            chrono::Utc::now().timestamp_millis()
        ));
        let script = crate::win::elevated_script(command, &out.to_string_lossy());
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &crate::win::encode_command(&script),
        ]);
        Some(cmd)
    }

    /// Builds a bash invocation where every `sudo` in `command` authenticates with the kept password.
    /// Returns None if admin access is locked.
    #[cfg(unix)]
    pub fn command(&self, command: &str) -> Option<Command> {
        let pw = self
            .password
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        // `sudo` becomes a function that passes the password only to sudo/askpass;
        // sudo's env_reset strips it from the command that runs as root.
        let prelude = format!(
            "__dpw=\"${PW_ENV}\"; unset {PW_ENV}; sudo() {{ {PW_ENV}=\"$__dpw\" SUDO_ASKPASS='{}' command sudo -A \"$@\"; }}; ",
            self.askpass.display()
        );
        let mut cmd = Command::new("/bin/bash");
        cmd.arg("-c")
            .arg(format!("{prelude}{command}"))
            .env(PW_ENV, pw.as_str());
        Some(cmd)
    }
}

/// True if the command invokes sudo (as a word, not inside another word).
pub fn uses_sudo(command: &str) -> bool {
    command
        .split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '`'))
        .any(|w| w == "sudo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_sudo() {
        assert!(uses_sudo("sudo apt update"));
        assert!(uses_sudo("apt list && sudo apt upgrade -y"));
        assert!(uses_sudo("(sudo ls)"));
        assert!(!uses_sudo("echo pseudo"));
        assert!(!uses_sudo("ls ~/sudoers-notes"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn locked_by_default_and_rejects_empty() {
        let s = Sudo::new().unwrap();
        assert!(!s.unlocked());
        assert!(s.command("sudo true").is_none());
        assert!(s.unlock(String::new()).await.is_err());
    }
}
