//! "Is there a newer Darling?" Users who installed a release stay on it unless something
//! tells them (EricTechPro and isair update in-app). A full in-app updater needs a signing
//! key pair held by the maintainer; until then Darling checks GitHub's latest release once
//! a day and says when a newer one is out.

use serde_json::Value;
use std::time::Duration;

pub const REPO: &str = "kingjethro999/darling";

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

pub struct Release {
    pub tag: String,
    pub url: String,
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
    is_newer(&tag, env!("CARGO_PKG_VERSION")).then(|| Release {
        url: v["html_url"].as_str().unwrap_or("").to_string(),
        tag,
    })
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
}
