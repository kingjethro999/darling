//! The user's pictures, videos and music, inside Darling. `find_media` searches the usual
//! folders (and plugged-in drives) by name and puts TV episodes in number order, so "the
//! latest Black Clover episode" is the first hit; `show` puts a file on Darling's media
//! stage, where the shell plays it (see `Host::show_media`).

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::Serialize;

use crate::specialists::{MediaKind, media_kind};

/// A file on the media stage.
#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    /// "image", "video" or "audio".
    pub kind: &'static str,
    pub path: PathBuf,
    pub title: String,
    pub caption: Option<String>,
    /// Seconds into a video or song to start from.
    pub start: f64,
}

pub fn kind_name(k: MediaKind) -> &'static str {
    match k {
        MediaKind::Image => "image",
        MediaKind::Video => "video",
        MediaKind::Audio => "audio",
    }
}

/// A file's name as a title: "Black.Clover.S01E170.1080p.mkv" → "Black Clover S01E170 1080p".
pub fn title_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    stem.replace(['.', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lower-case words of a name, split at anything that isn't a letter or digit.
pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether every query word is in the name (as the start of one of its words), or the
/// query run together is in the name run together ("blackclover").
pub fn matches(name: &str, query: &[String]) -> bool {
    if query.is_empty() {
        return false;
    }
    let ws = words(name);
    query
        .iter()
        .all(|q| ws.iter().any(|w| w.starts_with(q.as_str())))
        || ws.concat().contains(&query.concat())
}

static SXE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bs(\d{1,2})[\s._-]*e(\d{1,4})\b").unwrap());
static NXN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})x(\d{2,3})\b").unwrap());
static EP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b|_)(?:ep|episode|eps|e)[\s._-]*(\d{1,4})(?:\b|_|v\d)").unwrap()
});
static DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s-\s*(\d{1,4})(?:\b|v\d)").unwrap());
static BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d{1,4})\]").unwrap());
static TRAILING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s._-])(\d{1,4})$").unwrap());
/// Release tags that look like numbers but aren't episodes.
static TAGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:\d{3,4}p|[xh]\.?26[45]|10bit|8bit|aac\d?(?:\.\d)?|ddp?\d(?:\.\d)?|5\.1|2\.0)\b|\[[0-9a-f]{8}\]")
        .unwrap()
});

/// A plausible episode number: not a year or a resolution.
fn episode_number(s: &str) -> Option<u32> {
    let n: u32 = s.parse().ok()?;
    let looks_like_year = s.len() == 4 && (1900..=2099).contains(&n);
    let resolution = matches!(n, 360 | 480 | 540 | 576 | 720 | 1080 | 1440 | 2160);
    (n > 0 && n <= 3000 && !looks_like_year && !resolution).then_some(n)
}

/// The season and episode a file name gives, if any: "S01E170", "1x05", "Episode 12",
/// "Show - 170", "[170]", or a number at the end of the name.
pub fn episode(name: &str) -> (Option<u32>, Option<u32>) {
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    if let Some(c) = SXE.captures(&stem).or_else(|| NXN.captures(&stem)) {
        return (c[1].parse().ok(), episode_number(&c[2]));
    }
    let clean = TAGS.replace_all(&stem, " ");
    let clean = clean.trim_end_matches([' ', '.', '_', '-']);
    for re in [&*EP, &*DASH, &*BRACKET, &*TRAILING] {
        for c in re.captures_iter(clean) {
            if let Some(n) = episode_number(&c[1]) {
                return (None, Some(n));
            }
        }
    }
    (None, None)
}

/// One file `find_media` found.
#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    pub path: PathBuf,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<u32>,
    pub kind: &'static str,
    pub size_mb: f64,
    /// Seconds since 1970 of the last change.
    #[serde(skip)]
    pub modified: u64,
}

/// Newest episode first (season, then episode), then the most recently changed.
pub fn order(hits: &mut [Hit]) {
    hits.sort_by(|a, b| {
        let ep = |h: &Hit| {
            (
                h.episode.is_some(),
                h.season.unwrap_or(0),
                h.episode.unwrap_or(0),
            )
        };
        ep(b).cmp(&ep(a)).then(b.modified.cmp(&a.modified))
    });
}

/// Folders searched, in order: the media folders, Desktop, Documents, home (shallow), and
/// drives plugged in under /media, /run/media or /mnt.
pub fn roots() -> Vec<(PathBuf, usize)> {
    let mut out: Vec<(PathBuf, usize)> = vec![];
    for d in [
        dirs::video_dir(),
        dirs::download_dir(),
        dirs::audio_dir(),
        dirs::picture_dir(),
        dirs::desktop_dir(),
        dirs::document_dir(),
    ]
    .into_iter()
    .flatten()
    {
        out.push((d, 6));
    }
    if let Some(h) = dirs::home_dir() {
        out.push((h, 2));
    }
    if cfg!(unix) {
        let user = std::env::var("USER").unwrap_or_default();
        for base in [
            PathBuf::from("/media").join(&user),
            PathBuf::from("/run/media").join(&user),
            PathBuf::from("/mnt"),
        ] {
            out.push((base, 6));
        }
    }
    out
}

const SKIP: &[&str] = &[
    "node_modules",
    "target",
    "venv",
    "site-packages",
    "__pycache__",
    "snap",
    "proc",
    "sys",
    "Library",
    "AppData",
];
const WALK_BUDGET: usize = 80_000;

