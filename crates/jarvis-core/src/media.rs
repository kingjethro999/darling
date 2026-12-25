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

/// Commands sent to Darling's built-in media stage (`<video>` / `<audio>`).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum MediaCmd {
    Pause,
    Play,
    Toggle,
    Seek { seconds: f64 },
    SeekBy { delta: f64 },
    Rate { speed: f64 },
    Mute { muted: bool },
    Fullscreen { on: bool },
}

/// Horizontal or vertical flip direction for FFmpeg edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlipDir {
    Horizontal,
    Vertical,
}

/// Supported argv-safe local FFmpeg image and video edit operations.
#[derive(Clone, Debug, PartialEq)]
pub enum EditOp {
    Trim {
        start: Option<f64>,
        end: Option<f64>,
        duration: Option<f64>,
        reencode: bool,
    },
    ExtractFrame {
        at: f64,
    },
    ExtractAudio,
    Resize {
        width: Option<u32>,
        height: Option<u32>,
    },
    Crop {
        width: u32,
        height: u32,
        x: u32,
        y: u32,
    },
    Rotate {
        degrees: u16,
    },
    Flip {
        direction: FlipDir,
    },
    Adjust {
        brightness: Option<f32>,
        contrast: Option<f32>,
        saturation: Option<f32>,
        grayscale: bool,
        blur: Option<f32>,
        sharpen: bool,
    },
    Speed {
        factor: f32,
    },
    Mute,
    ToGif {
        fps: u32,
        width: u32,
    },
    Convert,
}

