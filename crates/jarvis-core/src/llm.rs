//! OpenAI-compatible streaming client with automatic provider fallback.

use crate::config::{Provider, Role, Team, Uncensored};
use anyhow::{Context, Result, anyhow, bail};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    /// Provider metadata that must be echoed back (Gemini thought signatures).
    pub extra: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
    pub provider: &'static str,
}

pub struct Llm {
    http: reqwest::Client,
    providers: Vec<Provider>,
    team: Team,
    uncensored: Uncensored,
    /// Uncensored mode: every role thinks with `uncensored` and nothing else.
    uncensored_on: std::sync::atomic::AtomicBool,
    /// Per provider and model: a busy or failing model doesn't bench its siblings.
    cooldown: Mutex<HashMap<String, Instant>>,
    /// False when the shell's connectivity check finds no internet: cloud providers are
    /// skipped (no 8-second connect timeouts each) and a local model answers.
    online: std::sync::atomic::AtomicBool,
}

const IDLE: Duration = Duration::from_secs(40);

fn cool_key(p: &Provider) -> String {
    format!("{}/{}", p.name, p.model)
}
const GEMINI_SKIP_SIGNATURE: &str = "skip_thought_signature_validator";

/// Rough token estimate for JSON-heavy chat payloads (deliberately conservative).
pub fn estimate_tokens(chars: usize) -> usize {
    chars / 3
}

fn clip_content(m: &mut Value, max: usize) {
    if let Some(s) = m.get("content").and_then(Value::as_str)
        && s.chars().count() > max
    {
        let head: String = s.chars().take(max).collect();
        m["content"] = json!(format!("{head}…[trimmed to fit context]"));
    }
}

/// Replaces oversized earlier-turn JSON tool results with a compact semantic stub that
/// preserves status, exit code, target path/url/name, error, and the last non-empty error
/// line (Hermes' `context_compressor_prune.py`). Falls back to head-clipping for plain text.
fn semantic_tool_stub(m: &mut Value, max: usize) {
    let Some(raw) = m.get("content").and_then(Value::as_str) else {
        return;
    };
    if raw.chars().count() <= max {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        clip_content(m, max);
        return;
    };
    let Some(obj) = v.as_object() else {
        clip_content(m, max);
        return;
    };
    let ok = obj.get("ok").and_then(Value::as_bool);
    let mut head = String::from("[tool");
    if let Some(ok) = ok {
        head.push_str(&format!(" ok={ok}"));
    }
    if let Some(code) = obj.get("exit_code").and_then(Value::as_i64) {
        head.push_str(&format!(" exit={code}"));
    }
    for key in ["path", "url", "name", "app"] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let short: String = val.chars().take(60).collect();
            head.push_str(&format!(" {key}={short}"));
            break;
        }
    }
    let mut parts = vec![head];
    if let Some(err) = obj.get("error").and_then(Value::as_str) {
        let short: String = err.lines().next().unwrap_or("").chars().take(100).collect();
        if !short.is_empty() {
            parts.push(format!("error: {short}"));
        }
    }
    if ok == Some(false) {
        let tail_src = obj
            .get("stderr")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| obj.get("stdout").and_then(Value::as_str));
        if let Some(last) = tail_src
            .and_then(|s| s.lines().rev().find(|l| !l.trim().is_empty()))
            .map(|l| l.trim().chars().take(100).collect::<String>())
        {
            parts.push(format!("last: {last}"));
        }
    } else if let Some(stdout) = obj.get("stdout").and_then(Value::as_str) {
        parts.push(format!("{} lines output", stdout.lines().count()));
    }
    let stub = format!("{}]", parts.join(" | "));
    m["content"] = json!(stub);
}