/// Files under `roots` whose names match the query, of the wanted kind (any media when
/// None), newest episode first. Bounded: hidden folders and build folders are skipped and
/// at most [`WALK_BUDGET`] entries are looked at.
pub fn search(roots: &[(PathBuf, usize)], query: &str, kind: Option<MediaKind>) -> Vec<Hit> {
    let q = words(query);
    let mut hits: Vec<Hit> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut budget = WALK_BUDGET;
    for (root, depth) in roots {
        walk(root, *depth, &mut budget, &mut |p| {
            let Some(k) = media_kind(p) else { return };
            if kind.is_some_and(|want| want != k) {
                return;
            }
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !matches(&name, &q) || !seen.insert(p.to_path_buf()) {
                return;
            }
            let md = std::fs::metadata(p).ok();
            let (season, episode) = episode(&name);
            hits.push(Hit {
                path: p.to_path_buf(),
                name,
                season,
                episode,
                kind: kind_name(k),
                size_mb: md
                    .as_ref()
                    .map_or(0.0, |m| (m.len() as f64 / 1e5).round() / 10.0),
                modified: md
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
            });
        });
        if budget == 0 {
            break;
        }
    }
    order(&mut hits);
    hits
}

fn walk(dir: &Path, depth: usize, budget: &mut usize, found: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let path = e.path();
        if ft.is_dir() {
            if depth > 0 && !SKIP.contains(&name.as_ref()) {
                walk(&path, depth - 1, budget, found);
            }
        } else if ft.is_file() {
            found(&path);
        }
    }
}

/// "S01E170", "Episode 12" or nothing.
pub fn episode_label(h: &Hit) -> Option<String> {
    match (h.season, h.episode) {
        (Some(s), Some(e)) => Some(format!("S{s:02}E{e:02}")),
        (None, Some(e)) => Some(format!("Episode {e}")),
        _ => None,
    }
}

/// How long ago, in words: "today", "3 days ago".
pub fn age(modified: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    match now.saturating_sub(modified) / 86_400 {
        0 => "today".into(),
        1 => "yesterday".into(),
        d if d < 60 => format!("{d} days ago"),
        d => format!("{} months ago", d / 30),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_come_from_the_usual_naming_schemes() {
        let cases = [
            (
                "Black.Clover.S01E170.1080p.WEB.x264.mkv",
                (Some(1), Some(170)),
            ),
            ("Black Clover - 170 [1080p].mkv", (None, Some(170))),
            (
                "[SubsPlease] Black Clover - 12 (1080p) [A1B2C3D4].mkv",
                (None, Some(12)),
            ),
            ("black_clover_ep_045.mp4", (None, Some(45))),
            ("Black Clover Episode 99.mp4", (None, Some(99))),
            ("The Office 3x05.avi", (Some(3), Some(5))),
            ("Black Clover [101].mkv", (None, Some(101))),
            ("Black Clover 170.mp4", (None, Some(170))),
            ("Black Clover E07v2.mkv", (None, Some(7))),
            ("Concert 2019.mp4", (None, None)),
            ("Trailer 1920x1080.mp4", (None, None)),
            ("Holiday clip 720p.mp4", (None, None)),
            ("Song.mp3", (None, None)),
        ];
        for (name, want) in cases {
            assert_eq!(episode(name), want, "{name}");
        }
    }

    #[test]
    fn names_match_by_words_or_run_together() {
        let q = words("black clover");
        assert!(matches("Black.Clover.S01E170.mkv", &q));
        assert!(matches("[SubsPlease] Black Clover - 12.mkv", &q));
        assert!(matches("blackclover_170.mp4", &q));
        assert!(!matches("Black Panther.mp4", &q));
        assert!(!matches("anything.mp4", &[]));
        // Word starts: "clov" finds "Clover".
        assert!(matches("Black Clover 3.mkv", &words("black clov")));
    }

    #[test]
    fn the_newest_episode_comes_first() {
        let hit = |name: &str, modified| {
            let (season, episode) = episode(name);
            Hit {
                path: name.into(),
                name: name.into(),
                season,
                episode,
                kind: "video",
                size_mb: 1.0,
                modified,
            }
        };
        let mut hits = vec![
            hit("Black Clover - 169.mkv", 30),
            hit("Black Clover trailer.mp4", 99),
            hit("Black Clover - 170.mkv", 10),
            hit("Black Clover S02E01.mkv", 5),
        ];
        order(&mut hits);
        let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Black Clover S02E01.mkv",
                "Black Clover - 170.mkv",
                "Black Clover - 169.mkv",
                "Black Clover trailer.mp4"
            ]
        );
        assert_eq!(episode_label(&hits[0]).as_deref(), Some("S02E01"));
        assert_eq!(episode_label(&hits[1]).as_deref(), Some("Episode 170"));
        assert_eq!(episode_label(&hits[3]), None);
    }

    #[test]
    fn search_walks_folders_and_skips_hidden_ones() {
        let dir = std::env::temp_dir().join(format!("darling-media-test-{}", std::process::id()));
        let show = dir.join("Anime/Black Clover");
        std::fs::create_dir_all(&show).unwrap();
        std::fs::create_dir_all(dir.join(".cache")).unwrap();
        for f in [
            "Black Clover - 169.mkv",
            "Black Clover - 170.mkv",
            "notes.txt",
        ] {
            std::fs::write(show.join(f), b"x").unwrap();
        }
        std::fs::write(dir.join(".cache/Black Clover - 999.mkv"), b"x").unwrap();
        std::fs::write(dir.join("Black Clover OST.mp3"), b"x").unwrap();
        let roots = vec![(dir.clone(), 6)];
        let hits = search(&roots, "black clover", Some(MediaKind::Video));
        let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["Black Clover - 170.mkv", "Black Clover - 169.mkv"]);
        let any = search(&roots, "black clover", None);
        assert_eq!(any.len(), 3);
        assert_eq!(
            title_of(Path::new("/x/Black.Clover.S01E170.1080p.mkv")),
            "Black Clover S01E170 1080p"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
