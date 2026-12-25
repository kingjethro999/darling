//! Instant local handling of unambiguous everyday commands (no LLM round trip).
//! Anything not matched exactly falls through to the model.

use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub struct Intent {
    pub tool: &'static str,
    pub args: Value,
}

macro_rules! re {
    ($s:expr) => {
        LazyLock::new(|| Regex::new($s).expect("valid regex"))
    };
}

static VOL_SET: LazyLock<Regex> = re!(
    r"^(?:set |turn |put |change )?(?:the )?(?:volume|sound)(?: level)? (?:to |at )?(\d{1,3})(?: ?%| percent)?$"
);
static VOL_STEP: LazyLock<Regex> = re!(
    r"^(?:turn (?:the )?(?:volume|sound|it) (up|down)|(?:volume|sound) (up|down)|(louder|quieter|softer))(?: by (\d{1,2})(?: ?%| percent)?)?$"
);
static MUTE: LazyLock<Regex> =
    re!(r"^(mute|unmute)(?: (?:the )?(?:sound|audio|volume|speakers?|computer))?$");
static BRI_SET: LazyLock<Regex> = re!(
    r"^(?:set |turn |put |change )?(?:the )?(?:screen )?brightness (?:to |at )?(\d{1,3})(?: ?%| percent)?$"
);
static BRI_STEP: LazyLock<Regex> = re!(
    r"^(?:turn (?:the )?(?:screen )?brightness (up|down)|(?:screen )?brightness (up|down)|(brighter|dimmer|dim the screen))(?: by (\d{1,2})(?: ?%| percent)?)?$"
);
static MEDIA: LazyLock<Regex> = re!(
    r"^(pause|resume|play|stop)(?: (?:the )?(?:music|song|track|video|playback|media))?$|^(next|skip|previous)(?: (?:song|track))?$|^skip (?:this )?(?:song|track)$|^play the (next|previous) (?:song|track)$"
);
static OPEN: LazyLock<Regex> = re!(
    r"^(?:open|launch|start|run)(?: up)? (?:the )?([a-z0-9][a-z0-9 .+-]{0,40}?)(?: app| application)?$"
);
static LOCK: LazyLock<Regex> = re!(r"^lock(?: (?:the|my))?(?: screen| computer| pc| laptop)?$");
static SHOT: LazyLock<Regex> = re!(r"^(?:take a |grab a )?screenshot$");
static SCREEN_OFF: LazyLock<Regex> = re!(
    r"^(?:(?:turn|switch|shut) off (?:the |my )?(?:screen|display|monitor)|(?:screen|display|monitor) off)$"
);
static UNCENSORED: LazyLock<Regex> = re!(
    r"^(?:(turn|switch) (on|off) uncensored(?: mode)?|(enable|disable|exit) uncensored(?: mode)?|switch to uncensored(?: mode)?|uncensored(?: mode)? (on|off))$"
);
static SEEK_TO: LazyLock<Regex> = re!(r"^(?:go|jump|skip|seek)(?: to)? (\d.+)$");
static SKIP_BY: LazyLock<Regex> = re!(
    r"^(?:(skip(?: forward)?|fast forward|forward)|(rewind|go back|skip back|back)) (\d+(?:\.\d+)?)\s*(hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)$"
);
static SPEED: LazyLock<Regex> =
    re!(r"^(?:playback speed|play at|set speed to|speed) (\d(?:\.\d{1,2})?)x?$|^normal speed$");
static CLOSE_MEDIA: LazyLock<Regex> =
    re!(r"^close (?:the )?(?:video|movie|episode|picture|photo|image|media|player|it)$");

fn normalize(text: &str) -> String {
    let t = text.trim().to_lowercase();
    let t = t.trim_end_matches(['.', '!', '?', ',']).trim();
    let t = t.strip_prefix("hey ").unwrap_or(t);
    let t = t
        .strip_prefix("darling")
        .map(|r| r.trim_start_matches([',', ' ']))
        .unwrap_or(t);
    let t = t.strip_prefix("please ").unwrap_or(t);
    let t = t.strip_suffix(" please").unwrap_or(t);
    let t = t
        .strip_suffix(", darling")
        .or_else(|| t.strip_suffix(" darling"))
        .unwrap_or(t);
    let t = t
        .strip_prefix("can you ")
        .or_else(|| t.strip_prefix("could you "))
        .unwrap_or(t);
    t.trim().to_string()
}

