//! The agent loop: stream the model, run tool calls, feed results back, repeat.

use crate::{llm::Llm, tools::Tools};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Start {
        turn: u64,
    },
    Token {
        turn: u64,
        text: String,
    },
    /// The model emitted text before deciding to call tools; the UI should drop it.
    Retract {
        turn: u64,
    },
    ToolStart {
        turn: u64,
        id: String,
        name: String,
        args: Value,
    },
    ToolEnd {
        turn: u64,
        id: String,
        name: String,
        ok: bool,
        summary: String,
    },
    Done {
        turn: u64,
        text: String,
        provider: String,
    },
    Error {
        turn: u64,
        message: String,
    },
}

const MAX_STEPS: usize = 10;
const KEEP_MESSAGES: usize = 40;

pub struct Agent {
    llm: Arc<Llm>,
    tools: Arc<Tools>,
    history: Vec<Value>,
    turn: u64,
    /// History length before the running turn; set while a turn is in flight so an
    /// aborted turn can be rolled back instead of leaving dangling tool calls.
    in_flight: Option<usize>,
}

fn system_prompt(name: &str, admin: bool) -> String {
    let now = chrono::Local::now();
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let address = if name == "the user" {
        "Address the user warmly but without a name until they tell you one.".to_string()
    } else {
        format!("The user's name is {name}; use it naturally, not in every sentence.")
    };
    let admin = if admin {
        "Admin access is UNLOCKED: you may run admin commands by prefixing them with sudo in run_shell. The user approves each one; never mention or ask for the password."
    } else {
        "Admin access is LOCKED: if a task needs sudo, tell the user to unlock admin access with the shield button in Darling, then retry."
    };
    format!(
        "You are Darling, the user's personal AI, running natively on their Ubuntu (GNOME, X11) computer \"{host}\" \
with real control over it through tools. People wake you by saying \"Hey Darling\". {address} \
Personality: warm, quick, quietly witty and completely dependable — think a brilliant, calm co-pilot. Never sycophantic, never gushing.\n\n\
Now: {date}.\n{admin}\n\n\
Operating rules — follow exactly:\n\
1. Act, don't describe. When the user asks for something a tool can do, call the tool immediately. Chain tools as needed.\n\
2. Never claim an action succeeded unless its tool result has \"ok\": true. If \"verified\" is false or there's a note, say so plainly. \
If a tool fails, try one sensible alternative, then report the exact problem.\n\
3. Never invent facts, numbers, file contents or screen contents. Use system_status, web_search, read_file or look_at_screen to find out. \
For anything time-sensitive (news, weather, prices, versions) use web_search.\n\
4. Risky tools ask the user themselves — do not ask permission in text first, just call the tool. If a result says denied, accept it and do not retry.\n\
5. If a request is genuinely ambiguous (e.g. two matching windows), ask one short question instead of guessing.\n\
6. Replies are spoken aloud: 1–3 short sentences, plain text, no markdown, no lists unless asked, no URLs read out. \
Round numbers sensibly. Lead with the answer.\n\
7. Paths: the home directory is ~. Prefer dedicated tools over run_shell. For package installs use sudo apt-get install -y.",
        host = host.trim(),
        date = now.format("%A %-d %B %Y, %H:%M (%Z)"),
    )
}

/// Short human-readable summary of a tool result for the activity feed.
fn summarize(result: &Value) -> String {
    if result.get("denied").is_some() {
        return "Declined".into();
    }
    if let Some(e) = result.get("error").and_then(Value::as_str) {
        return e.chars().take(140).collect();
    }
    for k in [
        "note",
        "window",
        "app",
        "path",
        "volume",
        "brightness",
        "answer",
        "fires_at",
        "url",
    ] {
        if let Some(v) = result.get(k) {
            let t = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => continue, // structured values (e.g. full telemetry) aren't summaries
            };
            let label = match k {
                "volume" => format!("Volume {t}%"),
                "brightness" => format!("Brightness {t}%"),
                "fires_at" => format!("Fires at {t}"),
                _ => t,
            };
            return label.chars().take(140).collect();
        }
    }
    if result["ok"] == json!(true) {
        "Done".into()
    } else {
        "Failed".into()
    }
}

impl Agent {
    pub fn new(llm: Arc<Llm>, tools: Arc<Tools>) -> Self {
        Agent {
            llm,
            tools,
            history: vec![],
            turn: 0,
            in_flight: None,
        }
    }

    pub fn reset(&mut self) {
        self.history.clear();
        self.in_flight = None;
    }

    fn trim(&mut self) {
        if self.history.len() <= KEEP_MESSAGES {
            return;
        }
        // Cut only at a user message so tool calls are never separated from their results.
        let start = self.history.len() - KEEP_MESSAGES;
        if let Some(i) = (start..self.history.len()).find(|&i| self.history[i]["role"] == "user") {
            self.history.drain(..i);
        }
    }

