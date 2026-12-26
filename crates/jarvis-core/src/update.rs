//! Release checking, install-method detection, and SHA-256-verified update downloads.
//!
//! When `src-tauri/packaging/updater.pubkey` is populated, the desktop shell prefers
//! signed `tauri-plugin-updater` updates (verified against `latest.json`). Until then
//! (and for native Linux `.deb` / `.rpm` packages), it falls back to verifying downloads
//! from GitHub Releases against the published `SHA256SUMS` file.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, path::PathBuf, time::Duration};

pub const REPO: &str = "kingjethro999/darling";

/// How Darling was installed on this machine, which decides how updates are applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallKind {
    AppImage(PathBuf),
    Deb,
    Rpm,
    Snap,
    WindowsNsis,
    MacOs,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub assets: Vec<Asset>,
}

/// `v0.24.1` or `0.24.1` → (0, 24, 1).
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.trim().trim_start_matches('v').split('.');
    let parse = |p: Option<&str>| -> Option<u64> {
        p?.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    };
    Some((parse(it.next())?, parse(it.next())?, parse(it.next())?))
}

/// True when `latest` is a newer version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// The latest published release, when it's newer than this build.
pub async fn newer_release(http: &reqwest::Client) -> Option<Release> {
    let v: Value = http
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    if !is_newer(&tag, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let assets = v["assets"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    Some(Asset {
                        name: a["name"].as_str()?.to_string(),
                        url: a["browser_download_url"].as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Release {
        url: v["html_url"].as_str().unwrap_or("").to_string(),
        tag,
        assets,
    })
}

/// Detects how the running Darling binary was installed.
pub fn detect_install_kind() -> InstallKind {
    #[cfg(windows)]
    {
        return InstallKind::WindowsNsis;
    }
    #[cfg(target_os = "macos")]
    {
        return InstallKind::MacOs;
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("SNAP").is_some() {
            return InstallKind::Snap;
        }
        if let Some(appimage) = std::env::var_os("APPIMAGE") {
            let p = PathBuf::from(appimage);
            if p.as_os_str().len() > 0 && p.is_file() {
                return InstallKind::AppImage(p);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            let exe_str = exe.to_string_lossy();
            if std::process::Command::new("dpkg-query")
                .args(["-S", exe_str.as_ref()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
                || exe == PathBuf::from("/usr/bin/jarvis")
            {
                return InstallKind::Deb;
            }
            if std::process::Command::new("rpm")
                .args(["-qf", exe_str.as_ref()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
            {
                return InstallKind::Rpm;
            }
        }
        InstallKind::Other
    }
}

/// Parses a standard `sha256sum` listing (`<hex>  <name>` or `<hex> *<name>`).
pub fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let Some(hash) = parts.next() else { continue };
        let Some(rest) = parts.next() else { continue };
        let name = rest.trim().trim_start_matches('*');
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) && !name.is_empty() {
            map.insert(name.to_string(), hash.to_ascii_lowercase());
        }
    }
    map
}

/// Verifies `bytes` against an expected hex-encoded SHA-256 digest.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    actual == expected
}

/// Chooses the right release asset for `kind` and CPU `arch` (`x86_64`, `aarch64`, etc.).
pub fn pick_asset<'a>(assets: &'a [Asset], kind: &InstallKind, arch: &str) -> Option<&'a Asset> {
    let find_suffix = |suffixes: &[&str]| {
        suffixes
            .iter()
            .find_map(|s| assets.iter().find(|a| a.name.ends_with(s)))
    };
    match (kind, arch) {
        (InstallKind::Deb, "x86_64") => find_suffix(&["_amd64.deb"]),
        (InstallKind::Deb, "aarch64") => find_suffix(&["_arm64.deb"]),
        (InstallKind::Rpm, "x86_64") => find_suffix(&[".x86_64.rpm", "_x86_64.rpm"]),
        (InstallKind::Rpm, "aarch64") => find_suffix(&[".aarch64.rpm", "_aarch64.rpm"]),
        (InstallKind::AppImage(_), "x86_64") => {
            find_suffix(&["_amd64.AppImage", "_x86_64.AppImage"])
        }
        (InstallKind::AppImage(_), "aarch64") => {
            find_suffix(&["_aarch64.AppImage", "_arm64.AppImage"])
        }
        (InstallKind::WindowsNsis, "x86_64") => find_suffix(&["_x64-setup.exe", "-setup.exe"]),
        (InstallKind::WindowsNsis, "aarch64") => find_suffix(&["_arm64-setup.exe", "-setup.exe"]),
        _ => None,
    }
}

/// Downloads `asset` into a private temp directory and verifies its SHA-256 against
/// `SHA256SUMS` from the same release. Refuses downloads when `SHA256SUMS` is missing
/// or the checksum does not match.
pub async fn download_verified(
    http: &reqwest::Client,
    release: &Release,
    asset: &Asset,
) -> Result<PathBuf> {
    let sums_asset = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .context("Release has no SHA256SUMS file; refusing unverified download.")?;
    let sums_text = http
        .get(&sums_asset.url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("Failed to fetch SHA256SUMS")?
        .error_for_status()
        .context("SHA256SUMS returned an error")?
        .text()
        .await
        .context("Failed to read SHA256SUMS")?;
    let sums = parse_sha256sums(&sums_text);
    let expected = sums
        .get(&asset.name)
        .with_context(|| format!("SHA256SUMS does not list {}", asset.name))?;

    let bytes = http
        .get(&asset.url)
        .timeout(Duration::from_secs(180))
        .send()
        .await
        .with_context(|| format!("Failed to download {}", asset.name))?
        .error_for_status()
        .with_context(|| format!("Download error for {}", asset.name))?
        .bytes()
        .await
        .with_context(|| format!("Failed to read {}", asset.name))?;

    if !verify_sha256(&bytes, expected) {
        bail!("SHA-256 verification failed for {}", asset.name);
    }

    let dir = std::env::temp_dir().join(format!(
        "darling-update-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    std::fs::create_dir_all(&dir).context("Failed to create temp update directory")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let out = dir.join(&asset.name);
    if let Err(e) = std::fs::write(&out, &bytes) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e).with_context(|| format!("Failed to save {}", asset.name));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.24.10", "0.24.9"));
        assert!(is_newer("v1.0.0", "0.99.9"));
        assert!(!is_newer("v0.24.1", "0.24.1"));
        assert!(!is_newer("v0.23.9", "0.24.0"));
        assert!(!is_newer("nightly", "0.24.0"));
        assert_eq!(parse_version("v0.20.7"), Some((0, 20, 7)));
    }

    #[test]
    fn parses_and_verifies_sha256sums() {
        let digest = Sha256::digest(b"darling-update");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let listing = format!(
            "{hex}  Darling_0.47.0_amd64.deb\n{} *Darling_0.47.0_x64-setup.exe\nnot-a-hash file\n",
            hex.to_uppercase()
        );
        let map = parse_sha256sums(&listing);
        assert_eq!(map.get("Darling_0.47.0_amd64.deb"), Some(&hex));
        assert_eq!(map.get("Darling_0.47.0_x64-setup.exe"), Some(&hex));
        assert!(!map.contains_key("file"));
        assert!(verify_sha256(b"darling-update", &hex));
        assert!(!verify_sha256(b"tampered", &hex));
        assert!(!verify_sha256(b"darling-update", "abc"));
    }

    #[test]
    fn picks_matching_asset_by_kind_and_arch() {
        let asset = |name: &str| Asset {
            name: name.to_string(),
            url: format!("https://example.invalid/{name}"),
        };
        let assets = vec![
            asset("Darling_0.47.0_amd64.deb"),
            asset("Darling_0.47.0_arm64.deb"),
            asset("Darling-0.47.0-1.x86_64.rpm"),
            asset("Darling-0.47.0-1.aarch64.rpm"),
            asset("Darling_0.47.0_amd64.AppImage"),
            asset("Darling_0.47.0_aarch64.AppImage"),
            asset("Darling_0.47.0_x64-setup.exe"),
            asset("Darling_0.47.0_arm64-setup.exe"),
        ];
        assert_eq!(
            pick_asset(&assets, &InstallKind::Deb, "x86_64").map(|a| a.name.as_str()),
            Some("Darling_0.47.0_amd64.deb")
        );
        assert_eq!(
            pick_asset(&assets, &InstallKind::Deb, "aarch64").map(|a| a.name.as_str()),
            Some("Darling_0.47.0_arm64.deb")
        );
        assert_eq!(
            pick_asset(&assets, &InstallKind::Rpm, "x86_64").map(|a| a.name.as_str()),
            Some("Darling-0.47.0-1.x86_64.rpm")
        );
        assert_eq!(
            pick_asset(&assets, &InstallKind::Rpm, "aarch64").map(|a| a.name.as_str()),
            Some("Darling-0.47.0-1.aarch64.rpm")
        );
        assert_eq!(
            pick_asset(
                &assets,
                &InstallKind::AppImage(PathBuf::from("/tmp/x")),
                "x86_64"
            )
            .map(|a| a.name.as_str()),
            Some("Darling_0.47.0_amd64.AppImage")
        );
        assert_eq!(
            pick_asset(
                &assets,
                &InstallKind::AppImage(PathBuf::from("/tmp/x")),
                "aarch64"
            )
            .map(|a| a.name.as_str()),
            Some("Darling_0.47.0_aarch64.AppImage")
        );
        assert_eq!(
            pick_asset(&assets, &InstallKind::WindowsNsis, "x86_64").map(|a| a.name.as_str()),
            Some("Darling_0.47.0_x64-setup.exe")
        );
        assert_eq!(
            pick_asset(&assets, &InstallKind::WindowsNsis, "aarch64").map(|a| a.name.as_str()),
            Some("Darling_0.47.0_arm64-setup.exe")
        );
        assert!(pick_asset(&assets, &InstallKind::Snap, "x86_64").is_none());
        assert!(pick_asset(&assets, &InstallKind::MacOs, "aarch64").is_none());
    }
}