/// Shrinks a conversation to fit `budget` tokens without breaking tool-call pairing:
/// 1) compact tool results from earlier turns, 2) drop the oldest whole turns,
/// 3) progressively trim tool results in the current turn.
pub fn fit_budget(msgs: &mut Vec<Value>, tools_chars: usize, budget: usize) {
    let size = |m: &Vec<Value>| {
        estimate_tokens(serde_json::to_string(m).map(|s| s.len()).unwrap_or(0) + tools_chars)
    };
    if size(msgs) <= budget {
        return;
    }
    let last_user = msgs.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
    for m in msgs[..last_user].iter_mut().filter(|m| m["role"] == "tool") {
        semantic_tool_stub(m, 240);
    }
    let start = usize::from(msgs.first().is_some_and(|m| m["role"] == "system"));
    while size(msgs) > budget {
        let users: Vec<usize> = (start..msgs.len())
            .filter(|&i| msgs[i]["role"] == "user")
            .collect();
        let Some(&second) = users.get(1) else { break };
        msgs.drain(start..second);
    }
    for limit in [3000, 1500, 700, 300] {
        if size(msgs) <= budget {
            break;
        }
        for m in msgs.iter_mut().filter(|m| m["role"] == "tool") {
            clip_content(m, limit);
        }
    }
}

/// Adapts the shared history to one provider: Gemini needs a thought signature on every
/// tool call (a documented placeholder for calls made by other models); others must not get the field.
pub fn prepare(messages: &[Value], tools: &Value, p: &Provider) -> Vec<Value> {
    let gemini = p.name == "gemini";
    let mut out: Vec<Value> = messages
        .iter()
        .map(|m| {
            let mut m = m.clone();
            if let Some(calls) = m.get_mut("tool_calls").and_then(Value::as_array_mut) {
                for c in calls.iter_mut().filter_map(Value::as_object_mut) {
                    if gemini {
                        c.entry("extra_content").or_insert_with(
                            || json!({ "google": { "thought_signature": GEMINI_SKIP_SIGNATURE } }),
                        );
                    } else {
                        c.remove("extra_content");
                    }
                }
            }
            m
        })
        .collect();
    fit_budget(&mut out, tools.to_string().len(), p.budget);
    out
}

/// Cooldown duration (seconds) after a provider failure, benching refusals and
/// deterministic zero-output empties longer so fallback routes straight past them.
pub fn failure_cooldown(msg: &str) -> u64 {
    if msg.contains("429") {
        retry_after(msg).unwrap_or(30).min(120)
    } else if msg.contains("refusal (") || msg.contains("content_filter") {
        60
    } else if msg.contains("deterministic empty response") {
        45
    } else {
        10
    }
}

/// Seconds from a rate-limit message like "Please try again in 21.255s".
fn retry_after(msg: &str) -> Option<u64> {
    let i = msg.find("try again in ")? + "try again in ".len();
    let num: String = msg[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num.parse::<f64>().ok().map(|s| s.ceil() as u64 + 1)
}

/// Accumulates OpenAI-style streaming deltas into a complete reply. Reasoning blocks
/// (`<think>…</think>`) never reach `content` or the screen, and a reply that falls into a
/// repetition loop is stopped.
#[derive(Default)]
pub struct Accumulator {
    pub content: String,
    pub calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    pub saw_output: bool,
    think: crate::think::ThinkScrubber,
    runaway: crate::runaway::RunawayWatch,
}

impl Accumulator {
    /// Applies one `data:` payload. Returns any visible text in it.
    pub fn apply(&mut self, chunk: &Value) -> Result<Option<String>> {
        if let Some(err) = chunk.get("error") {
            bail!(
                "provider stream error: {}",
                err.get("message")
                    .and_then(Value::as_str)
                    .unwrap_or(&err.to_string())
            );
        }
        if let Some(fr) = chunk
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
            && !fr.is_empty()
        {
            self.finish_reason = Some(fr.to_string());
        }
        if chunk
            .pointer("/usage/completion_tokens")
            .and_then(Value::as_u64)
            .is_some_and(|n| n > 0)
        {
            self.saw_output = true;
        }
        let Some(delta) = chunk.pointer("/choices/0/delta") else {
            return Ok(None);
        };
        if delta
            .get("reasoning_content")
            .or_else(|| delta.get("reasoning"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
        {
            self.saw_output = true;
        }
        if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
            if !tcs.is_empty() {
                self.saw_output = true;
            }
            for tc in tcs {
                let has_id = tc
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty());
                // Some providers omit `index`: a call with an id starts a new entry, otherwise it continues the last one.
                let idx = match tc.get("index").and_then(Value::as_u64) {
                    Some(x) => x as usize,
                    None if has_id || self.calls.is_empty() => self.calls.len(),
                    None => self.calls.len() - 1,
                };
                while self.calls.len() <= idx {
                    self.calls.push(ToolCall::default());
                }
                let call = &mut self.calls[idx];
                if let Some(id) = tc.get("id").and_then(Value::as_str)
                    && !id.is_empty()
                {
                    call.id = id.to_string();
                }
                if let Some(n) = tc.pointer("/function/name").and_then(Value::as_str) {
                    call.name.push_str(n);
                }
                if let Some(a) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                    call.arguments.push_str(a);
                }
                if let Some(x) = tc.get("extra_content") {
                    call.extra = Some(x.clone());
                }
            }
        }
        match delta.get("content").and_then(Value::as_str) {
            Some(t) if !t.is_empty() => {
                self.saw_output = true;
                // Raw text, reasoning included: a model can loop inside its thinking too.
                if self.runaway.feed(t) {
                    bail!("the reply fell into a repetition loop and was stopped");
                }
                let visible = self.think.feed(t);
                Ok(self.show(visible))
            }
            _ => Ok(None),
        }
    }

    fn show(&mut self, visible: String) -> Option<String> {
        if visible.is_empty() {
            return None;
        }
        self.content.push_str(&visible);
        Some(visible)
    }

    /// End of the stream: releases text held back while a tag was undecided.
    pub fn flush(&mut self) -> Option<String> {
        let tail = self.think.flush();
        self.show(tail)
    }

    pub fn finish(mut self) -> (String, Vec<ToolCall>) {
        let _ = self.flush();
        self.calls.retain(|c| !c.name.is_empty());
        for (i, c) in self.calls.iter_mut().enumerate() {
            if c.id.is_empty() {
                c.id = format!("call_{i}_{}", chrono::Utc::now().timestamp_millis());
            }
            if c.arguments.trim().is_empty() {
                c.arguments = "{}".into();
            }
        }
        (self.content, self.calls)
    }
}

