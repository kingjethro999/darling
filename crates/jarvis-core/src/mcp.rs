//! Model Context Protocol client: Darling uses the same MCP servers as Hermes Agent.
//!
//! Servers come from `~/.config/darling/mcp.json` (`{"mcpServers": {name: {...}}}`, the
//! Claude/Cursor shape) and from Hermes' `~/.hermes/config.yaml` (`mcp_servers:`), Darling's
//! own file winning on a name clash. Both transports are supported: stdio (`command`,
//! `args`, `env`) and streamable HTTP (`url`, `headers`). Connections open lazily on first
//! use and are reused. Server credentials (headers, env) go to the server only — they are
//! never shown to the model or listed.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
    sync::Mutex,
};

const PROTOCOL: &str = "2025-06-18";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(45);
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq)]
pub enum Transport {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
}

#[derive(Clone, Debug)]
pub struct Server {
    pub name: String,
    pub transport: Transport,
    pub source: &'static str,
}

#[derive(Clone, Debug)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub schema: Value,
    pub read_only: bool,
    pub destructive: bool,
}

enum Conn {
    Stdio {
        _child: Child,
        stdin: ChildStdin,
        stdout: BufReader<ChildStdout>,
    },
    Http {
        session: Option<String>,
    },
}

struct Live {
    conn: Conn,
    next_id: u64,
    tools: Vec<ToolInfo>,
}

pub struct Mcp {
    servers: Vec<Server>,
    http: reqwest::Client,
    live: Mutex<HashMap<String, Live>>,
}

// ------------------------------------------------------------------ config loading

/// Minimal YAML reader for config files: block maps, block lists and scalars by
/// indentation, which is all an `mcp_servers:` section uses. Flow style is not supported.
pub fn parse_yaml(text: &str) -> Value {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|l| (l.len() - l.trim_start().len(), l.trim_end()))
        .collect();
    let mut i = 0;
    parse_block(&lines, &mut i, 0)
}

fn scalar(v: &str) -> Value {
    let v = v.trim();
    let unq = v.trim_matches('"').trim_matches('\'');
    match v {
        "true" => json!(true),
        "false" => json!(false),
        "null" | "~" => Value::Null,
        _ if v.parse::<i64>().is_ok() => json!(v.parse::<i64>().unwrap_or(0)),
        _ => json!(unq),
    }
}

fn parse_block(lines: &[(usize, &str)], i: &mut usize, indent: usize) -> Value {
    let Some(&(ind, first)) = lines.get(*i) else {
        return Value::Null;
    };
    if ind < indent {
        return Value::Null;
    }
    let base = ind;
    if first.trim_start().starts_with("- ") || first.trim() == "-" {
        let mut list = vec![];
        while let Some(&(ind, line)) = lines.get(*i) {
            if ind != base || !line.trim_start().starts_with('-') {
                break;
            }
            let item = line.trim_start()[1..].trim();
            *i += 1;
            if item.is_empty() {
                list.push(parse_block(lines, i, base + 1));
            } else if let Some((k, v)) = item.split_once(": ").filter(|(k, _)| !k.contains(' ')) {
                // "- key: value" starts an inline map item.
                let mut m = Map::new();
                m.insert(k.trim().into(), scalar(v));
                if let Value::Object(rest) = parse_block(lines, i, base + 1) {
                    m.extend(rest);
                }
                list.push(Value::Object(m));
            } else {
                list.push(scalar(item));
            }
        }
        return Value::Array(list);
    }
    let mut map = Map::new();
    while let Some(&(ind, line)) = lines.get(*i) {
        if ind != base {
            if ind < base {
                break;
            }
            *i += 1; // malformed deeper line; skip
            continue;
        }
        let t = line.trim_start();
        let Some((k, v)) = t.split_once(':') else {
            *i += 1;
            continue;
        };
        *i += 1;
        let key = k.trim().trim_matches('"').trim_matches('\'').to_string();
        let v = v.trim();
        let value = if v.is_empty() {
            match lines.get(*i) {
                Some(&(next, nl))
                    if next > base || (next == base && nl.trim_start().starts_with("- ")) =>
                {
                    parse_block(lines, i, if next > base { base + 1 } else { base })
                }
                _ => Value::Null,
            }
        } else {
            scalar(v)
        };
        map.insert(key, value);
    }
    Value::Object(map)
}

