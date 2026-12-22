//! `ask_user`: the team asks the user one question mid-job (Hermes' `clarify`, Codex's
//! `request_user_input`), with up to four choices, best first. The shell shows it on the
//! authorization sheet and, in a voice conversation, says it out loud; a click, a typed
//! answer or a spoken one comes back. No answer in two minutes, a skip or a stop is no
//! answer, and the worker carries on with the safest choice and says what it assumed.

use serde_json::{Value, json};

/// Most choices shown; the user can always type or say something else.
pub const MAX_CHOICES: usize = 4;
/// Longest question and choice kept.
const MAX_QUESTION: usize = 400;
const MAX_CHOICE: usize = 120;

pub fn schema() -> Value {
    json!({ "type": "function", "function": {
        "name": "ask_user",
        "description": "Ask the user one question when only they can decide and guessing wrong would cost them (which of two accounts, overwrite or keep). Up to 4 short choices, best first; they may answer in their own words. Returns their answer, or none: then take the safest choice and say what you assumed.",
        "parameters": {"type":"object","properties":{
            "question":{"type":"string"},
            "choices":{"type":"array","items":{"type":"string"}}
        },"required":["question"]}
    }})
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub question: String,
    pub choices: Vec<String>,
}

fn cut(text: &str, max: usize) -> String {
    let t = text.trim();
    match t.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t.to_string(),
    }
}

/// The tool's arguments as a question: blank choices and repeats dropped, at most
/// [`MAX_CHOICES`] kept.
pub fn parse(args: &Value) -> Result<Question, String> {
    let question = args["question"].as_str().map(str::trim).unwrap_or("");
    if question.is_empty() {
        return Err("question is required: one short question for the user".into());
    }
    let mut choices: Vec<String> = vec![];
    for c in args["choices"].as_array().into_iter().flatten() {
        let c = cut(c.as_str().unwrap_or(""), MAX_CHOICE);
        if !c.is_empty() && !choices.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
            choices.push(c);
        }
    }
    choices.truncate(MAX_CHOICES);
    Ok(Question {
        question: cut(question, MAX_QUESTION),
        choices,
    })
}

/// How the question sounds, for a voice conversation.
pub fn spoken(q: &Question) -> String {
    match q.choices.as_slice() {
        [] => q.question.clone(),
        [one] => format!("{} {one}?", q.question),
        [rest @ .., last] => format!("{} {}, or {last}?", q.question, rest.join(", ")),
    }
}

/// The tool result for the user's answer, or for none.
pub fn result(answer: Option<String>) -> Value {
    match answer
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
    {
        Some(a) => json!({ "ok": true, "answer": a }),
        None => json!({
            "ok": false,
            "error": "No answer (skipped, stopped, or two minutes passed). Take the safest reasonable choice, carry on, and say in your report what you assumed.",
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cleans_and_caps_choices() {
        let q = parse(&json!({
            "question": "  Which account? ",
            "choices": ["Work", " ", "work", "Personal", "Both", "Neither", "Ask later"],
        }))
        .unwrap();
        assert_eq!(q.question, "Which account?");
        assert_eq!(q.choices, ["Work", "Personal", "Both", "Neither"]);
        assert!(parse(&json!({"choices": ["a"]})).is_err());
        let open = parse(&json!({"question": "What should the file be called?"})).unwrap();
        assert!(open.choices.is_empty());
        let long = parse(&json!({"question": "q", "choices": ["x".repeat(500)]})).unwrap();
        assert_eq!(long.choices[0].chars().count(), MAX_CHOICE + 1);
    }

    #[test]
    fn says_the_choices_and_reports_the_answer() {
        let q = |c: &[&str]| Question {
            question: "Keep the old file?".into(),
            choices: c.iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(spoken(&q(&[])), "Keep the old file?");
        assert_eq!(spoken(&q(&["Yes"])), "Keep the old file? Yes?");
        assert_eq!(
            spoken(&q(&["Keep it", "Replace it", "Rename it"])),
            "Keep the old file? Keep it, Replace it, or Rename it?"
        );
        assert_eq!(result(Some(" Replace it ".into()))["answer"], "Replace it");
        assert_eq!(result(Some("  ".into()))["ok"], false);
        assert_eq!(result(None)["ok"], false);
    }
}