fn atempo_chain(factor: f32) -> String {
    let mut rem = factor.clamp(0.25, 4.0) as f64;
    let mut parts = Vec::new();
    while rem > 2.0 + 1e-6 {
        parts.push("atempo=2.0".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 - 1e-6 {
        parts.push("atempo=0.5".to_string());
        rem /= 0.5;
    }
    parts.push(format!("atempo={rem:.4}"));
    parts.join(",")
}

/// Builds an argv vector for `ffmpeg` without any shell interpolation.
pub fn build_ffmpeg_edit(input: &Path, output: &Path, op: &EditOp) -> anyhow::Result<Vec<String>> {
    let in_s = input.to_string_lossy().into_owned();
    let out_s = output.to_string_lossy().into_owned();
    let is_image = media_kind(input) == Some(MediaKind::Image);
    let mut args = vec![
        "-y".into(),
        "-nostdin".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
    ];
    match op {
        EditOp::Trim {
            start,
            end,
            duration,
            reencode,
        } => {
            if let Some(s) = start {
                args.extend(["-ss".into(), format!("{:.3}", s.max(0.0))]);
            }
            args.extend(["-i".into(), in_s]);
            if let Some(d) = duration {
                args.extend(["-t".into(), format!("{:.3}", d.max(0.05))]);
            } else if let Some(e) = end {
                let s = start.unwrap_or(0.0).max(0.0);
                if *e <= s {
                    anyhow::bail!("Trim end must be greater than start.");
                }
                args.extend(["-t".into(), format!("{:.3}", e - s)]);
            }
            if *reencode {
                args.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                    "-c:a".into(),
                    "aac".into(),
                ]);
            } else {
                args.extend(["-c".into(), "copy".into()]);
            }
        }
        EditOp::ExtractFrame { at } => {
            args.extend([
                "-ss".into(),
                format!("{:.3}", at.max(0.0)),
                "-i".into(),
                in_s,
                "-frames:v".into(),
                "1".into(),
            ]);
        }
        EditOp::ExtractAudio => {
            args.extend(["-i".into(), in_s, "-vn".into()]);
            match output
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref()
            {
                Some("wav") => args.extend(["-c:a".into(), "pcm_s16le".into()]),
                Some("m4a") => {
                    args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()])
                }
                _ => args.extend([
                    "-c:a".into(),
                    "libmp3lame".into(),
                    "-q:a".into(),
                    "2".into(),
                ]),
            }
        }
        EditOp::Resize { width, height } => {
            let (Some(w), h) = (*width, *height) else {
                let Some(h) = *height else {
                    anyhow::bail!("Resize needs width or height.");
                };
                let w_expr = if is_image { "-1" } else { "-2" };
                args.extend([
                    "-i".into(),
                    in_s,
                    "-vf".into(),
                    format!("scale={w_expr}:{h}"),
                ]);
                if !is_image {
                    args.extend(["-c:a".into(), "copy".into()]);
                }
                args.push(out_s);
                return Ok(args);
            };
            let h_expr = match h {
                Some(hv) => hv.to_string(),
                None if is_image => "-1".into(),
                None => "-2".into(),
            };
            args.extend([
                "-i".into(),
                in_s,
                "-vf".into(),
                format!("scale={w}:{h_expr}"),
            ]);
            if !is_image {
                args.extend(["-c:a".into(), "copy".into()]);
            }
        }
        EditOp::Crop {
            width,
            height,
            x,
            y,
        } => {
            if *width == 0 || *height == 0 {
                anyhow::bail!("Crop width and height must be positive.");
            }
            args.extend([
                "-i".into(),
                in_s,
                "-vf".into(),
                format!("crop={width}:{height}:{x}:{y}"),
            ]);
            if !is_image {
                args.extend(["-c:a".into(), "copy".into()]);
            }
        }
        EditOp::Rotate { degrees } => {
            let vf = match degrees {
                90 => "transpose=1",
                180 => "transpose=2,transpose=2",
                270 => "transpose=2",
                _ => anyhow::bail!("Rotate degrees must be 90, 180, or 270."),
            };
            args.extend(["-i".into(), in_s, "-vf".into(), vf.into()]);
            if !is_image {
                args.extend(["-c:a".into(), "copy".into()]);
            }
        }
        EditOp::Flip { direction } => {
            let vf = match direction {
                FlipDir::Horizontal => "hflip",
                FlipDir::Vertical => "vflip",
            };
            args.extend(["-i".into(), in_s, "-vf".into(), vf.into()]);
            if !is_image {
                args.extend(["-c:a".into(), "copy".into()]);
            }
        }
        EditOp::Adjust {
            brightness,
            contrast,
            saturation,
            grayscale,
            blur,
            sharpen,
        } => {
            let mut filters = Vec::new();
            if brightness.is_some() || contrast.is_some() || saturation.is_some() {
                let mut eq = Vec::new();
                if let Some(b) = brightness {
                    eq.push(format!("brightness={:.3}", b.clamp(-1.0, 1.0)));
                }
                if let Some(c) = contrast {
                    eq.push(format!("contrast={:.3}", c.clamp(0.1, 3.0)));
                }
                if let Some(s) = saturation {
                    eq.push(format!("saturation={:.3}", s.clamp(0.0, 3.0)));
                }
                filters.push(format!("eq={}", eq.join(":")));
            }
            if *grayscale {
                filters.push("hue=s=0".into());
            }
            if let Some(r) = blur {
                let rad = r.clamp(0.5, 20.0).round() as u32;
                filters.push(format!("boxblur={rad}:1"));
            }
            if *sharpen {
                filters.push("unsharp=5:5:1.0:5:5:0.0".into());
            }
            if filters.is_empty() {
                anyhow::bail!(
                    "Adjust needs at least one of brightness, contrast, saturation, grayscale, blur, or sharpen."
                );
            }
            args.extend(["-i".into(), in_s, "-vf".into(), filters.join(",")]);
            if !is_image {
                args.extend(["-c:a".into(), "copy".into()]);
            }
        }
        EditOp::Speed { factor } => {
            let f = factor.clamp(0.25, 4.0);
            args.extend([
                "-i".into(),
                in_s,
                "-filter:v".into(),
                format!("setpts={:.4}*PTS", 1.0 / f),
                "-filter:a".into(),
                atempo_chain(f),
            ]);
        }
        EditOp::Mute => {
            args.extend([
                "-i".into(),
                in_s,
                "-c:v".into(),
                "copy".into(),
                "-an".into(),
            ]);
        }
        EditOp::ToGif { fps, width } => {
            let fps = (*fps).clamp(1, 30);
            let width = (*width).clamp(120, 1280);
            let fc = format!(
                "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
            );
            args.extend(["-i".into(), in_s, "-vf".into(), fc]);
        }
        EditOp::Convert => {
            args.extend(["-i".into(), in_s]);
        }
    }
    args.push(out_s);
    Ok(args)
}