fn pairs(v: &Value) -> Vec<(String, String)> {
    v.as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string()),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// One server entry in either config shape; `None` when disabled or incomplete.
pub fn server_from(name: &str, v: &Value, source: &'static str) -> Option<Server> {
    if v.get("enabled") == Some(&json!(false)) || v.get("disabled") == Some(&json!(true)) {
        return None;
    }
    let transport = if let Some(url) = v.get("url").and_then(Value::as_str) {
        Transport::Http {
            url: url.to_string(),
            headers: pairs(v.get("headers").unwrap_or(&Value::Null)),
        }
    } else {
        Transport::Stdio {
            command: v.get("command")?.as_str()?.to_string(),
            args: v
                .get("args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            x.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| x.to_string())
                        })
                        .collect()
                })
                .unwrap_or_default(),
            env: pairs(v.get("env").unwrap_or(&Value::Null)),
        }
    };
    Some(Server {
        name: name.to_string(),
        transport,
        source,
    })
}

pub fn load_servers(darling_json: Option<PathBuf>, hermes_yaml: Option<PathBuf>) -> Vec<Server> {
    let mut out: Vec<Server> = vec![];
    if let Some(p) = darling_json
        && let Ok(t) = std::fs::read_to_string(p)
        && let Ok(v) = serde_json::from_str::<Value>(&t)
        && let Some(m) = v
            .get("mcpServers")
            .or(v.get("mcp_servers"))
            .and_then(Value::as_object)
    {
        out.extend(m.iter().filter_map(|(k, v)| server_from(k, v, "darling")));
    }
    if let Some(p) = hermes_yaml
        && let Ok(t) = std::fs::read_to_string(p)
        && let Some(m) = parse_yaml(&t).get("mcp_servers").and_then(Value::as_object)
    {
        for (k, v) in m {
            if !out.iter().any(|s| &s.name == k)
                && let Some(s) = server_from(k, v, "hermes")
            {
                out.push(s);
            }
        }
    }
    out
}

// ------------------------------------------------------------------ JSON-RPC

/// Extracts the JSON-RPC response with `id` from a streamable-HTTP body (JSON or SSE).
fn response_from_body(body: &str, id: u64) -> Option<Value> {
    let try_one = |v: Value| -> Option<Value> {
        match v {
            Value::Array(items) => items.into_iter().find(|m| m["id"] == json!(id)),
            m if m["id"] == json!(id) => Some(m),
            _ => None,
        }
    };
    if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
        return try_one(v);
    }
    let mut data = String::new();
    for line in body.lines().chain(std::iter::once("")) {
        if let Some(d) = line.strip_prefix("data:") {
            data.push_str(d.trim_start());
        } else if line.trim().is_empty() && !data.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(&data)
                && let Some(m) = try_one(v)
            {
                return Some(m);
            }
            data.clear();
        }
    }
    None
}

fn result_of(msg: Value) -> Result<Value> {
    if let Some(e) = msg.get("error") {
        bail!(
            "{}",
            e.get("message")
                .and_then(Value::as_str)
                .unwrap_or(&e.to_string())
        );
    }
    Ok(msg.get("result").cloned().unwrap_or(Value::Null))
}

impl Mcp {
    pub fn new(http: reqwest::Client) -> Mcp {
        let home = dirs::home_dir().unwrap_or_default();
        let own = dirs::config_dir().map(|d| d.join("darling").join("mcp.json"));
        Mcp::with_servers(
            load_servers(own, Some(home.join(".hermes/config.yaml"))),
            http,
        )
    }

    pub fn with_servers(servers: Vec<Server>, http: reqwest::Client) -> Mcp {
        Mcp {
            servers,
            http,
            live: Mutex::new(HashMap::new()),
        }
    }

    pub fn servers(&self) -> &[Server] {
        &self.servers
    }

    /// Names and transports only — never headers or env.
    pub fn describe(&self) -> Value {
        json!(self.servers.iter().map(|s| json!({
            "name": s.name,
            "from": s.source,
            "kind": match &s.transport { Transport::Stdio { .. } => "local", Transport::Http { .. } => "remote" },
        })).collect::<Vec<_>>())
    }