impl Llm {
    pub fn new(providers: Vec<Provider>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_keepalive(Duration::from_secs(30))
            .user_agent("darling-desktop/1.0")
            .build()
            .expect("http client");
        Llm {
            http,
            providers,
            team: Team::default(),
            uncensored: Uncensored::default(),
            uncensored_on: std::sync::atomic::AtomicBool::new(false),
            cooldown: Mutex::new(HashMap::new()),
            online: std::sync::atomic::AtomicBool::new(true),
        }
    }

    /// Every brain the configuration has: quick providers, the team and the uncensored
    /// ones, in the mode the user last chose.
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        let llm = Llm::new(cfg.providers.clone())
            .with_team(cfg.team.clone())
            .with_uncensored(cfg.uncensored.clone());
        llm.set_uncensored(cfg.prefs().uncensored);
        llm
    }

    /// Adds the deep team's provider chains (see [`Team`]).
    pub fn with_team(mut self, team: Team) -> Self {
        self.team = team;
        self
    }

    /// Adds the uncensored brains (see [`Uncensored`]); they run only in Uncensored mode.
    pub fn with_uncensored(mut self, uncensored: Uncensored) -> Self {
        self.uncensored = uncensored;
        self
    }

    /// Turns Uncensored mode on or off. It takes effect only when an uncensored provider
    /// is configured; returns whether it is now in effect.
    pub fn set_uncensored(&self, on: bool) -> bool {
        let effective = on && self.can_uncensor();
        self.uncensored_on
            .store(effective, std::sync::atomic::Ordering::Relaxed);
        effective
    }

    pub fn can_uncensor(&self) -> bool {
        !self.uncensored.quick.is_empty()
    }

    pub fn uncensored_labels(&self) -> Vec<String> {
        self.uncensored.labels()
    }

    pub fn is_uncensored(&self) -> bool {
        self.uncensored_on
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// True when a large-context team model (or any long-budget provider) is configured.
    pub fn has_team(&self) -> bool {
        !self.team.worker.is_empty()
    }

    /// The model a role tries first, for the activity feed.
    pub fn first_model(&self, role: Role) -> String {
        self.chain(role)
            .first()
            .map(|p| p.model.clone())
            .unwrap_or_default()
    }

    fn chain(&self, role: Role) -> &[Provider] {
        if self.is_uncensored() {
            return match role {
                Role::Quick => &self.uncensored.quick,
                _ => &self.uncensored.deep,
            };
        }
        match role {
            Role::Quick => &self.providers,
            r => {
                let c = self.team.chain(r);
                if c.is_empty() { &self.providers } else { c }
            }
        }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn has_providers(&self) -> bool {
        !self.providers.is_empty()
    }

    fn available(&self) -> Vec<&Provider> {
        self.available_in(self.chain(Role::Quick))
    }

    pub fn set_online(&self, online: bool) {
        self.online
            .store(online, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn is_online(&self) -> bool {
        self.online.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A model on this computer is configured, so Darling can think offline.
    pub fn has_local(&self) -> bool {
        self.providers.iter().any(|p| p.local)
    }

    fn available_in<'a>(&self, chain: &'a [Provider]) -> Vec<&'a Provider> {
        // Offline: only local models can answer, so don't wait on cloud timeouts.
        let chain: Vec<&'a Provider> = if !self.is_online() && chain.iter().any(|p| p.local) {
            chain.iter().filter(|p| p.local).collect()
        } else {
            chain.iter().collect()
        };
        let cd = self.cooldown.lock().unwrap_or_else(|e| e.into_inner());
        let ready: Vec<&'a Provider> = chain
            .iter()
            .filter(|p| cd.get(&cool_key(p)).is_none_or(|t| Instant::now() >= *t))
            .copied()
            .collect();
        if ready.is_empty() { chain } else { ready }
    }

    fn cool(&self, p: &Provider, secs: u64) {
        self.cooldown
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cool_key(p), Instant::now() + Duration::from_secs(secs));
    }

    /// Opens a TLS connection to the first provider so the first real request is fast.
    pub async fn warm_up(&self) {
        if let Some(p) = self.chain(Role::Quick).first() {
            let _ = self
                .http
                .get(format!("{}/models", p.base))
                .bearer_auth(&p.key)
                .timeout(Duration::from_secs(5))
                .send()
                .await;
        }
    }

    /// Streams a chat completion, calling `on_text` for each visible token. Falls through
    /// providers until one succeeds; never switches provider after text was shown.
    pub async fn chat(
        &self,
        messages: &[Value],
        tools: &Value,
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Reply> {
        self.chat_as(Role::Quick, messages, tools, on_text).await
    }

    /// One complete, non-streamed answer without tools (plans, reviews, summaries).
    pub async fn complete(&self, role: Role, messages: &[Value]) -> Result<Reply> {
        self.chat_as(role, messages, &json!([]), &mut |_| {}).await
    }

    /// [`Llm::chat`] on a role's provider chain.
    pub async fn chat_as(
        &self,
        role: Role,
        messages: &[Value],
        tools: &Value,
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Reply> {
        self.chat_opts(role, messages, tools, false, on_text).await
    }

    /// `text_only` keeps the tools visible (so the tool history stays valid for every
    /// provider) but forbids calling them: the model must answer in words.
    pub async fn chat_opts(
        &self,
        role: Role,
        messages: &[Value],
        tools: &Value,
        text_only: bool,
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Reply> {
        let chain = self.chain(role);
        if chain.is_empty() {
            bail!(
                "No AI provider connected. Add a key or a local model in Settings › AI Providers."
            );
        }
        let mut errors = vec![];
        let ready = self.available_in(chain);
        // Retention beats raw speed: if this conversation only fits a small-budget provider
        // (Groq's free tier) by dropping earlier turns, and a ready provider holds all of it,
        // use that one instead.
        let need = estimate_tokens(
            serde_json::to_string(messages)
                .map(|s| s.len())
                .unwrap_or(0)
                + tools.to_string().len(),
        );
        let fits = |p: &Provider| need <= p.budget;
        let ready: Vec<&Provider> =
            if ready.iter().any(|p| fits(p)) && !ready.first().is_some_and(|p| fits(p)) {
                ready
                    .iter()
                    .copied()
                    .filter(|p| fits(p))
                    .chain(ready.iter().copied().filter(|p| !fits(p)))
                    .collect()
            } else {
                ready
            };
        for p in ready {
            let mut shown = false;
            match self
                .stream_once(p, messages, tools, text_only, &mut |t| {
                    shown = true;
                    on_text(t)
                })
                .await
            {
                Ok((content, tool_calls)) => {
                    return Ok(Reply {
                        content,
                        tool_calls,
                        provider: p.name,
                    });
                }
                Err(e) => {
                    tracing::warn!("provider {} failed: {e:#}", p.name);
                    let msg = format!("{e:#}");
                    self.cool(p, failure_cooldown(&msg));
                    if shown {
                        return Err(e);
                    }
                    errors.push(format!(
                        "{}: {}",
                        p.name,
                        msg.chars().take(200).collect::<String>()
                    ));
                }
            }
        }
        Err(anyhow!("All AI providers failed — {}", errors.join(" | ")))
    }

    async fn stream_once(
        &self,
        p: &Provider,
        messages: &[Value],
        tools: &Value,
        text_only: bool,
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<(String, Vec<ToolCall>)> {
        let messages = prepare(messages, tools, p);
        let mut body = json!({
            "model": p.model,
            "messages": messages,
            "stream": true,
            "temperature": 0.3,
        });
        if tools.as_array().is_some_and(|t| !t.is_empty()) {
            body["tools"] = tools.clone();
            body["tool_choice"] = json!(if text_only { "none" } else { "auto" });
        }
        if p.model.contains("gpt-oss") {
            body["reasoning_effort"] = json!("low");
        }
        if let Some(t) = crate::nvidia::tune(&p.model, p.deep) {
            crate::nvidia::merge(&mut body, &t);
        }
        crate::nvidia::merge(&mut body, &p.extra);
        if !p.fallbacks.is_empty() {
            let mut models = vec![p.model.clone()];
            models.extend(p.fallbacks.iter().cloned());
            body["models"] = json!(models);
        }
        let mut retried_no_tools = false;
        let mut retried_busy = false;
        let res = loop {
            let mut req = self
                .http
                .post(format!("{}/chat/completions", p.base))
                .json(&body)
                .timeout(Duration::from_secs(120));
            if p.name != "apisfreellm" {
                req = req.bearer_auth(&p.key);
            }
            if p.name == "openuncensored" {
                req = req.header("X-Title", "Darling");
            }
            let res = req.send().await.context("request failed")?;
            let status = res.status();
            if status.is_success() {
                break res;
            }
            let code = status.as_u16();
            // APIsFreeLLM is text-only: if it rejects OpenAI `tools`, retry once without them.
            if p.name == "apisfreellm"
                && !retried_no_tools
                && matches!(code, 400 | 422)
                && body.get("tools").is_some()
            {
                if let Some(obj) = body.as_object_mut() {
                    obj.remove("tools");
                    obj.remove("tool_choice");
                }
                retried_no_tools = true;
                continue;
            }
            // APIsFreeLLM asks callers to wait ~2 s and retry on 503 or transient 429.
            if p.name == "apisfreellm" && !retried_busy && matches!(code, 503 | 429) {
                let text = res.text().await.unwrap_or_default();
                let daily = code == 429 && text.to_lowercase().contains("daily");
                if !daily {
                    retried_busy = true;
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
                bail!(
                    "HTTP {status}: {}",
                    text.chars().take(300).collect::<String>()
                );
            }
            let text = res.text().await.unwrap_or_default();
            bail!(
                "HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            );
        };
        let mut stream = res.bytes_stream();
        let mut buf: Vec<u8> = vec![];
        let mut acc = Accumulator::default();
        'outer: loop {
            let next = tokio::time::timeout(IDLE, stream.next())
                .await
                .map_err(|_| anyhow!("stream stalled"))?;
            let Some(chunk) = next else { break };
            buf.extend_from_slice(&chunk.context("stream read")?);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line);
                let line = line.trim();
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    break 'outer;
                }
                let v: Value = match serde_json::from_str(data) {
                    Ok(v) => v,
                    Err(_) => continue, // keep-alive comments or partial vendor noise
                };
                if let Some(t) = acc.apply(&v)? {
                    on_text(&t);
                }
            }
        }
        if let Some(t) = acc.flush() {
            on_text(&t);
        }
        let finish_reason = acc.finish_reason.clone();
        let saw_output = acc.saw_output;
        let (content, calls) = acc.finish();
        if content.trim().is_empty() && calls.is_empty() {
            match finish_reason.as_deref() {
                Some(fr @ ("content_filter" | "refusal")) => bail!("refusal ({fr})"),
                _ if !saw_output => bail!("deterministic empty response (0 output tokens)"),
                _ => bail!("empty response"),
            }
        }
        Ok((content, calls))
    }

    /// One-shot question about an image (data URL).
    pub async fn vision(&self, question: &str, data_url: &str) -> Result<String> {
        let mut errors = vec![];
        for p in self.available().into_iter().filter(|p| p.vision.is_some()) {
            let mut body = json!({
                "model": p.vision,
                "temperature": 0.2,
                "messages": [{
                    "role": "user",
                    "content": [
                        { "type": "text", "text": format!("{question}\n\nAnswer precisely and concisely. Quote any visible text exactly.") },
                        { "type": "image_url", "image_url": { "url": data_url } }
                    ]
                }]
            });
            if let Some(t) = p
                .vision
                .as_deref()
                .and_then(|m| crate::nvidia::tune(m, false))
            {
                crate::nvidia::merge(&mut body, &t);
            }
            crate::nvidia::merge(&mut body, &p.extra);
            let res = self
                .http
                .post(format!("{}/chat/completions", p.base))
                .bearer_auth(&p.key)
                .json(&body)
                .timeout(Duration::from_secs(60))
                .send()
                .await;
            match res {
                Ok(r) if r.status().is_success() => {
                    let v: Value = r.json().await?;
                    if let Some(t) = v
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                    {
                        let answer = crate::think::strip(t);
                        if !answer.trim().is_empty() {
                            return Ok(answer.trim().to_string());
                        }
                    }
                    errors.push(format!("{}: no content", p.name));
                }
                Ok(r) => errors.push(format!("{}: HTTP {}", p.name, r.status())),
                Err(e) => errors.push(format!("{}: {e}", p.name)),
            }
        }
        Err(anyhow!("Vision failed — {}", errors.join(" | ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_streamed_tool_calls() {
        let mut a = Accumulator::default();
        for chunk in [
            json!({"choices":[{"delta":{"content":"Hel"}}]}),
            json!({"choices":[{"delta":{"content":"lo"}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"set_volume","arguments":"{\"per"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"cent\":40}"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":1,"id":"c2","function":{"name":"system_status"}}]}}]}),
        ] {
            a.apply(&chunk).unwrap();
        }
        let (text, calls) = a.finish();
        assert_eq!(text, "Hello");
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[0],
            ToolCall {
                id: "c1".into(),
                name: "set_volume".into(),
                arguments: "{\"percent\":40}".into(),
                extra: None
            }
        );
        assert_eq!(calls[1].arguments, "{}");
    }

    fn provider(name: &'static str, budget: usize) -> Provider {
        Provider {
            name,
            model: "m".into(),
            budget,
            ..Provider::default()
        }
    }

    #[test]
    fn uncensored_mode_uses_only_uncensored_brains() {
        let plain = Llm::new(vec![provider("groq", 5_500)]);
        assert!(!plain.set_uncensored(true), "nothing to switch to");
        assert_eq!(plain.chain(Role::Quick)[0].name, "groq");

        let llm = Llm::new(vec![provider("groq", 5_500)])
            .with_team(Team {
                planner: vec![provider("nvidia", 120_000)],
                ..Team::default()
            })
            .with_uncensored(Uncensored {
                quick: vec![provider("venice", 60_000)],
                deep: vec![provider("venice-deep", 120_000)],
            });
        assert!(llm.set_uncensored(true));
        assert_eq!(llm.chain(Role::Quick)[0].name, "venice");
        assert_eq!(llm.chain(Role::Planner)[0].name, "venice-deep");
        assert!(llm.available().iter().all(|p| p.name == "venice"));
        llm.set_uncensored(false);
        assert_eq!(llm.chain(Role::Quick)[0].name, "groq");
        assert_eq!(llm.chain(Role::Planner)[0].name, "nvidia");
    }

    #[test]
    fn a_cooling_model_does_not_bench_its_siblings() {
        let mut a = provider("nvidia", 60_000);
        a.model = "slow".into();
        let mut b = provider("nvidia", 60_000);
        b.model = "fast".into();
        let llm = Llm::new(vec![a.clone(), b]);
        llm.cool(&a, 60);
        let ready: Vec<_> = llm.available().iter().map(|p| p.model.clone()).collect();
        assert_eq!(ready, ["fast"]);
    }

    fn convo(turns: usize, tool_len: usize) -> Vec<Value> {
        let mut v = vec![json!({"role":"system","content":"sys"})];
        for t in 0..turns {
            v.push(json!({"role":"user","content":format!("q{t}")}));
            v.push(json!({"role":"assistant","content":"","tool_calls":[{"id":format!("c{t}"),"type":"function","function":{"name":"x","arguments":"{}"}}]}));
            v.push(json!({"role":"tool","tool_call_id":format!("c{t}"),"content":"x".repeat(tool_len)}));
            v.push(json!({"role":"assistant","content":format!("a{t}")}));
        }
        v
    }

    fn valid_pairs(msgs: &[Value]) -> bool {
        // every tool message follows an assistant message that declared its id
        let mut declared = std::collections::HashSet::new();
        for m in msgs {
            if let Some(calls) = m["tool_calls"].as_array() {
                for c in calls {
                    declared.insert(c["id"].as_str().unwrap().to_string());
                }
            }
            if m["role"] == "tool" && !declared.contains(m["tool_call_id"].as_str().unwrap()) {
                return false;
            }
        }
        true
    }

    #[test]
    fn fits_budget_and_keeps_pairs() {
        let msgs = convo(12, 6000);
        let out = prepare(&msgs, &json!([]), &provider("groq", 5_500));
        let size = estimate_tokens(serde_json::to_string(&out).unwrap().len());
        assert!(size <= 5_500, "still {size} tokens");
        assert_eq!(out[0]["role"], "system");
        assert_eq!(out.last().unwrap()["content"], "a11"); // newest turn kept
        assert!(valid_pairs(&out));
    }

    #[test]
    fn huge_single_turn_is_trimmed_not_dropped() {
        let msgs = convo(1, 80_000);
        let out = prepare(&msgs, &json!([]), &provider("groq", 5_500));
        assert_eq!(out.len(), msgs.len());
        assert!(estimate_tokens(serde_json::to_string(&out).unwrap().len()) <= 5_500);
    }

    #[test]
    fn gemini_gets_signatures_others_do_not() {
        let mut msgs = convo(1, 10);
        msgs[2]["tool_calls"][0]["extra_content"] = json!({"google":{"thought_signature":"REAL"}});
        msgs.push(json!({"role":"assistant","content":"","tool_calls":[{"id":"z","type":"function","function":{"name":"x","arguments":"{}"}}]}));
        let g = prepare(&msgs, &json!([]), &provider("gemini", 60_000));
        assert_eq!(
            g[2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
            "REAL"
        );
        assert_eq!(
            g[5]["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
            GEMINI_SKIP_SIGNATURE
        );
        let o = prepare(&msgs, &json!([]), &provider("groq", 60_000));
        assert!(o[2]["tool_calls"][0].get("extra_content").is_none());
    }

    #[tokio::test]
    async fn long_conversation_prefers_a_provider_that_holds_it() {
        // Both providers are unreachable; the error order shows which was tried first.
        let mut small = provider("groq", 500);
        small.base = "http://127.0.0.1:9".into();
        let mut big = provider("gemini", 60_000);
        big.base = "http://127.0.0.1:9".into();
        let llm = Llm::new(vec![small, big]);
        let long = convo(6, 2_000);
        let err = llm
            .chat(&long, &json!([]), &mut |_| {})
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.find("gemini").unwrap() < err.find("groq").unwrap(),
            "{err}"
        );
        let llm = Llm::new(vec![
            provider_at("groq", 60_000),
            provider_at("gemini", 60_000),
        ]);
        let err = llm
            .chat(&convo(1, 10), &json!([]), &mut |_| {})
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.find("groq").unwrap() < err.find("gemini").unwrap(),
            "{err}"
        );
    }

    fn provider_at(name: &'static str, budget: usize) -> Provider {
        let mut p = provider(name, budget);
        p.base = "http://127.0.0.1:9".into();
        p
    }

    #[test]
    fn offline_keeps_only_local_models() {
        let mut local = provider("local", 8_000);
        local.local = true;
        let llm = Llm::new(vec![provider("groq", 5_500), local]);
        assert_eq!(llm.available().len(), 2);
        llm.set_online(false);
        let names: Vec<_> = llm.available().iter().map(|p| p.name).collect();
        assert_eq!(names, vec!["local"]);
        // Without a local model, offline changes nothing (the error says why).
        let cloud = Llm::new(vec![provider("groq", 5_500)]);
        cloud.set_online(false);
        assert_eq!(cloud.available().len(), 1);
    }

    #[test]
    fn parses_retry_after() {
        assert_eq!(retry_after("Please try again in 21.255s. Need"), Some(23));
        assert_eq!(retry_after("nothing"), None);
    }

    #[test]
    fn captures_extra_content() {
        let mut a = Accumulator::default();
        a.apply(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"n","arguments":"{}"},"extra_content":{"google":{"thought_signature":"S"}}}]}}]})).unwrap();
        let (_, calls) = a.finish();
        assert_eq!(
            calls[0].extra.as_ref().unwrap()["google"]["thought_signature"],
            "S"
        );
    }

    #[test]
    fn reasoning_never_reaches_the_reply() {
        let mut a = Accumulator::default();
        let mut shown = String::new();
        for t in [
            "<think>",
            "they want the volume",
            "</think>",
            "Volume is ",
            "40%.",
        ] {
            if let Some(v) = a
                .apply(&json!({"choices":[{"delta":{"content":t}}]}))
                .unwrap()
            {
                shown.push_str(&v);
            }
        }
        if let Some(v) = a.flush() {
            shown.push_str(&v);
        }
        assert_eq!(shown, "Volume is 40%.");
        assert_eq!(a.finish().0, "Volume is 40%.");
    }

    #[test]
    fn a_looping_reply_is_stopped() {
        let mut a = Accumulator::default();
        let chunk = json!({"choices":[{"delta":{"content":"Opening Firefox for you right now, one moment please.\n"}}]});
        let stopped = (0..1_000).any(|_| a.apply(&chunk).is_err());
        assert!(stopped);
    }

    #[test]
    fn stream_error_surfaces() {
        let mut a = Accumulator::default();
        assert!(
            a.apply(&json!({"error":{"message":"rate limited"}}))
                .is_err()
        );
    }

    #[test]
    fn tracks_finish_reason_output_and_fast_fallback_cooldowns() {
        let mut refusal = Accumulator::default();
        refusal
            .apply(&json!({"choices":[{"delta":{},"finish_reason":"content_filter"}]}))
            .unwrap();
        assert_eq!(refusal.finish_reason.as_deref(), Some("content_filter"));
        assert!(!refusal.saw_output);

        let mut reasoned = Accumulator::default();
        reasoned
            .apply(
                &json!({"choices":[{"delta":{"reasoning_content":"hmm"},"finish_reason":"stop"}]}),
            )
            .unwrap();
        assert!(reasoned.saw_output);

        let mut billed = Accumulator::default();
        billed
            .apply(&json!({"choices":[],"usage":{"completion_tokens":5}}))
            .unwrap();
        assert!(billed.saw_output);

        assert_eq!(failure_cooldown("refusal (content_filter)"), 60);
        assert_eq!(
            failure_cooldown("deterministic empty response (0 output tokens)"),
            45
        );
        assert_eq!(failure_cooldown("empty response"), 10);
        assert_eq!(failure_cooldown("HTTP 429: Please try again in 12s"), 13);
    }

    #[test]
    fn semantic_stub_preserves_failure_exit_and_last_error_line() {
        let noisy = "info line\n".repeat(40);
        let payload = json!({
            "ok": false,
            "exit_code": 2,
            "stderr": format!("{noisy}fatal: build exploded at main.rs:42\n")
        })
        .to_string();
        let mut msgs = vec![
            json!({"role":"user","content":"build"}),
            json!({"role":"assistant","content":"","tool_calls":[{"id":"1","type":"function","function":{"name":"run_shell","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"1","content": payload}),
            json!({"role":"assistant","content":"failed"}),
            json!({"role":"user","content":"why?"}),
        ];
        fit_budget(&mut msgs, 0, 120);
        let stub = msgs[2]["content"].as_str().unwrap();
        assert!(
            stub.contains("ok=false") && stub.contains("exit=2"),
            "{stub}"
        );
        assert!(
            stub.contains("fatal: build exploded at main.rs:42"),
            "{stub}"
        );
    }
}
