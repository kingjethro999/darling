//! Tool-call arguments as models actually send them. Small and local models often emit
//! JSON with raw newlines inside strings, trailing commas, or a code fence around it; a
//! reply cut off mid-call leaves the object unclosed. Strict parsing turned all of these
//! into errors, and the malformed text stayed in the history, where some providers reject
//! the whole next request.
//!
//! Lossless repairs (Hermes' `_repair_tool_call_arguments`, passes 0–2 and 5) are applied
//! and the call runs. An object that had to be closed was truncated: running it would act
//! on half its content (a file written without its end), so it is refused instead and the
//! model is told to send it again in smaller pieces.

use serde_json::{Value, json};

#[derive(Debug, PartialEq)]
pub enum ArgsError {
    /// The arguments stop before the object closes: the reply was cut off.
    Truncated,
    /// Not a JSON object, even after repair.
    Invalid,
}

impl ArgsError {
    /// What the model reads instead of a tool result.
    pub fn message(&self, tool: &str) -> String {
        match self {
            ArgsError::Truncated => format!(
                "Your call to {tool} was cut off before its arguments ended, so it did not run. Call it again; if it carries a lot of text, split the work into several smaller calls."
            ),
            ArgsError::Invalid => format!(
                "The arguments for {tool} were not a valid JSON object, so it did not run. Call it again with correct JSON."
            ),
        }
    }
}

/// Parses a tool call's arguments, repairing what can be repaired without guessing.
pub fn parse(raw: &str) -> Result<Value, ArgsError> {
    let t = raw.trim();
    if t.is_empty() || t == "null" || t == "None" || t == "{}" {
        return Ok(json!({}));
    }
    let t = strip_fence(t);
    let fixed = strip_trailing_commas(&escape_controls(t));
    for candidate in [t, fixed.as_str()] {
        if let Ok(v) = serde_json::from_str::<Value>(candidate) {
            return match v {
                Value::Object(_) => Ok(v),
                // Some models double-encode: "{\"a\":1}".
                Value::String(inner) => match serde_json::from_str::<Value>(&inner) {
                    Ok(v @ Value::Object(_)) => Ok(v),
                    _ => Err(ArgsError::Invalid),
                },
                _ => Err(ArgsError::Invalid),
            };
        }
    }
    if t.starts_with('{') && is_unclosed(&fixed) {
        return Err(ArgsError::Truncated);
    }
    // One closing bracket too many at the end ({"a":1}}): drop the extras.
    let mut trimmed = fixed.trim_end().to_string();
    while depth(&trimmed) < 0 && (trimmed.ends_with('}') || trimmed.ends_with(']')) {
        trimmed.pop();
        trimmed = trimmed.trim_end().to_string();
        if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&trimmed) {
            return Ok(v);
        }
    }
    Err(ArgsError::Invalid)
}

/// Opened minus closed brackets outside strings.
fn depth(t: &str) -> i64 {
    let mut d = 0i64;
    walk(t, |c, in_str| {
        if !in_str {
            match c {
                '{' | '[' => d += 1,
                '}' | ']' => d -= 1,
                _ => {}
            }
        }
    });
    d
}

/// The text inside a ```json … ``` fence, or the text itself.
fn strip_fence(t: &str) -> &str {
    let Some(rest) = t.strip_prefix("```") else {
        return t;
    };
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    rest.strip_suffix("```").unwrap_or(rest).trim()
}

/// Walks JSON text, calling `f` with each char and whether it sits inside a string.
fn walk(t: &str, mut f: impl FnMut(char, bool)) {
    let (mut in_str, mut escaped) = (false, false);
    for c in t.chars() {
        if in_str {
            f(c, true);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
        } else {
            if c == '"' {
                in_str = true;
            }
            f(c, false);
        }
    }
}