    fn server(&self, name: &str) -> Result<&Server> {
        self.servers
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| {
                anyhow!(
                    "No MCP server named {name}. Known: {}",
                    self.servers
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }

    async fn request(
        &self,
        server: &Server,
        live: &mut Live,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        live.next_id += 1;
        let id = live.next_id;
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        match &mut live.conn {
            Conn::Stdio { stdin, stdout, .. } => {
                let mut line = msg.to_string();
                line.push('\n');
                stdin
                    .write_all(line.as_bytes())
                    .await
                    .context("server stdin closed")?;
                stdin.flush().await?;
                let read = async {
                    loop {
                        let mut buf = String::new();
                        if stdout.read_line(&mut buf).await? == 0 {
                            bail!("server exited");
                        }
                        let Ok(v) = serde_json::from_str::<Value>(buf.trim()) else {
                            continue;
                        };
                        if v["id"] == json!(id) && v.get("method").is_none() {
                            return Ok(v);
                        }
                        // A request from the server (e.g. ping): answer so it doesn't stall.
                        if let (Some(sid), Some(m)) =
                            (v.get("id"), v.get("method").and_then(Value::as_str))
                        {
                            let reply = if m == "ping" {
                                json!({ "jsonrpc": "2.0", "id": sid, "result": {} })
                            } else {
                                json!({ "jsonrpc": "2.0", "id": sid, "error": { "code": -32601, "message": "not supported by Darling" } })
                            };
                            let mut l = reply.to_string();
                            l.push('\n');
                            stdin.write_all(l.as_bytes()).await?;
                        }
                    }
                };
                result_of(
                    tokio::time::timeout(timeout, read)
                        .await
                        .map_err(|_| anyhow!("{} timed out on {method}", server.name))??,
                )
            }
            Conn::Http { session } => {
                let Transport::Http { url, headers } = &server.transport else {
                    unreachable!()
                };
                let mut req = self
                    .http
                    .post(url)
                    .header("Accept", "application/json, text/event-stream")
                    .header("MCP-Protocol-Version", PROTOCOL)
                    .json(&msg)
                    .timeout(timeout);
                for (k, v) in headers {
                    req = req.header(k, v);
                }
                if let Some(s) = session.as_ref() {
                    req = req.header("Mcp-Session-Id", s);
                }
                let res = req
                    .send()
                    .await
                    .with_context(|| format!("{} unreachable", server.name))?;
                if let Some(s) = res
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|v| v.to_str().ok())
                {
                    *session = Some(s.to_string());
                }
                let status = res.status();
                let body = res.text().await.unwrap_or_default();
                if status.as_u16() == 401 || status.as_u16() == 403 {
                    bail!(
                        "{} needs sign-in (HTTP {status}); add a token for it in Hermes or ~/.config/darling/mcp.json",
                        server.name
                    );
                }
                if !status.is_success() {
                    bail!(
                        "{} returned HTTP {status}: {}",
                        server.name,
                        body.chars().take(200).collect::<String>()
                    );
                }
                result_of(
                    response_from_body(&body, id)
                        .ok_or_else(|| anyhow!("{} sent no reply for {method}", server.name))?,
                )
            }
        }
    }

    async fn notify(&self, server: &Server, live: &mut Live, method: &str) {
        let msg = json!({ "jsonrpc": "2.0", "method": method });
        match &mut live.conn {
            Conn::Stdio { stdin, .. } => {
                let mut l = msg.to_string();
                l.push('\n');
                let _ = stdin.write_all(l.as_bytes()).await;
            }
            Conn::Http { session } => {
                let Transport::Http { url, headers } = &server.transport else {
                    return;
                };
                let mut req = self
                    .http
                    .post(url)
                    .header("Accept", "application/json, text/event-stream")
                    .header("MCP-Protocol-Version", PROTOCOL)
                    .json(&msg)
                    .timeout(Duration::from_secs(10));
                for (k, v) in headers {
                    req = req.header(k, v);
                }
                if let Some(s) = session.as_ref() {
                    req = req.header("Mcp-Session-Id", s);
                }
                let _ = req.send().await;
            }
        }
    }

    async fn connect(&self, server: &Server) -> Result<Live> {
        let conn = match &server.transport {
            Transport::Stdio { command, args, env } => {
                let mut cmd = tokio::process::Command::new(command);
                crate::safety::scrub_child_env(&mut cmd);
                cmd.args(args)
                    .envs(env.iter().cloned())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .kill_on_drop(true);
                let mut child = cmd
                    .spawn()
                    .with_context(|| format!("could not start {command}"))?;
                let stdin = child.stdin.take().context("no stdin")?;
                let stdout = BufReader::new(child.stdout.take().context("no stdout")?);
                Conn::Stdio {
                    _child: child,
                    stdin,
                    stdout,
                }
            }
            Transport::Http { .. } => Conn::Http { session: None },
        };
        let mut live = Live {
            conn,
            next_id: 0,
            tools: vec![],
        };
        self.request(
            server,
            &mut live,
            "initialize",
            json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "darling", "version": env!("CARGO_PKG_VERSION") } }),
            CONNECT_TIMEOUT,
        )
        .await?;
        self.notify(server, &mut live, "notifications/initialized")
            .await;
        let mut cursor: Option<String> = None;
        for _ in 0..10 {
            let params = cursor
                .as_ref()
                .map(|c| json!({ "cursor": c }))
                .unwrap_or(json!({}));
            let r = self
                .request(server, &mut live, "tools/list", params, CONNECT_TIMEOUT)
                .await?;
            for t in r["tools"].as_array().cloned().unwrap_or_default() {
                live.tools.push(ToolInfo {
                    name: t["name"].as_str().unwrap_or_default().to_string(),
                    description: t["description"]
                        .as_str()
                        .unwrap_or_default()
                        .chars()
                        .take(200)
                        .collect(),
                    schema: t.get("inputSchema").cloned().unwrap_or(json!({})),
                    read_only: t.pointer("/annotations/readOnlyHint") == Some(&json!(true)),
                    destructive: t.pointer("/annotations/destructiveHint") == Some(&json!(true)),
                });
            }
            cursor = r["nextCursor"].as_str().map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(live)
    }

    async fn with_live<T>(
        &self,
        name: &str,
        f: impl AsyncFnOnce(&Server, &mut Live) -> Result<T>,
    ) -> Result<T> {
        let server = self.server(name)?.clone();
        let mut map = self.live.lock().await;
        if !map.contains_key(&server.name) {
            let live = self.connect(&server).await?;
            map.insert(server.name.clone(), live);
        }
        let live = map.get_mut(&server.name).expect("just inserted");
        let out = f(&server, live).await;
        if out.is_err() && matches!(live.conn, Conn::Stdio { .. }) {
            map.remove(&server.name); // a broken pipe reconnects next time
        }
        out
    }

    /// The server's tools, optionally filtered by words in their name or description.
    pub async fn tools(&self, server: &str, query: Option<&str>) -> Result<Vec<ToolInfo>> {
        let words: Vec<String> = query
            .unwrap_or("")
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        self.with_live(server, async |_, live| {
            Ok(live
                .tools
                .iter()
                .filter(|t| {
                    let hay = format!("{} {}", t.name, t.description).to_lowercase();
                    words.is_empty() || words.iter().any(|w| hay.contains(w.as_str()))
                })
                .cloned()
                .collect())
        })
        .await
    }

    pub async fn tool_info(&self, server: &str, tool: &str) -> Result<ToolInfo> {
        self.tools(server, None)
            .await?
            .into_iter()
            .find(|t| t.name == tool)
            .ok_or_else(|| anyhow!("{server} has no tool named {tool}; list its tools first."))
    }

    pub async fn call(&self, server: &str, tool: &str, args: Value) -> Result<Value> {
        let tool = tool.to_string();
        self.with_live(server, async move |s, live| {
            self.request(
                s,
                live,
                "tools/call",
                json!({ "name": tool, "arguments": args }),
                CALL_TIMEOUT,
            )
            .await
        })
        .await
    }
}