fn step(word: &str) -> i64 {
    if matches!(
        word,
        "down" | "quieter" | "softer" | "dimmer" | "dim the screen"
    ) {
        -1
    } else {
        1
    }
}

/// Words after "open" that mean the user wants something other than an app.
const NOT_APPS: &[&str] = &[
    "file",
    "folder",
    "the file",
    "my",
    "website",
    "page",
    "link",
    "tab",
    "new tab",
    "window",
    "settings for",
];

pub fn parse(text: &str) -> Option<Intent> {
    let t = normalize(text);
    if t.is_empty() || t.len() > 60 {
        return None;
    }
    if let Some(c) = VOL_SET.captures(&t) {
        let p: u32 = c[1].parse().ok()?;
        return (p <= 100).then(|| Intent {
            tool: "set_volume",
            args: json!({ "percent": p }),
        });
    }
    if let Some(c) = VOL_STEP.captures(&t) {
        let dir = c.get(1).or(c.get(2)).or(c.get(3))?.as_str();
        let by: i64 = c.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or(10);
        return Some(Intent {
            tool: "set_volume",
            args: json!({ "change": step(dir) * by }),
        });
    }
    if let Some(c) = MUTE.captures(&t) {
        return Some(Intent {
            tool: "set_volume",
            args: json!({ "mute": &c[1] == "mute" }),
        });
    }
    if let Some(c) = BRI_SET.captures(&t) {
        let p: u32 = c[1].parse().ok()?;
        return (1..=100).contains(&p).then(|| Intent {
            tool: "set_brightness",
            args: json!({ "percent": p }),
        });
    }
    if let Some(c) = BRI_STEP.captures(&t) {
        let dir = c.get(1).or(c.get(2)).or(c.get(3))?.as_str();
        let by: i64 = c.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or(15);
        return Some(Intent {
            tool: "set_brightness",
            args: json!({ "change": step(dir) * by }),
        });
    }
    if let Some(c) = MEDIA.captures(&t) {
        let verb = c
            .get(1)
            .or(c.get(2))
            .or(c.get(3))
            .map(|m| m.as_str())
            .unwrap_or("next");
        let action = match verb {
            "pause" | "stop" => "pause",
            "resume" | "play" => "play",
            "previous" => "previous",
            _ => "next",
        };
        return Some(Intent {
            tool: "media",
            args: json!({ "action": action }),
        });
    }
    if LOCK.is_match(&t) {
        return Some(Intent {
            tool: "power",
            args: json!({ "action": "lock" }),
        });
    }
    if SCREEN_OFF.is_match(&t) {
        return Some(Intent {
            tool: "power",
            args: json!({ "action": "screen_off" }),
        });
    }
    if CLOSE_MEDIA.is_match(&t) {
        return Some(Intent {
            tool: "show",
            args: json!({ "action": "close" }),
        });
    }
    if let Some(c) = SEEK_TO.captures(&t) {
        let pos = c[1].trim();
        if crate::media::parse_timestamp(pos).is_some() {
            return Some(Intent {
                tool: "show",
                args: json!({ "action": "seek", "position": pos }),
            });
        }
    }
    if let Some(c) = SKIP_BY.captures(&t) {
        let action = if c.get(1).is_some() { "skip" } else { "rewind" };
        let span = format!("{} {}", &c[3], &c[4]);
        if let Some(delta) = crate::media::parse_timestamp(&span) {
            return Some(Intent {
                tool: "show",
                args: json!({ "action": action, "delta": delta }),
            });
        }
    }
    if let Some(c) = SPEED.captures(&t) {
        let speed = c
            .get(1)
            .and_then(|m| m.as_str().parse::<f64>().ok())
            .unwrap_or(1.0)
            .clamp(0.25, 4.0);
        return Some(Intent {
            tool: "show",
            args: json!({ "action": "speed", "speed": speed }),
        });
    }
    if let Some(c) = UNCENSORED.captures(&t) {
        let on = if let Some(state) = c.get(2).or(c.get(4)) {
            state.as_str() == "on"
        } else if let Some(verb) = c.get(3) {
            verb.as_str() == "enable"
        } else {
            true
        };
        return Some(Intent {
            tool: "set_uncensored",
            args: json!({ "on": on }),
        });
    }
    if SHOT.is_match(&t) {
        return Some(Intent {
            tool: "take_screenshot",
            args: json!({}),
        });
    }
    if let Some(c) = OPEN.captures(&t) {
        let name = c[1].trim();
        if NOT_APPS
            .iter()
            .any(|w| name == *w || name.starts_with(&format!("{w} ")))
            || name.contains('/')
            || name.contains(".com")
        {
            return None;
        }
        // Only take the fast path when the app match is unambiguous.
        let hits = crate::apps::find_apps(name, 2);
        let confident = match hits.as_slice() {
            [(_, s)] => *s >= 70,
            [(_, a), (_, b), ..] => *a >= 80 && a > b,
            _ => false,
        };
        return confident.then(|| Intent {
            tool: "open_app",
            args: json!({ "name": name }),
        });
    }
    None
}