/// Escapes raw control characters inside strings (`"a<newline>b"` → `"a\nb"`).
fn escape_controls(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    walk(t, |c, in_str| match c {
        '\n' if in_str => out.push_str("\\n"),
        '\r' if in_str => out.push_str("\\r"),
        '\t' if in_str => out.push_str("\\t"),
        c if in_str && (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
        c => out.push(c),
    });
    out
}

/// Drops a comma that is followed only by whitespace and a closing bracket.
fn strip_trailing_commas(t: &str) -> String {
    let chars: Vec<(char, bool)> = {
        let mut v = Vec::with_capacity(t.len());
        walk(t, |c, s| v.push((c, s)));
        v
    };
    let mut out = String::with_capacity(t.len());
    for (i, &(c, in_str)) in chars.iter().enumerate() {
        if c == ',' && !in_str {
            let next = chars[i + 1..].iter().find(|(c, _)| !c.is_whitespace());
            if next.is_none_or(|(n, _)| matches!(n, '}' | ']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// True when strings or brackets are still open at the end of the text.
fn is_unclosed(t: &str) -> bool {
    depth(t) > 0 || ends_inside_string(t)
}

fn ends_inside_string(t: &str) -> bool {
    let (mut in_str, mut escaped) = (false, false);
    for c in t.chars() {
        if escaped {
            escaped = false;
        } else if in_str && c == '\\' {
            escaped = true;
        } else if c == '"' {
            in_str = !in_str;
        }
    }
    in_str
}

const MAX_COERCE_DEPTH: usize = 6;

/// Repairs string-typed or lightly misshapen arguments against a tool's JSON Schema
/// (Hermes' `arg_coercion.py` / OpenCode's `tool-input-repair.ts`). Conservative:
/// leaves ambiguous or unparseable values untouched.
pub fn coerce(args: Value, schema: &Value) -> Value {
    let params = schema
        .pointer("/function/parameters")
        .or_else(|| schema.get("parameters"))
        .unwrap_or(schema);
    coerce_value(args, params, 0)
}

fn coerce_value(value: Value, schema: &Value, depth: usize) -> Value {
    if depth >= MAX_COERCE_DEPTH {
        return value;
    }
    let expected = schema_type(schema);
    match value {
        Value::Object(mut map) => {
            let props = schema.get("properties").and_then(Value::as_object);
            let required: Vec<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if let Some(props) = props {
                let keys: Vec<String> = map.keys().cloned().collect();
                for k in keys {
                    let Some(val) = map.remove(&k) else { continue };
                    let is_req = required.contains(&k.as_str());
                    if val.is_null() && !is_req {
                        continue;
                    }
                    let next = match props.get(&k) {
                        Some(ps) => coerce_value(val, ps, depth + 1),
                        None => val,
                    };
                    map.insert(k, next);
                }
            }
            Value::Object(map)
        }
        Value::Array(items) => {
            let item_schema = schema.get("items");
            Value::Array(
                items
                    .into_iter()
                    .map(|el| match item_schema {
                        Some(is) => coerce_value(el, is, depth + 1),
                        None => el,
                    })
                    .collect(),
            )
        }
        Value::String(ref s) => {
            let t = s.trim();
            match expected {
                Some("integer") => t.parse::<i64>().map(|n| Value::from(n)).unwrap_or(value),
                Some("number") => t
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .and_then(serde_json::Number::from_f64)
                    .map(|n| {
                        // Prefer exact integer representation when the string parses cleanly as i64.
                        if let Ok(i) = t.parse::<i64>() {
                            Value::from(i)
                        } else {
                            Value::Number(n)
                        }
                    })
                    .unwrap_or(value),
                Some("boolean") => match t.to_ascii_lowercase().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    _ => value,
                },
                Some("array") => {
                    if let Ok(parsed @ Value::Array(_)) = serde_json::from_str::<Value>(t) {
                        coerce_value(parsed, schema, depth + 1)
                    } else if t.eq_ignore_ascii_case("null") {
                        Value::Null
                    } else if t.starts_with('[') {
                        // Malformed JSON array string: keep original rather than wrapping garbage.
                        value
                    } else {
                        let inner = match schema.get("items") {
                            Some(is) => coerce_value(value, is, depth + 1),
                            None => value,
                        };
                        Value::Array(vec![inner])
                    }
                }
                Some("object") => {
                    if let Ok(parsed @ Value::Object(_)) = serde_json::from_str::<Value>(t) {
                        coerce_value(parsed, schema, depth + 1)
                    } else {
                        value
                    }
                }
                _ => value,
            }
        }
        other if expected == Some("array") && !other.is_null() => {
            let inner = match schema.get("items") {
                Some(is) => coerce_value(other, is, depth + 1),
                None => other,
            };
            Value::Array(vec![inner])
        }
        other => other,
    }
}

fn schema_type(schema: &Value) -> Option<&str> {
    if let Some(t) = schema.get("type").and_then(Value::as_str) {
        return Some(t);
    }
    schema
        .get("type")
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().filter_map(Value::as_str).find(|t| *t != "null"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_and_empty_arguments_pass() {
        assert_eq!(parse(r#"{"percent":40}"#).unwrap(), json!({"percent":40}));
        assert_eq!(parse("").unwrap(), json!({}));
        assert_eq!(parse("  null ").unwrap(), json!({}));
    }

    #[test]
    fn lossless_repairs_run() {
        // A raw newline inside a string (the commonest local-model slip).
        assert_eq!(
            parse("{\"path\":\"~/a.txt\",\"content\":\"line one\nline two\"}").unwrap()["content"],
            "line one\nline two"
        );
        assert_eq!(
            parse(r#"{"query":"lagos weather",}"#).unwrap(),
            json!({"query":"lagos weather"})
        );
        assert_eq!(
            parse("```json\n{\"keys\":\"ctrl+s\"}\n```").unwrap(),
            json!({"keys":"ctrl+s"})
        );
        assert_eq!(
            parse(r#""{\"action\":\"list\"}""#).unwrap(),
            json!({"action":"list"})
        );
        // A comma inside a string is content, not a trailing comma.
        assert_eq!(parse(r#"{"text":"a, }"}"#).unwrap()["text"], "a, }");
    }

    #[test]
    fn a_cut_off_call_is_refused_not_guessed() {
        assert_eq!(
            parse(r#"{"path":"~/notes.md","content":"first half of the te"#),
            Err(ArgsError::Truncated)
        );
        assert_eq!(
            parse(r#"{"steps":[{"open":"firefox"}"#),
            Err(ArgsError::Truncated)
        );
        assert!(
            ArgsError::Truncated
                .message("write_file")
                .contains("cut off")
        );
    }

    #[test]
    fn an_extra_closing_bracket_is_dropped() {
        assert_eq!(parse(r#"{"volume":40}}"#).unwrap(), json!({"volume":40}));
        assert_eq!(
            parse(r#"{"steps":[{"open":"a"}]}]} "#).unwrap(),
            json!({"steps":[{"open":"a"}]})
        );
        // A closing brace inside a string is content.
        assert_eq!(parse(r#"{"text":"}}"}"#).unwrap()["text"], "}}");
    }

    #[test]
    fn other_shapes_are_invalid() {
        assert_eq!(parse("[1,2]"), Err(ArgsError::Invalid));
        assert_eq!(parse("open firefox please"), Err(ArgsError::Invalid));
    }

    #[test]
    fn coerces_string_typed_values_conservatively() {
        let schema = json!({
            "type": "function",
            "function": {
                "name": "demo",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "count": { "type": "integer" },
                        "ratio": { "type": "number" },
                        "flag": { "type": "boolean" },
                        "tags": { "type": "array", "items": { "type": "string" } },
                        "nums": { "type": "array", "items": { "type": "integer" } },
                        "nested": {
                            "type": "object",
                            "properties": { "limit": { "type": "integer" } }
                        },
                        "opt": { "type": "string" },
                        "req": { "type": "string" }
                    },
                    "required": ["req"]
                }
            }
        });
        let got = coerce(
            json!({
                "count": "42",
                "ratio": "-3.5",
                "flag": "True",
                "tags": r#"["a","b"]"#,
                "nums": "7",
                "nested": r#"{"limit":"12"}"#,
                "opt": null,
                "req": null
            }),
            &schema,
        );
        assert_eq!(
            got,
            json!({
                "count": 42,
                "ratio": -3.5,
                "flag": true,
                "tags": ["a", "b"],
                "nums": [7],
                "nested": { "limit": 12 },
                "req": null
            })
        );
        // Ambiguous or invalid strings are left unchanged.
        let keep = coerce(
            json!({ "count": "3.5", "ratio": "NaN", "flag": "maybe", "tags": "[broken" }),
            &schema,
        );
        assert_eq!(
            keep,
            json!({ "count": "3.5", "ratio": "NaN", "flag": "maybe", "tags": "[broken" })
        );
    }
}