/// Flattens an MCP `tools/call` result to plain text for the model.
pub fn result_text(r: &Value) -> String {
    let mut out = String::new();
    for c in r["content"].as_array().cloned().unwrap_or_default() {
        match c["type"].as_str() {
            Some("text") => out.push_str(c["text"].as_str().unwrap_or_default()),
            Some(kind) => out.push_str(&format!("[{kind} content]")),
            None => {}
        }
        out.push('\n');
    }
    if out.trim().is_empty()
        && let Some(s) = r.get("structuredContent")
    {
        out = s.to_string();
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERMES: &str = "mcp_servers:\n  Neon:\n    url: https://mcp.neon.tech/mcp\n    headers:\n      Authorization: Bearer abc\n  context7:\n    url: https://mcp.context7.com/mcp\n  headroom:\n    command: /usr/bin/headroom\n    args:\n      - mcp\n      - serve\n  rea:\n    command: node\n    args:\n    - rea\n    env:\n      JAVA_HOME: /usr/lib/jvm\n  off:\n    command: x\n    enabled: false\n_config_version: 56\nplugins:\n  enabled:\n    - a\n";

    #[test]
    fn parses_hermes_mcp_block() {
        let v = parse_yaml(HERMES);
        assert_eq!(v["_config_version"], 56);
        assert_eq!(
            v["mcp_servers"]["headroom"]["args"],
            json!(["mcp", "serve"])
        );
        assert_eq!(v["mcp_servers"]["rea"]["args"], json!(["rea"]));
        assert_eq!(v["plugins"]["enabled"], json!(["a"]));
        let dir = std::env::temp_dir().join(format!("darling-mcp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.yaml"), HERMES).unwrap();
        std::fs::write(
            dir.join("mcp.json"),
            r#"{"mcpServers":{"context7":{"command":"ctx"}}}"#,
        )
        .unwrap();
        let s = load_servers(Some(dir.join("mcp.json")), Some(dir.join("config.yaml")));
        let names: Vec<_> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["context7", "Neon", "headroom", "rea"]);
        assert_eq!(s[0].source, "darling"); // own config wins
        assert!(
            matches!(&s[1].transport, Transport::Http { headers, .. } if headers[0].1 == "Bearer abc")
        );
        assert!(matches!(&s[3].transport, Transport::Stdio { env, .. } if env[0].0 == "JAVA_HOME"));
        // Listing never leaks credentials.
        let m = Mcp::with_servers(s, reqwest::Client::new());
        assert!(!m.describe().to_string().contains("Bearer"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_json_and_sse_bodies() {
        let j = r#"{"jsonrpc":"2.0","id":3,"result":{"ok":1}}"#;
        assert_eq!(response_from_body(j, 3).unwrap()["result"]["ok"], 1);
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"tools\":[]}}\n\n";
        assert!(response_from_body(sse, 7).unwrap()["result"]["tools"].is_array());
        assert!(response_from_body(sse, 8).is_none());
        assert!(result_of(json!({"error":{"message":"bad"}})).is_err());
        assert_eq!(
            result_text(&json!({"content":[{"type":"text","text":"hi"},{"type":"image"}]})),
            "hi\n[image content]"
        );
    }

    /// A real stdio round trip against a tiny shell-script MCP server.
    #[cfg(unix)]
    #[tokio::test]
    async fn stdio_round_trip() {
        let script = r#"while IFS= read -r line; do
id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
case "$line" in
*'"initialize"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{}}}\n' "$id";;
*'"tools/list"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"echo","description":"Echo back","inputSchema":{"type":"object"},"annotations":{"readOnlyHint":true}}]}}\n' "$id";;
*'"tools/call"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"pong"}]}}\n' "$id";;
esac
done"#;
        let server = Server {
            name: "fake".into(),
            transport: Transport::Stdio {
                command: "/bin/sh".into(),
                args: vec!["-c".into(), script.into()],
                env: vec![],
            },
            source: "darling",
        };
        let m = Mcp::with_servers(vec![server], reqwest::Client::new());
        let tools = m.tools("fake", None).await.unwrap();
        assert_eq!(tools[0].name, "echo");
        assert!(tools[0].read_only);
        let r = m.call("fake", "echo", json!({})).await.unwrap();
        assert_eq!(result_text(&r), "pong");
        assert!(m.call("nope", "x", json!({})).await.is_err());
    }
}