/// Parses spoken or typed timestamps into seconds:
/// `"59:02"` → 3542, `"1:02:15"` → 3735, `"59.02"` → 3542 (mm.ss when 2 digits < 60),
/// `"59m 2s"` / `"59 minutes 2 seconds"` / `"1 hour 5 minutes"` / `"90s"` / `"120"`.
pub fn parse_timestamp(raw: &str) -> Option<f64> {
    static HMS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d{1,2}):(\d{1,2}):(\d{2})$").unwrap());
    static MS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,3}):(\d{2})$").unwrap());
    static DOT_MS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,3})\.(\d{2})$").unwrap());
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b")
            .unwrap()
    });
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(c) = HMS.captures(s) {
        let h: u64 = c[1].parse().ok()?;
        let m: u64 = c[2].parse().ok()?;
        let sec: u64 = c[3].parse().ok()?;
        return (m < 60 && sec < 60).then_some((h * 3600 + m * 60 + sec) as f64);
    }
    if let Some(c) = MS.captures(s) {
        let m: u64 = c[1].parse().ok()?;
        let sec: u64 = c[2].parse().ok()?;
        return (sec < 60).then_some((m * 60 + sec) as f64);
    }
    if let Some(c) = DOT_MS.captures(s) {
        let m: u64 = c[1].parse().ok()?;
        let sec: u64 = c[2].parse().ok()?;
        if sec < 60 {
            return Some((m * 60 + sec) as f64);
        }
    }
    let mut total = 0.0;
    let mut matched = false;
    for c in WORDS.captures_iter(s) {
        let val: f64 = c[1].parse().ok()?;
        let unit = c[2].to_ascii_lowercase();
        let mult = if unit.starts_with('h') {
            3600.0
        } else if unit.starts_with('m') {
            60.0
        } else {
            1.0
        };
        total += val * mult;
        matched = true;
    }
    if matched {
        return (total.is_finite() && total >= 0.0).then_some(total);
    }
    s.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}

/// Extracts season and episode tokens from a natural search query, returning
/// `(cleaned_show_query, season, episode)`. Example:
/// `"game of thrones episode 6 season 8"` → `("game of thrones", Some(8), Some(6))`.
pub fn parse_query_episode(query: &str) -> (String, Option<u32>, Option<u32>) {
    static Q_SXE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bs(\d{1,2})[\s._-]*e(\d{1,4})\b").unwrap());
    static Q_NXN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})x(\d{1,3})\b").unwrap());
    static Q_SEASON: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:season|s)\s*(\d{1,2})\b").unwrap());
    static Q_EP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:episodes?|eps?|e)\s*(\d{1,4})\b").unwrap());
    let mut text = query.to_string();
    let mut season = None;
    let mut ep = None;
    if let Some(c) = Q_SXE.captures(&text) {
        season = c[1].parse().ok();
        ep = episode_number(&c[2]);
        text = Q_SXE.replace(&text, " ").into_owned();
    } else if let Some(c) = Q_NXN.captures(&text) {
        season = c[1].parse().ok();
        ep = episode_number(&c[2]);
        text = Q_NXN.replace(&text, " ").into_owned();
    }
    if season.is_none()
        && let Some(c) = Q_SEASON.captures(&text)
    {
        season = c[1].parse().ok();
        text = Q_SEASON.replace(&text, " ").into_owned();
    }
    if ep.is_none()
        && let Some(c) = Q_EP.captures(&text)
    {
        ep = episode_number(&c[1]);
        text = Q_EP.replace(&text, " ").into_owned();
    }
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (clean, season, ep)
}

