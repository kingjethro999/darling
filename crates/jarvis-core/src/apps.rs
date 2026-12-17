//! Installed-application index: `.desktop` files on Linux, Start-menu shortcuts on Windows,
//! `.app` bundles in the Applications folders on macOS.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, serde::Serialize)]
pub struct App {
    pub id: String,
    #[serde(skip)]
    pub file: PathBuf,
    pub name: String,
    pub generic: String,
    #[serde(skip)]
    pub keywords: String,
    #[serde(skip)]
    pub wm_class: String,
}

static CACHE: Mutex<Option<(Instant, Vec<App>)>> = Mutex::new(None);

/// One Start-menu shortcut as an app (Windows). Launching opens the shortcut itself.
pub fn app_from_shortcut(path: &Path) -> Option<App> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    if crate::win::is_noise_shortcut(&name) {
        return None;
    }
    Some(App {
        id: path.file_name()?.to_string_lossy().into_owned(),
        file: path.to_path_buf(),
        generic: String::new(),
        keywords: String::new(),
        wm_class: name.split_whitespace().next().unwrap_or("").to_string(),
        name,
    })
}

/// One `.app` bundle as an app (macOS). Its window "class" is the app's process name,
/// which is the bundle's name.
pub fn app_from_bundle(path: &Path) -> Option<App> {
    if path.extension().is_none_or(|e| e != "app") {
        return None;
    }
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(App {
        id: path.file_name()?.to_string_lossy().into_owned(),
        file: path.to_path_buf(),
        generic: String::new(),
        keywords: String::new(),
        wm_class: name.clone(),
        name,
    })
}

fn collect_shortcuts(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && depth < 3 {
            collect_shortcuts(&p, depth + 1, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            out.push(p);
        }
    }
}

fn dirs_to_scan() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    vec![
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        "/usr/share/applications".into(),
        "/usr/local/share/applications".into(),
        "/var/lib/snapd/desktop/applications".into(),
        "/var/lib/flatpak/exports/share/applications".into(),
    ]
}

pub fn parse_desktop(text: &str, file: &Path) -> Option<App> {
    let mut in_main = false;
    let (mut name, mut generic, mut keywords, mut wm_class, mut kind) =
        (None, None, None, None, None);
    let mut hidden = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().to_string();
        match k.trim() {
            "Name" => name = Some(v),
            "GenericName" => generic = Some(v),
            "Keywords" => keywords = Some(v),
            "StartupWMClass" => wm_class = Some(v),
            "Type" => kind = Some(v),
            "NoDisplay" | "Hidden" if v.eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden || kind.as_deref().is_some_and(|k| k != "Application") {
        return None;
    }
    Some(App {
        id: file.file_name()?.to_string_lossy().into_owned(),
        file: file.to_path_buf(),
        name: name?,
        generic: generic.unwrap_or_default(),
        keywords: keywords.unwrap_or_default(),
        wm_class: wm_class.unwrap_or_default(),
    })
}

pub fn list_apps() -> Vec<App> {
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, apps)) = cache.as_ref()
        && t.elapsed() < Duration::from_secs(60)
    {
        return apps.clone();
    }
    let mut seen = std::collections::HashSet::new();
    let mut apps = vec![];
    if cfg!(windows) {
        let mut links = vec![];
        for dir in crate::win::start_menu_dirs() {
            collect_shortcuts(&dir, 0, &mut links);
        }
        links.sort();
        for app in links.iter().filter_map(|l| app_from_shortcut(l)) {
            if seen.insert(app.name.to_lowercase()) {
                apps.push(app);
            }
        }
        *cache = Some((Instant::now(), apps.clone()));
        return apps;
    }
    if cfg!(target_os = "macos") {
        for dir in crate::mac::app_dirs() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut bundles: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            bundles.sort();
            for app in bundles.iter().filter_map(|b| app_from_bundle(b)) {
                if seen.insert(app.name.to_lowercase()) {
                    apps.push(app);
                }
            }
        }
        *cache = Some((Instant::now(), apps.clone()));
        return apps;
    }
    for dir in dirs_to_scan() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.extension().is_none_or(|e| e != "desktop") {
                continue;
            }
            let id = path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            if seen.contains(&id) {
                continue; // user entries shadow system ones
            }
            if let Some(app) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| parse_desktop(&t, &path))
            {
                seen.insert(id);
                apps.push(app);
            }
        }
    }
    *cache = Some((Instant::now(), apps.clone()));
    apps
}

fn norm(s: &str) -> String {
    let lowered: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    lowered.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn score(app: &App, q: &str) -> u32 {
    let name = norm(&app.name);
    let id = norm(app.id.trim_end_matches(".desktop"));
    let has_word = |s: &str| s.split(' ').any(|w| w == q);
    if name == q || id == q || id.ends_with(&format!(" {q}")) {
        100
    } else if name.starts_with(q) {
        80
    } else if has_word(&name) || has_word(&id) {
        70
    } else if name.contains(q) || id.contains(q) {
        60
    } else if norm(&app.generic).contains(q) {
        40
    } else if norm(&app.keywords).contains(q) {
        30
    } else {
        0
    }
}

pub fn find_apps(query: &str, limit: usize) -> Vec<(App, u32)> {
    let q = norm(query);
    let mut hits: Vec<_> = list_apps()
        .into_iter()
        .map(|a| {
            let s = score(&a, &q);
            (a, s)
        })
        .filter(|(_, s)| *s > 0)
        .collect();
    hits.sort_by(|(a, sa), (b, sb)| sb.cmp(sa).then(a.name.len().cmp(&b.name.len())));
    hits.truncate(limit);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    const FF: &str = "[Desktop Entry]\nName=Firefox Web Browser\nGenericName=Web Browser\nType=Application\nStartupWMClass=firefox\n[Desktop Action new]\nName=New Window\n";

    #[test]
    fn parses_main_group_only() {
        let a = parse_desktop(FF, Path::new("/x/firefox.desktop")).unwrap();
        assert_eq!(a.name, "Firefox Web Browser");
        assert_eq!(a.wm_class, "firefox");
    }

    #[test]
    fn skips_hidden() {
        assert!(
            parse_desktop(
                "[Desktop Entry]\nName=X\nNoDisplay=true\n",
                Path::new("/x/x.desktop")
            )
            .is_none()
        );
    }

    #[test]
    fn scores_sensibly() {
        let a = parse_desktop(FF, Path::new("/x/firefox.desktop")).unwrap();
        assert_eq!(score(&a, "firefox"), 100);
        assert_eq!(score(&a, "browser"), 70);
        assert_eq!(score(&a, "zzz"), 0);
    }

    #[test]
    fn app_bundles_become_apps() {
        let a = app_from_bundle(Path::new("/Applications/Visual Studio Code.app")).unwrap();
        assert_eq!(a.name, "Visual Studio Code");
        assert_eq!(a.wm_class, "Visual Studio Code");
        assert!(app_from_bundle(Path::new("/Applications/readme.txt")).is_none());
    }
}