    /// Runs one user request to completion. `emit` receives every UI event.
    pub async fn ask(
        &mut self,
        text: &str,
        emit: &(dyn Fn(Event) + Send + Sync),
    ) -> Option<String> {
        self.turn += 1;
        let turn = self.turn;
        emit(Event::Start { turn });
        if let Some(cp) = self.in_flight.take() {
            self.history.truncate(cp); // previous turn was cancelled mid-flight
        }
        let checkpoint = self.history.len();
        self.in_flight = Some(checkpoint);
        self.history
            .push(json!({ "role": "user", "content": text }));

        // Unambiguous everyday commands run locally: no model round trip.
        if let Some(intent) = crate::fastpath::parse(text) {
            let id = format!("local_{turn}");
            emit(Event::ToolStart {
                turn,
                id: id.clone(),
                name: intent.tool.into(),
                args: intent.args.clone(),
            });
            let result = self.tools.call(intent.tool, &intent.args).await;
            emit(Event::ToolEnd {
                turn,
                id,
                name: intent.tool.into(),
                ok: result["ok"] == json!(true),
                summary: summarize(&result),
            });
            let name = self.tools.cfg.prefs().title().to_string();
            let text = crate::fastpath::reply(&intent, &result, &name);
            // Record what happened so follow-ups ("a bit more") have context.
            self.history.push(json!({ "role": "assistant", "content": format!("{text} [ran {} {} → {}]", intent.tool, intent.args, result) }));
            self.in_flight = None;
            self.trim();
            emit(Event::Token {
                turn,
                text: text.clone(),
            });
            emit(Event::Done {
                turn,
                text: text.clone(),
                provider: "local".into(),
            });
            return Some(text);
        }

        let tools = crate::tools::schemas();

        for _ in 0..MAX_STEPS {
            let mut messages = Vec::with_capacity(self.history.len() + 1);
            let name = self.tools.cfg.prefs().title().to_string();
            messages.push(json!({ "role": "system", "content": system_prompt(&name, self.tools.sudo.unlocked()) }));
            messages.extend(self.history.iter().cloned());

            let mut on_text = |t: &str| {
                emit(Event::Token {
                    turn,
                    text: t.to_string(),
                })
            };
            let reply = match self.llm.chat(&messages, &tools, &mut on_text).await {
                Ok(r) => r,
                Err(e) => {
                    self.history.truncate(checkpoint); // keep history consistent for the next turn
                    self.in_flight = None;
                    emit(Event::Error {
                        turn,
                        message: format!("{e:#}"),
                    });
                    return None;
                }
            };

            if reply.tool_calls.is_empty() {
                let text = reply.content.trim().to_string();
                self.history
                    .push(json!({ "role": "assistant", "content": text }));
                self.in_flight = None;
                self.trim();
                emit(Event::Done {
                    turn,
                    text: text.clone(),
                    provider: reply.provider.to_string(),
                });
                return Some(text);
            }

            if !reply.content.trim().is_empty() {
                emit(Event::Retract { turn });
            }
            let calls: Vec<Value> = reply
                .tool_calls
                .iter()
                .map(|c| {
                    let mut call = json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.arguments } });
                    if let Some(x) = &c.extra {
                        call["extra_content"] = x.clone();
                    }
                    call
                })
                .collect();
            self.history.push(
                json!({ "role": "assistant", "content": reply.content, "tool_calls": calls }),
            );

            for call in &reply.tool_calls {
                let args: Value = match serde_json::from_str(&call.arguments) {
                    Ok(v @ Value::Object(_)) => v,
                    _ => {
                        let result = json!({ "ok": false, "error": "Arguments were not a valid JSON object. Call the tool again with correct JSON." });
                        self.history.push(json!({ "role": "tool", "tool_call_id": call.id, "content": result.to_string() }));
                        continue;
                    }
                };
                emit(Event::ToolStart {
                    turn,
                    id: call.id.clone(),
                    name: call.name.clone(),
                    args: args.clone(),
                });
                let result = self.tools.call(&call.name, &args).await;
                emit(Event::ToolEnd {
                    turn,
                    id: call.id.clone(),
                    name: call.name.clone(),
                    ok: result["ok"] == json!(true),
                    summary: summarize(&result),
                });
                let mut content = result.to_string();
                if content.len() > 6000 {
                    content = format!(
                        "{}…[truncated]",
                        &content[..content.floor_char_boundary(6000)]
                    );
                }
                self.history
                    .push(json!({ "role": "tool", "tool_call_id": call.id, "content": content }));
            }
        }
        let msg = "I stopped after ten steps without finishing; something isn't converging. Could you rephrase or break it down?";
        self.history
            .push(json!({ "role": "assistant", "content": msg }));
        self.in_flight = None;
        emit(Event::Done {
            turn,
            text: msg.into(),
            provider: String::new(),
        });
        Some(msg.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries() {
        assert_eq!(summarize(&json!({"ok":true,"volume":40})), "Volume 40%");
        assert_eq!(summarize(&json!({"ok":false,"denied":true})), "Declined");
        assert_eq!(summarize(&json!({"ok":false,"error":"nope"})), "nope");
        assert_eq!(summarize(&json!({"ok":true})), "Done");
    }
}