/// A short spoken reply built only from the verified tool result.
pub fn reply(intent: &Intent, r: &Value, name: &str) -> String {
    let addr = if name.is_empty() || name == "the user" {
        String::new()
    } else {
        format!(", {name}")
    };
    if r.get("denied").is_some() {
        return format!("Understood{addr}. I've left it alone.");
    }
    if r["ok"] != json!(true) {
        let e = r["error"].as_str().unwrap_or("it did not complete");
        return format!("I couldn't do that{addr}. {e}");
    }
    match intent.tool {
        "set_volume" if r["muted"] == json!(true) => "Muted.".into(),
        "set_volume" => format!("Volume at {}%.", r["volume"]),
        "set_brightness" => format!("Brightness at {}%.", r["brightness"]),
        "media" => {
            let now = &r["now"];
            let title_s = now["title"].as_str().unwrap_or("");
            match (now["status"].as_str(), title_s.is_empty()) {
                (Some("Paused"), _) => "Paused.".into(),
                (Some("Playing"), false) => format!("Playing {title_s}."),
                (Some("Playing"), true) => "Playing.".into(),
                _ => "Done.".into(),
            }
        }
        "open_app" if r["verified"] == json!(false) => format!(
            "{} is launching, but its window hasn't appeared yet.",
            r["app"].as_str().unwrap_or("The app")
        ),
        "open_app" => format!("{} is up.", r["app"].as_str().unwrap_or("It")),
        "power" if intent.args["action"] == "screen_off" => {
            "Screen off. Move the mouse to wake it.".into()
        }
        "power" => "Locking now.".into(),
        "set_uncensored" => {
            if r["uncensored"] == json!(true) {
                "Uncensored mode on.".into()
            } else {
                "Uncensored mode off.".into()
            }
        }
        "show" => match intent.args["action"].as_str() {
            Some("close") => "Closed.".into(),
            Some("seek") => format!(
                "Jumped to {}.",
                intent.args["position"].as_str().unwrap_or("there")
            ),
            Some("skip") => format!(
                "Skipped {} seconds.",
                intent.args["delta"].as_f64().unwrap_or(15.0) as i64
            ),
            Some("rewind") => format!(
                "Rewound {} seconds.",
                intent.args["delta"].as_f64().unwrap_or(15.0) as i64
            ),
            Some("speed") => format!(
                "Playback speed {}x.",
                intent.args["speed"].as_f64().unwrap_or(1.0)
            ),
            _ => "Done.".into(),
        },
        "take_screenshot" => "Screenshot saved to Pictures, in the Darling folder.".into(),
        _ => format!("Done{addr}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(t: &str) -> Option<(&'static str, Value)> {
        parse(t).map(|i| (i.tool, i.args))
    }

    #[test]
    fn volume() {
        assert_eq!(
            tool("Set the volume to 40%"),
            Some(("set_volume", json!({"percent":40})))
        );
        assert_eq!(
            tool("Hey Darling, volume 25 percent please."),
            Some(("set_volume", json!({"percent":25})))
        );
        assert_eq!(
            tool("turn it down"),
            Some(("set_volume", json!({"change":-10})))
        );
        assert_eq!(
            tool("louder by 20"),
            Some(("set_volume", json!({"change":20})))
        );
        assert_eq!(tool("mute"), Some(("set_volume", json!({"mute":true}))));
        assert_eq!(
            tool("Unmute the sound"),
            Some(("set_volume", json!({"mute":false})))
        );
        assert_eq!(tool("volume to 400"), None);
    }

    #[test]
    fn brightness_and_media() {
        assert_eq!(
            tool("brightness 70"),
            Some(("set_brightness", json!({"percent":70})))
        );
        assert_eq!(
            tool("dimmer"),
            Some(("set_brightness", json!({"change":-15})))
        );
        assert_eq!(
            tool("pause the music"),
            Some(("media", json!({"action":"pause"})))
        );
        assert_eq!(tool("next song"), Some(("media", json!({"action":"next"}))));
        assert_eq!(
            tool("skip this track"),
            Some(("media", json!({"action":"next"})))
        );
        assert_eq!(
            tool("lock the screen"),
            Some(("power", json!({"action":"lock"})))
        );
        for say in [
            "turn off the screen",
            "Switch off my display.",
            "screen off",
        ] {
            assert_eq!(
                tool(say),
                Some(("power", json!({"action":"screen_off"}))),
                "{say}"
            );
        }
        assert_eq!(tool("turn off the screen reader"), None);
    }

    #[test]
    fn parses_uncensored_mode() {
        for say in [
            "turn on uncensored mode",
            "Enable uncensored mode.",
            "switch to uncensored mode",
            "uncensored mode on",
        ] {
            assert_eq!(
                tool(say),
                Some(("set_uncensored", json!({"on": true}))),
                "{say}"
            );
        }
        for say in [
            "turn off uncensored mode",
            "disable uncensored mode",
            "exit uncensored mode",
            "uncensored mode off",
        ] {
            assert_eq!(
                tool(say),
                Some(("set_uncensored", json!({"on": false}))),
                "{say}"
            );
        }
    }

    #[test]
    fn parses_media_stage_controls() {
        assert_eq!(
            tool("go to 59:02"),
            Some(("show", json!({"action": "seek", "position": "59:02"})))
        );
        assert_eq!(
            tool("Hey Darling, go to 59.02"),
            Some(("show", json!({"action": "seek", "position": "59.02"})))
        );
        assert_eq!(
            tool("seek to 59 minutes 2 seconds"),
            Some((
                "show",
                json!({"action": "seek", "position": "59 minutes 2 seconds"})
            ))
        );
        assert_eq!(
            tool("skip forward 30 seconds"),
            Some(("show", json!({"action": "skip", "delta": 30.0})))
        );
        assert_eq!(
            tool("rewind 15 seconds"),
            Some(("show", json!({"action": "rewind", "delta": 15.0})))
        );
        assert_eq!(
            tool("playback speed 1.5x"),
            Some(("show", json!({"action": "speed", "speed": 1.5})))
        );
        assert_eq!(
            tool("normal speed"),
            Some(("show", json!({"action": "speed", "speed": 1.0})))
        );
        assert_eq!(
            tool("close the video"),
            Some(("show", json!({"action": "close"})))
        );
    }

    #[test]
    fn leaves_everything_else_to_the_model() {
        for t in [
            "what's the volume",
            "play some jazz on youtube",
            "open the file report.pdf",
            "open my downloads folder",
            "open youtube.com",
            "why is my laptop slow",
            "set a timer for 5 minutes",
            "turn the volume to 40 and open firefox",
        ] {
            assert_eq!(tool(t), None, "{t}");
        }
    }

    #[test]
    fn replies_are_honest() {
        let i = Intent {
            tool: "set_volume",
            args: json!({}),
        };
        assert_eq!(
            reply(&i, &json!({"ok":true,"volume":40,"muted":false}), "sir"),
            "Volume at 40%."
        );
        assert!(
            reply(&i, &json!({"ok":false,"error":"PipeWire down"}), "sir")
                .contains("PipeWire down")
        );
    }
}