/// Infers a season number from parent folder names like `"Season 8"` or `"S08"`.
fn folder_season(rel_parent: &str) -> Option<u32> {
    static FOLDER_S: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|[/\\])(?:season[\s._-]*|s)(\d{1,2})(?:$|[/\\])").unwrap()
    });
    FOLDER_S
        .captures_iter(rel_parent)
        .last()
        .and_then(|c| c[1].parse().ok())
}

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
    search_episode(roots, query, kind, None, None)
}

/// Like [`search`], also parsing `"season 8 episode 6"` from `query` (or taking explicit
/// `season`/`episode`), matching show words against parent folders too, and inferring
/// season numbers from folders like `Game of Thrones/Season 8/06.mkv`.
pub fn search_episode(
    roots: &[(PathBuf, usize)],
    query: &str,
    kind: Option<MediaKind>,
    season_arg: Option<u32>,
    episode_arg: Option<u32>,
) -> Vec<Hit> {
    let (clean_q, parsed_s, parsed_e) = parse_query_episode(query);
    let want_season = season_arg.or(parsed_s);
    let want_episode = episode_arg.or(parsed_e);
    let q_src = if clean_q.is_empty() { query } else { &clean_q };
    let q = words(q_src);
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
            let rel = p
                .strip_prefix(root)
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_else(|| name.clone());
            let rel_parent = p
                .parent()
                .and_then(|par| par.strip_prefix(root).ok())
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !matches(&rel, &q) || !seen.insert(p.to_path_buf()) {
                return;
            }
            let md = std::fs::metadata(p).ok();
            let (mut season, episode) = episode(&name);
            if season.is_none() {
                season = folder_season(&rel_parent);
            }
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
    if want_season.is_some() || want_episode.is_some() {
        let exact: Vec<Hit> = hits
            .iter()
            .filter(|h| {
                want_season.is_none_or(|s| h.season == Some(s))
                    && want_episode.is_none_or(|e| h.episode == Some(e))
            })
            .cloned()
            .collect();
        if !exact.is_empty() {
            return exact;
        }
    }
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

    #[test]
    fn parses_season_episode_queries_and_infers_season_from_folder() {
        assert_eq!(
            parse_query_episode("game of thrones episode 6 season 8"),
            ("game of thrones".into(), Some(8), Some(6))
        );
        assert_eq!(
            parse_query_episode("Game of Thrones S08E06"),
            ("Game of Thrones".into(), Some(8), Some(6))
        );
        assert_eq!(
            parse_query_episode("breaking bad 3x05"),
            ("breaking bad".into(), Some(3), Some(5))
        );
        let dir = std::env::temp_dir().join(format!("darling-got-test-{}", std::process::id()));
        let s7 = dir.join("Game of Thrones/Season 7");
        let s8 = dir.join("Game of Thrones/Season 8");
        std::fs::create_dir_all(&s7).unwrap();
        std::fs::create_dir_all(&s8).unwrap();
        std::fs::write(s7.join("06.mkv"), b"x").unwrap();
        std::fs::write(s8.join("Episode 5.mkv"), b"x").unwrap();
        std::fs::write(s8.join("06.mkv"), b"x").unwrap();
        let hits = search(
            &[(dir.clone(), 6)],
            "game of thrones episode 6 season 8",
            Some(MediaKind::Video),
        );
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].season, hits[0].episode), (Some(8), Some(6)));
        assert!(hits[0].path.ends_with("Season 8/06.mkv"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parses_spoken_and_colon_timestamps() {
        assert_eq!(parse_timestamp("59:02"), Some(3542.0));
        assert_eq!(parse_timestamp("59.02"), Some(3542.0));
        assert_eq!(parse_timestamp("1:02:15"), Some(3735.0));
        assert_eq!(parse_timestamp("59m 2s"), Some(3542.0));
        assert_eq!(parse_timestamp("59 minutes 2 seconds"), Some(3542.0));
        assert_eq!(parse_timestamp("1 hour 5 minutes"), Some(3900.0));
        assert_eq!(parse_timestamp("90s"), Some(90.0));
        assert_eq!(parse_timestamp("120"), Some(120.0));
        assert_eq!(parse_timestamp("not a time"), None);
    }

    #[test]
    fn builds_safe_ffmpeg_edit_argv() {
        let vid = Path::new("/tmp/in.mp4");
        let img = Path::new("/tmp/in.png");

        let trim = build_ffmpeg_edit(
            vid,
            Path::new("/tmp/out.mp4"),
            &EditOp::Trim {
                start: Some(10.0),
                end: Some(25.0),
                duration: None,
                reencode: false,
            },
        )
        .unwrap();
        assert!(trim.contains(&"-ss".into()) && trim.contains(&"10.000".into()));
        assert!(trim.contains(&"-t".into()) && trim.contains(&"15.000".into()));
        assert!(trim.contains(&"copy".into()));

        let frame = build_ffmpeg_edit(
            vid,
            Path::new("/tmp/frame.png"),
            &EditOp::ExtractFrame { at: 59.5 },
        )
        .unwrap();
        assert!(frame.contains(&"-frames:v".into()) && frame.contains(&"59.500".into()));

        let resize = build_ffmpeg_edit(
            vid,
            Path::new("/tmp/r.mp4"),
            &EditOp::Resize {
                width: Some(1280),
                height: None,
            },
        )
        .unwrap();
        assert!(resize.contains(&"scale=1280:-2".into()));

        let crop = build_ffmpeg_edit(
            img,
            Path::new("/tmp/c.png"),
            &EditOp::Crop {
                width: 400,
                height: 300,
                x: 10,
                y: 20,
            },
        )
        .unwrap();
        assert!(crop.contains(&"crop=400:300:10:20".into()));

        let rot = build_ffmpeg_edit(
            img,
            Path::new("/tmp/rot.png"),
            &EditOp::Rotate { degrees: 90 },
        )
        .unwrap();
        assert!(rot.contains(&"transpose=1".into()));

        let adj = build_ffmpeg_edit(
            img,
            Path::new("/tmp/adj.png"),
            &EditOp::Adjust {
                brightness: Some(0.1),
                contrast: Some(1.2),
                saturation: None,
                grayscale: true,
                blur: Some(2.0),
                sharpen: true,
            },
        )
        .unwrap();
        let vf = adj.iter().find(|a| a.contains("eq=")).unwrap();
        assert!(vf.contains("hue=s=0") && vf.contains("boxblur=2:1") && vf.contains("unsharp"));

        let spd = build_ffmpeg_edit(vid, Path::new("/tmp/s.mp4"), &EditOp::Speed { factor: 4.0 })
            .unwrap();
        assert!(spd.iter().any(|a| a.contains("atempo=2.0,atempo=2.0000")));

        let mute = build_ffmpeg_edit(vid, Path::new("/tmp/m.mp4"), &EditOp::Mute).unwrap();
        assert!(mute.contains(&"-an".into()));

        let gif = build_ffmpeg_edit(
            vid,
            Path::new("/tmp/g.gif"),
            &EditOp::ToGif {
                fps: 12,
                width: 480,
            },
        )
        .unwrap();
        assert!(gif.iter().any(|a| a.contains("palettegen")));

        assert!(
            build_ffmpeg_edit(
                vid,
                Path::new("/tmp/bad.mp4"),
                &EditOp::Trim {
                    start: Some(10.0),
                    end: Some(5.0),
                    duration: None,
                    reencode: false,
                }
            )
            .is_err()
        );
    }
}
