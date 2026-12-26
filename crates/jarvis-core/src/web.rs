//! Keyless web search and page reading, guarded against SSRF.
//!
//! Search follows isair/jarvis' pipeline: an instant answer when one exists, result links
//! from a keyless engine (DuckDuckGo's lite page, else Bing's), then the top three pages
//! fetched in parallel under one wall-clock cap. A page that shares no words with the query
//! is boilerplate (cookie wall, 404, modal) and is dropped. Wikipedia is the last resort.
//!
//! The user's AI tools come first when they have keys: Tavily, Exa, You.com, TinyFish,
//! Firecrawl and Jina for search, in that order (fastest with page text first), and
//! Firecrawl, Jina, TinyFish, You.com and ZenRows to read a page Darling can't read
//! itself (one that needs a browser, or one that blocks plain fetches). Only public
//! addresses are ever handed to them.
//!
//! Every fetch, and every redirect hop, is checked by [`check_url`]: http(s) only, and the
//! host must resolve to public addresses only (isair #1191 was a page fetch that skipped
//! this). The connection is pinned to the address that was checked, so DNS can't swap in a
//! private one between the check and the connect.

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use futures_util::StreamExt;
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::{Duration, Instant},
};

/// Largest response body read, in bytes.
pub const MAX_BYTES: usize = 512 * 1024;
const MAX_REDIRECTS: usize = 3;
/// The parallel page fetch after a search.
const CASCADE: Duration = Duration::from_secs(8);
/// The whole search, every provider included.
const TOTAL: Duration = Duration::from_secs(20);
/// Text of the best page handed to the model.
const EXTRACT_CHARS: usize = 2_500;
/// One `read_page` slice.
pub const PAGE_CHARS: usize = 6_000;
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

// ------------------------------------------------------------------ SSRF guard

/// True for addresses on the public internet; false for loopback, private, link-local,
/// carrier-grade NAT, multicast, documentation, benchmarking and unspecified ranges, and
/// IPv6 forms that wrap any of those.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_v4(v4);
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local fec0::/10
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64 can reach private v4
                || s[0] == 0x2002 // 6to4 wraps any v4
                || (s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0))
            // IPv4-compatible ::a.b.c.d
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT 100.64/10
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF protocol assignments
        || (o[0] == 198 && (18..=19).contains(&o[1])) // benchmarking
        || o[0] >= 240)
}

/// Validates a URL for fetching and returns it with the public address to connect to.
pub async fn check_url(raw: &str) -> Result<(Url, SocketAddr)> {
    let url = Url::parse(raw.trim()).map_err(|_| anyhow!("Invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("Only http and https pages can be read.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("URLs with credentials in them aren't fetched.");
    }
    let host = url
        .host_str()
        .ok_or_else(|| anyhow!("URL has no host."))?
        .trim_matches(['[', ']'])
        .to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
        vec![SocketAddr::new(ip, port)]
    } else {
        if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
            bail!("Local addresses aren't fetched.");
        }
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::net::lookup_host((host.as_str(), port)),
        )
        .await
        .map_err(|_| anyhow!("DNS lookup for {host} timed out."))??
        .collect()
    };
    if addrs.is_empty() {
        bail!("{host} doesn't resolve.");
    }
    // A hostile DNS can answer with a public and a private address; any private one fails.
    if let Some(bad) = addrs.iter().find(|a| !is_public_ip(a.ip())) {
        bail!(
            "{host} points to a private or local address ({}); not fetched.",
            bad.ip()
        );
    }
    Ok((url, addrs[0]))
}

// ------------------------------------------------------------------ fetching

pub struct Fetched {
    pub url: String,
    pub content_type: String,
    pub body: String,
    /// The body hit [`MAX_BYTES`] and was cut.
    pub truncated: bool,
}

/// GET with the SSRF guard on every hop, redirects walked by hand, and a size cap.
pub async fn fetch(raw: &str, timeout: Duration) -> Result<Fetched> {
    let deadline = Instant::now() + timeout;
    let mut current = raw.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (url, addr) = check_url(&current).await?;
        let host = url.host_str().unwrap_or_default().to_string();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .user_agent(UA)
            .connect_timeout(Duration::from_secs(6))
            .build()?;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            bail!("Timed out reading {raw}.");
        }
        let res = client
            .get(url.clone())
            .header(
                "Accept",
                "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5",
            )
            .header("Accept-Language", "en-US,en;q=0.8")
            .timeout(left)
            .send()
            .await?;
        if res.status().is_redirection() {
            let loc = res
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow!("Redirect without a location."))?;
            current = url.join(loc)?.to_string();
            continue;
        }
        let status = res.status();
        let content_type = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        if !status.is_success() {
            bail!("{} answered HTTP {}", host, status.as_u16());
        }
        if !(content_type.is_empty()
            || content_type.contains("text/")
            || content_type.contains("html")
            || content_type.contains("json")
            || content_type.contains("xml"))
        {
            bail!("That link is a file ({content_type}), not a page to read.");
        }
        let mut stream = res.bytes_stream();
        let mut buf: Vec<u8> = vec![];
        let mut truncated = false;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            let room = MAX_BYTES - buf.len();
            if chunk.len() >= room {
                buf.extend_from_slice(&chunk[..room]);
                truncated = true;
                break;
            }
            buf.extend_from_slice(&chunk);
        }
        return Ok(Fetched {
            url: url.to_string(),
            content_type,
            body: String::from_utf8_lossy(&buf).into_owned(),
            truncated,
        });
    }
    bail!("Too many redirects.")
}

// ------------------------------------------------------------------ HTML to text

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[..rest.len().min(12)].find(';');
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "rsquo" | "lsquo" => Some('\''),
            "rdquo" | "ldquo" => Some('"'),
            e if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16)
                .ok()
                .and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `<title>` of an HTML page.
pub fn title_of(html: &str) -> String {
    let re = regex::Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("regex");
    re.captures(html)
        .map(|c| {
            decode_entities(c[1].trim())
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

/// Readable Markdown text from HTML (OpenCode's `html-markdown.ts`): strips scripts,
/// styles, comments and page chrome, preserves fenced `<pre>` code blocks verbatim, and
/// maps headings, safe `http(s)` links, inline code, lists, blockquotes and tables.
pub fn html_to_text(html: &str) -> String {
    use std::sync::LazyLock;
    static DROP: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<(script|style|noscript|svg|template|head|nav|footer|header|form|iframe|aside)\b[^>]*>.*?</(script|style|noscript|svg|template|head|nav|footer|header|form|iframe|aside)\s*>|<!--.*?-->",
        )
        .expect("drop regex")
    });
    static PRE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<pre\b[^>]*>(?:\s*<code\b[^>]*>)?(.*?)(?:</code>\s*)?</pre>")
            .expect("pre regex")
    });
    static HEADING: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<h([1-6])\b[^>]*>(.*?)</h[1-6]\s*>").expect("heading regex")
    });
    static LINK: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?is)<a\b[^>]*\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))[^>]*>(.*?)</a>"#,
        )
        .expect("link regex")
    });
    static INLINE_CODE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<code\b[^>]*>(.*?)</code>").expect("inline code regex")
    });
    static TABLE_ROW: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").expect("tr regex"));
    static TABLE_CELL: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?is)<t[hd]\b[^>]*>(.*?)</t[hd]\s*>").expect("td regex")
    });
    static LI_OPEN: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)<li\b[^>]*>").expect("li regex"));
    static BQ_OPEN: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)<blockquote\b[^>]*>").expect("bq regex"));
    static BLOCKS: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)</?(p|div|br|li|ul|ol|h[1-6]|tr|table|section|article|blockquote|pre|dt|dd)\b[^>]*>",
        )
        .expect("blocks regex")
    });
    static TAGS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?s)<[^>]*>").expect("tags regex"));

    let t = DROP.replace_all(html, " ").into_owned();

    // Extract `<pre>` blocks before any whitespace folding so indentation survives verbatim.
    let mut code_blocks: Vec<String> = Vec::new();
    let t = PRE
        .replace_all(&t, |c: &regex::Captures| {
            let inner = TAGS.replace_all(&c[1], "");
            let decoded = decode_entities(&inner);
            let trimmed = decoded.trim_matches('\n');
            let idx = code_blocks.len();
            code_blocks.push(format!("```\n{trimmed}\n```"));
            format!("\n__DARLING_CODE_BLOCK_{idx}__\n")
        })
        .into_owned();

    let t = HEADING
        .replace_all(&t, |c: &regex::Captures| {
            let level = c[1].parse::<usize>().unwrap_or(1).clamp(1, 6);
            let inner = TAGS.replace_all(&c[2], " ");
            let text = decode_entities(&inner)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if text.is_empty() {
                "\n".to_string()
            } else {
                format!("\n{} {text}\n", "#".repeat(level))
            }
        })
        .into_owned();

    let t = INLINE_CODE
        .replace_all(&t, |c: &regex::Captures| {
            let inner = TAGS.replace_all(&c[1], "");
            let text = decode_entities(&inner)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if text.is_empty() {
                String::new()
            } else {
                format!("`{text}`")
            }
        })
        .into_owned();

    let t = LINK
        .replace_all(&t, |c: &regex::Captures| {
            let raw_url = c
                .get(1)
                .or_else(|| c.get(2))
                .or_else(|| c.get(3))
                .map(|m| m.as_str().trim())
                .unwrap_or("");
            let inner = TAGS.replace_all(&c[4], " ");
            let label = decode_entities(&inner)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let url = decode_entities(raw_url);
            let lower = url.to_ascii_lowercase();
            let safe = lower.starts_with("https://") || lower.starts_with("http://");
            if !safe || label.is_empty() || label == url {
                label
            } else {
                format!("[{label}]({url})")
            }
        })
        .into_owned();

    let t = TABLE_ROW
        .replace_all(&t, |c: &regex::Captures| {
            let cells: Vec<String> = TABLE_CELL
                .captures_iter(&c[1])
                .map(|m| {
                    let inner = TAGS.replace_all(&m[1], " ");
                    decode_entities(&inner)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            if cells.is_empty() {
                "\n".to_string()
            } else {
                format!("\n| {} |\n", cells.join(" | "))
            }
        })
        .into_owned();

    let t = LI_OPEN.replace_all(&t, "\n- ").into_owned();
    let t = BQ_OPEN.replace_all(&t, "\n> ").into_owned();
    let t = BLOCKS.replace_all(&t, "\n");
    let t = TAGS.replace_all(&t, " ");
    let t = decode_entities(&t);

    let mut out = String::new();
    let mut blank = false;
    for line in t.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("__DARLING_CODE_BLOCK_")
            && let Some(idx_str) = rest.strip_suffix("__")
            && let Ok(idx) = idx_str.parse::<usize>()
            && let Some(block) = code_blocks.get(idx)
        {
            if !out.is_empty() && !blank {
                out.push('\n');
            }
            out.push_str(block);
            out.push('\n');
            blank = false;
            continue;
        }
        let line = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            if !blank && !out.is_empty() {
                out.push('\n');
            }
            blank = true;
            continue;
        }
        blank = false;
        out.push_str(&line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Page text for the model: HTML converted, anything else as is.
pub fn readable(f: &Fetched) -> (String, String) {
    if f.content_type.contains("html") || f.body.trim_start().starts_with('<') {
        (title_of(&f.body), html_to_text(&f.body))
    } else {
        (String::new(), f.body.trim().to_string())
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

// ------------------------------------------------------------------ search

/// Words of three or more letters, lower-cased (any script).
fn content_words(s: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "what", "who", "how", "when", "where", "why", "with", "about", "from",
        "this", "that", "are", "was", "is", "does", "did", "can", "you", "your", "latest", "today",
        "news", "tell", "please",
    ];
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !STOP.contains(w))
        .map(str::to_string)
        .collect()
}

/// An extract that shares no content word with the query is boilerplate.
pub fn relevant(query: &str, text: &str) -> bool {
    let words = content_words(query);
    if words.is_empty() {
        return !text.trim().is_empty();
    }
    let hay = text.to_lowercase();
    words.iter().any(|w| hay.contains(w.as_str()))
}

/// DuckDuckGo served its bot challenge instead of results.
pub fn ddg_blocked(status: u16, body: &str) -> bool {
    matches!(status, 202 | 400 | 429)
        || body.contains("anomaly-modal")
        || body.contains("anomaly.js")
}

/// Result links from DuckDuckGo's lite or HTML page, redirectors unwrapped.
pub fn parse_ddg(html: &str) -> Vec<(String, String)> {
    let re = regex::Regex::new(
        r#"(?is)<a\b[^>]*class=['"][^'"]*(?:result-link|result__a)[^'"]*['"][^>]*>(.*?)</a>"#,
    )
    .expect("regex");
    let href = regex::Regex::new(r#"(?i)href=['"]([^'"]+)['"]"#).expect("regex");
    let tags = regex::Regex::new(r"(?s)<[^>]*>").expect("regex");
    let mut out = vec![];
    for c in re.captures_iter(html) {
        let whole = c.get(0).map(|m| m.as_str()).unwrap_or("");
        let Some(h) = href.captures(whole).map(|h| decode_entities(&h[1])) else {
            continue;
        };
        let url = unwrap_ddg(&h);
        let title = decode_entities(tags.replace_all(&c[1], "").trim());
        if url.starts_with("http") && !title.is_empty() && !out.iter().any(|(_, u)| *u == url) {
            out.push((title, url));
        }
        if out.len() == 5 {
            break;
        }
    }
    out
}

fn unwrap_ddg(h: &str) -> String {
    let full = if h.starts_with("//") {
        format!("https:{h}")
    } else {
        h.to_string()
    };
    if let Ok(u) = Url::parse(&full)
        && u.host_str().is_some_and(|x| x.ends_with("duckduckgo.com"))
        && u.path().starts_with("/l/")
        && let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "uddg")
    {
        return v.into_owned();
    }
    full
}

/// Result links from Bing's results page (`<h2><a href=…>`), its click-tracking redirect
/// decoded (`u=a1` + base64url of the target).
pub fn parse_bing(html: &str) -> Vec<(String, String)> {
    let re = regex::Regex::new(r#"(?is)<h2[^>]*>\s*<a\b[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#)
        .expect("regex");
    let tags = regex::Regex::new(r"(?s)<[^>]*>").expect("regex");
    let mut out = vec![];
    for c in re.captures_iter(html) {
        let href = decode_entities(&c[1]);
        let url = unwrap_bing(&href);
        let title = decode_entities(tags.replace_all(&c[2], "").trim());
        if url.starts_with("http")
            && !url.contains("bing.com/")
            && !title.is_empty()
            && !out.iter().any(|(_, u)| *u == url)
        {
            out.push((title, url));
        }
        if out.len() == 5 {
            break;
        }
    }
    out
}

fn unwrap_bing(h: &str) -> String {
    if let Ok(u) = Url::parse(h)
        && u.host_str().is_some_and(|x| x.ends_with("bing.com"))
        && let Some((_, v)) = u.query_pairs().find(|(k, _)| k == "u")
        && let Some(b64) = v.strip_prefix("a1")
        && let Ok(bytes) =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(b64.trim_end_matches('='))
        && let Ok(s) = String::from_utf8(bytes)
    {
        return s;
    }
    h.to_string()
}

async fn get_text(http: &reqwest::Client, url: &str, secs: u64) -> Result<(u16, String)> {
    let r = http
        .get(url)
        .header("User-Agent", UA)
        .header("Accept-Language", "en-US,en;q=0.9")
        .timeout(Duration::from_secs(secs))
        .send()
        .await?;
    let status = r.status().as_u16();
    let body = r.text().await?;
    Ok((status, body.chars().take(MAX_BYTES).collect()))
}

/// DuckDuckGo's instant answer (abstract, answer or definition), if any.
async fn instant_answer(http: &reqwest::Client, query: &str) -> Option<(String, String)> {
    let mut u = Url::parse("https://api.duckduckgo.com/").ok()?;
    u.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("format", "json")
        .append_pair("no_html", "1")
        .append_pair("skip_disambig", "1");
    let (_, body) = get_text(http, u.as_str(), 6).await.ok()?;
    let v: Value = serde_json::from_str(&body).ok()?;
    for (k, src) in [
        ("Answer", ""),
        ("AbstractText", "AbstractURL"),
        ("Definition", "DefinitionURL"),
    ] {
        if let Some(t) = v[k].as_str().filter(|t| !t.trim().is_empty()) {
            return Some((t.to_string(), v[src].as_str().unwrap_or("").to_string()));
        }
    }
    None
}

async fn links(http: &reqwest::Client, query: &str) -> (Vec<(String, String)>, &'static str, bool) {
    let mut blocked = false;
    let mut u = Url::parse("https://lite.duckduckgo.com/lite/").expect("url");
    u.query_pairs_mut().append_pair("q", query);
    if let Ok((status, body)) = get_text(http, u.as_str(), 8).await {
        if ddg_blocked(status, &body) {
            blocked = true;
        } else {
            let l = parse_ddg(&body);
            if !l.is_empty() {
                return (l, "duckduckgo", false);
            }
        }
    }
    let mut u = Url::parse("https://www.bing.com/search").expect("url");
    u.query_pairs_mut().append_pair("q", query);
    if let Ok((status, body)) = get_text(http, u.as_str(), 8).await
        && status == 200
    {
        let l = parse_bing(&body);
        if !l.is_empty() {
            return (l, "bing", false);
        }
    }
    (vec![], "", blocked)
}

/// Fetches the top results in parallel and keeps the best-ranked relevant extract.
async fn cascade(query: &str, results: &[(String, String)]) -> Option<(String, String)> {
    let top: Vec<String> = results.iter().take(3).map(|(_, u)| u.clone()).collect();
    let fetches = top.iter().map(|u| async move {
        let f = fetch(u, CASCADE).await.ok()?;
        let (_, text) = readable(&f);
        relevant(query, &text).then_some((f.url, text))
    });
    let got = tokio::time::timeout(CASCADE, futures_util::future::join_all(fetches))
        .await
        .ok()?;
    got.into_iter().flatten().next()
}

async fn wikipedia(http: &reqwest::Client, query: &str) -> Option<(String, String)> {
    let mut u = Url::parse("https://en.wikipedia.org/w/api.php").ok()?;
    u.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("list", "search")
        .append_pair("srsearch", query)
        .append_pair("srlimit", "1")
        .append_pair("format", "json");
    let (_, body) = get_text(http, u.as_str(), 6).await.ok()?;
    let v: Value = serde_json::from_str(&body).ok()?;
    let title = v.pointer("/query/search/0/title")?.as_str()?.to_string();
    let mut s = Url::parse("https://en.wikipedia.org/api/rest_v1/page/summary/").ok()?;
    s.path_segments_mut().ok()?.push(&title);
    let (_, body) = get_text(http, s.as_str(), 6).await.ok()?;
    let v: Value = serde_json::from_str(&body).ok()?;
    let extract = v["extract"].as_str()?.to_string();
    let url = v
        .pointer("/content_urls/desktop/page")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (!extract.is_empty()).then_some((extract, url))
}

/// The user's AI tool keys for search and page reading. Each is optional.
#[derive(Clone, Default)]
pub struct WebKeys {
    pub tavily: Option<String>,
    pub exa: Option<String>,
    pub you: Option<String>,
    pub tinyfish: Option<String>,
    pub firecrawl: Option<String>,
    pub jina: Option<String>,
    pub zenrows: Option<String>,
}

impl std::fmt::Debug for WebKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebKeys(")?;
        f.write_str(&self.names().join(", "))?;
        f.write_str(")")
    }
}

impl WebKeys {
    pub fn from_vars(get: &dyn Fn(&str) -> Option<String>) -> WebKeys {
        WebKeys {
            tavily: get("TAVILY_API_KEY"),
            exa: get("EXA_API_KEY"),
            you: get("YOU_API_KEY"),
            tinyfish: get("TINYFISH_API_KEY"),
            firecrawl: get("FIRECRAWL_API_KEY"),
            jina: get("JINA_API_KEY"),
            zenrows: get("ZENROWS_API_KEY"),
        }
    }

    /// The services with a key, in search order.
    pub fn names(&self) -> Vec<&'static str> {
        [
            ("tavily", &self.tavily),
            ("exa", &self.exa),
            ("you.com", &self.you),
            ("tinyfish", &self.tinyfish),
            ("firecrawl", &self.firecrawl),
            ("jina", &self.jina),
            ("zenrows", &self.zenrows),
        ]
        .into_iter()
        .filter(|(_, k)| k.is_some())
        .map(|(n, _)| n)
        .collect()
    }
}

/// Sends a request and returns its JSON body, or None on any failure (the next service
/// is tried).
async fn json_of(req: reqwest::RequestBuilder, secs: u64) -> Option<Value> {
    let r = req
        .timeout(Duration::from_secs(secs))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    r.json().await.ok()
}

/// A search result in Darling's shape: title, url and a short snippet.
fn hit(title: &Value, url: &Value, snippet: &str) -> Value {
    json!({ "title": title, "url": url, "snippet": clip(snippet.trim(), 500) })
}

/// The search answer: results, plus the first result's page text when the service sent it.
fn found(source: &str, results: Vec<Value>, page: Option<(&Value, &str)>) -> Option<Value> {
    if results.is_empty() {
        return None;
    }
    let mut out = json!({ "ok": true, "source": source, "results": results });
    if let Some((url, text)) = page.filter(|(_, t)| !t.trim().is_empty()) {
        out["content"] = json!({ "url": url, "text": clip(text.trim(), EXTRACT_CHARS) });
    }
    Some(out)
}

async fn tavily(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let v = json_of(
        http.post("https://api.tavily.com/search")
            .bearer_auth(key)
            .json(&json!({ "query": query, "max_results": 5, "include_answer": true, "search_depth": "basic" })),
        20,
    )
    .await?;
    let mut out = parse_tavily(&v)?;
    if v["answer"].as_str().is_some_and(|a| !a.is_empty()) {
        out["answer"] = v["answer"].clone();
    }
    Some(out)
}

pub fn parse_tavily(v: &Value) -> Option<Value> {
    let results = v["results"].as_array()?;
    found(
        "tavily",
        results
            .iter()
            .map(|r| hit(&r["title"], &r["url"], r["content"].as_str().unwrap_or("")))
            .collect(),
        None,
    )
}

async fn exa(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let v = json_of(
        http.post("https://api.exa.ai/search")
            .header("x-api-key", key)
            .json(&json!({ "query": query, "numResults": 5, "contents": { "text": { "maxCharacters": EXTRACT_CHARS } } })),
        20,
    )
    .await?;
    parse_exa(&v)
}

pub fn parse_exa(v: &Value) -> Option<Value> {
    let results = v["results"].as_array()?;
    let text = |r: &Value| r["text"].as_str().unwrap_or("").to_string();
    found(
        "exa",
        results
            .iter()
            .map(|r| hit(&r["title"], &r["url"], &text(r)))
            .collect(),
        results
            .first()
            .map(|r| (&r["url"], r["text"].as_str().unwrap_or(""))),
    )
}

async fn you(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let v = json_of(
        http.post("https://ydc-index.io/v1/search")
            .header("X-API-Key", key)
            .json(&json!({ "query": query, "count": 5 })),
        15,
    )
    .await?;
    parse_you(&v)
}

pub fn parse_you(v: &Value) -> Option<Value> {
    let web = v.pointer("/results/web")?.as_array()?;
    let text = |r: &Value| -> String {
        let snips: Vec<&str> = r["snippets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if snips.is_empty() {
            r["description"].as_str().unwrap_or("").to_string()
        } else {
            snips.join(" ")
        }
    };
    let first = web.first().map(text);
    found(
        "you.com",
        web.iter()
            .map(|r| hit(&r["title"], &r["url"], &text(r)))
            .collect(),
        web.first()
            .zip(first.as_deref())
            .map(|(r, t)| (&r["url"], t)),
    )
}

async fn tinyfish(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let mut u = Url::parse("https://api.search.tinyfish.ai").ok()?;
    u.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("language", "en");
    let v = json_of(http.get(u).header("X-API-Key", key), 12).await?;
    parse_tinyfish(&v)
}

pub fn parse_tinyfish(v: &Value) -> Option<Value> {
    let results = v["results"].as_array()?;
    found(
        "tinyfish",
        results
            .iter()
            .take(5)
            .map(|r| hit(&r["title"], &r["url"], r["snippet"].as_str().unwrap_or("")))
            .collect(),
        None,
    )
}

async fn firecrawl(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let v = json_of(
        http.post("https://api.firecrawl.dev/v2/search")
            .bearer_auth(key)
            .json(&json!({
                "query": query,
                "limit": 3,
                "scrapeOptions": { "formats": ["markdown"], "onlyMainContent": true }
            })),
        25,
    )
    .await?;
    parse_firecrawl(&v)
}

pub fn parse_firecrawl(v: &Value) -> Option<Value> {
    let web = v.pointer("/data/web")?.as_array()?;
    let text = |r: &Value| {
        r["markdown"]
            .as_str()
            .or(r["description"].as_str())
            .unwrap_or("")
            .to_string()
    };
    let page = web
        .iter()
        .find(|r| r["markdown"].as_str().is_some_and(|m| !m.trim().is_empty()));
    found(
        "firecrawl",
        web.iter()
            .map(|r| hit(&r["title"], &r["url"], &text(r)))
            .collect(),
        page.map(|r| (&r["url"], r["markdown"].as_str().unwrap_or(""))),
    )
}

async fn jina(http: &reqwest::Client, key: &str, query: &str) -> Option<Value> {
    let mut u = Url::parse("https://s.jina.ai/").ok()?;
    u.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("count", "5");
    // Without this Jina reads every result in full first, which takes over 20 s.
    let v = json_of(
        http.get(u)
            .bearer_auth(key)
            .header("Accept", "application/json")
            .header("X-Respond-With", "no-content"),
        12,
    )
    .await?;
    parse_jina(&v)
}

pub fn parse_jina(v: &Value) -> Option<Value> {
    let data = v["data"].as_array()?;
    let text = |r: &Value| {
        r["content"]
            .as_str()
            .filter(|c| !c.trim().is_empty())
            .or(r["description"].as_str())
            .unwrap_or("")
            .to_string()
    };
    found(
        "jina",
        data.iter()
            .map(|r| hit(&r["title"], &r["url"], &text(r)))
            .collect(),
        data.first()
            .map(|r| (&r["url"], r["content"].as_str().unwrap_or(""))),
    )
}

/// Searches with the user's AI tools in order; None when none has a key or all failed.
async fn keyed_search(http: &reqwest::Client, keys: &WebKeys, query: &str) -> Option<Value> {
    if let Some(k) = &keys.tavily
        && let Some(v) = tavily(http, k, query).await
    {
        return Some(v);
    }
    if let Some(k) = &keys.exa
        && let Some(v) = exa(http, k, query).await
    {
        return Some(v);
    }
    if let Some(k) = &keys.you
        && let Some(v) = you(http, k, query).await
    {
        return Some(v);
    }
    if let Some(k) = &keys.tinyfish
        && let Some(v) = tinyfish(http, k, query).await
    {
        return Some(v);
    }
    if let Some(k) = &keys.firecrawl
        && let Some(v) = firecrawl(http, k, query).await
    {
        return Some(v);
    }
    if let Some(k) = &keys.jina
        && let Some(v) = jina(http, k, query).await
    {
        return Some(v);
    }
    None
}

// ------------------------------------------------------------------ page readers

/// A page read by one of the user's AI tools: (source, final url, title, text).
type Read = (&'static str, String, String, String);

async fn read_firecrawl(http: &reqwest::Client, key: &str, url: &str) -> Option<Read> {
    let v = json_of(
        http.post("https://api.firecrawl.dev/v2/scrape")
            .bearer_auth(key)
            .json(&json!({ "url": url, "formats": ["markdown"], "onlyMainContent": true })),
        45,
    )
    .await?;
    let d = &v["data"];
    Some((
        "firecrawl",
        d.pointer("/metadata/sourceURL")
            .and_then(Value::as_str)
            .unwrap_or(url)
            .to_string(),
        d.pointer("/metadata/title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        d["markdown"].as_str()?.to_string(),
    ))
}

async fn read_jina(http: &reqwest::Client, key: &str, url: &str) -> Option<Read> {
    let v = json_of(
        http.get(format!("https://r.jina.ai/{url}"))
            .bearer_auth(key)
            .header("Accept", "application/json"),
        40,
    )
    .await?;
    let d = &v["data"];
    Some((
        "jina",
        d["url"].as_str().unwrap_or(url).to_string(),
        d["title"].as_str().unwrap_or("").to_string(),
        d["content"].as_str()?.to_string(),
    ))
}

async fn read_tinyfish(http: &reqwest::Client, key: &str, url: &str) -> Option<Read> {
    let v = json_of(
        http.post("https://api.fetch.tinyfish.ai")
            .header("X-API-Key", key)
            .json(&json!({ "urls": [url], "format": "markdown" })),
        45,
    )
    .await?;
    let r = v.pointer("/results/0")?;
    Some((
        "tinyfish",
        r["final_url"].as_str().unwrap_or(url).to_string(),
        r["title"].as_str().unwrap_or("").to_string(),
        r["text"].as_str()?.to_string(),
    ))
}

async fn read_you(http: &reqwest::Client, key: &str, url: &str) -> Option<Read> {
    let v = json_of(
        http.post("https://ydc-index.io/v1/contents")
            .header("X-API-Key", key)
            .json(&json!({ "urls": [url], "formats": ["markdown"] })),
        30,
    )
    .await?;
    let r = v.get(0)?;
    Some((
        "you.com",
        r["url"].as_str().unwrap_or(url).to_string(),
        r["title"].as_str().unwrap_or("").to_string(),
        r["markdown"].as_str()?.to_string(),
    ))
}

fn zenrows_title(md: &str) -> String {
    md.lines()
        .find_map(|l| {
            let t = l.trim();
            t.starts_with('#')
                .then(|| t.trim_start_matches('#').trim())
                .filter(|s| !s.is_empty())
        })
        .map(|s| s.chars().take(160).collect())
        .unwrap_or_default()
}

async fn read_zenrows(http: &reqwest::Client, key: &str, url: &str) -> Option<Read> {
    let endpoint = Url::parse_with_params(
        "https://api.zenrows.com/v1/",
        &[
            ("apikey", key),
            ("url", url),
            ("js_render", "true"),
            ("response_type", "markdown"),
        ],
    )
    .ok()?;
    let r = http
        .get(endpoint)
        .timeout(Duration::from_secs(45))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let text = r.text().await.ok()?;
    if text.trim().is_empty() {
        return None;
    }
    let title = zenrows_title(&text);
    Some(("zenrows", url.to_string(), title, text))
}

/// Reads a public page with the user's AI tools, best reader first.
async fn keyed_read(http: &reqwest::Client, keys: &WebKeys, url: &str) -> Option<Read> {
    let ok = |r: Option<Read>| r.filter(|(_, _, _, t)| !t.trim().is_empty());
    if let Some(k) = &keys.firecrawl
        && let Some(r) = ok(read_firecrawl(http, k, url).await)
    {
        return Some(r);
    }
    if let Some(k) = &keys.jina
        && let Some(r) = ok(read_jina(http, k, url).await)
    {
        return Some(r);
    }
    if let Some(k) = &keys.tinyfish
        && let Some(r) = ok(read_tinyfish(http, k, url).await)
    {
        return Some(r);
    }
    if let Some(k) = &keys.you
        && let Some(r) = ok(read_you(http, k, url).await)
    {
        return Some(r);
    }
    if let Some(k) = &keys.zenrows
        && let Some(r) = ok(read_zenrows(http, k, url).await)
    {
        return Some(r);
    }
    None
}

const NO_CONTENT: &str = "Links only: none of the pages could be read. Tell the user you couldn't read them this time and offer to open or retry one. State NO specific facts about the topic, not even ones you remember; if you do, you have failed.";

/// Searches the web: the user's AI tools first, then keyless engines.
pub async fn search(http: &reqwest::Client, keys: &WebKeys, query: &str) -> Value {
    let query = query.trim();
    if query.is_empty() {
        return json!({ "ok": false, "error": "query is required" });
    }
    if let Some(v) = keyed_search(http, keys, query).await {
        return v;
    }
    let started = Instant::now();
    let (instant, (results, engine, blocked)) =
        tokio::join!(instant_answer(http, query), links(http, query));
    let listed: Vec<Value> = results
        .iter()
        .map(|(t, u)| json!({ "title": t, "url": u }))
        .collect();
    let mut out = json!({ "ok": true, "source": engine, "results": listed });
    if let Some((answer, url)) = &instant {
        out["answer"] = json!(answer);
        out["answer_source"] = json!(url);
    }
    if instant.is_none()
        && !results.is_empty()
        && let Some((url, text)) = cascade(query, &results).await
    {
        out["content"] = json!({ "url": url, "text": clip(&text, EXTRACT_CHARS) });
        return out;
    }
    if instant.is_some() {
        return out;
    }
    if started.elapsed() < TOTAL
        && let Some((extract, url)) = wikipedia(http, query).await
    {
        out["source"] = json!("wikipedia");
        out["content"] = json!({ "url": url, "text": clip(&extract, EXTRACT_CHARS) });
        return out;
    }
    if results.is_empty() {
        let why = if blocked {
            "The search engines blocked the request just now. Tell the user to try again shortly; state no facts about the topic."
        } else {
            "No results found. Say so; state no facts about the topic."
        };
        return json!({ "ok": false, "error": why });
    }
    out["note"] = json!(NO_CONTENT);
    out
}

/// Fewer characters than this and a page probably needs a browser (an app shell) or blocked
/// the plain fetch; an AI reader is tried when the user has one.
const THIN_PAGE: usize = 400;

/// One slice of a page's text, from `offset` characters; `next_offset` when more remains.
/// Fetched directly; a page that fails or comes back nearly empty is read by the user's AI
/// tools instead (public addresses only).
pub async fn read_page(http: &reqwest::Client, keys: &WebKeys, url: &str, offset: usize) -> Value {
    let url = if url.contains("://") {
        url.trim().to_string()
    } else {
        format!("https://{}", url.trim())
    };
    let direct = fetch(&url, Duration::from_secs(15)).await;
    let (mut final_url, mut title, mut text, mut truncated, mut source) = match &direct {
        Ok(f) => {
            let (t, x) = readable(f);
            (f.url.clone(), t, x, f.truncated, "direct")
        }
        Err(_) => (url.clone(), String::new(), String::new(), false, "direct"),
    };
    if text.chars().count() < THIN_PAGE
        && keys_can_read(keys)
        && check_url(&url).await.is_ok()
        && let Some((src, u, t, x)) = keyed_read(http, keys, &url).await
        && x.chars().count() > text.chars().count()
    {
        (final_url, title, text, truncated, source) = (u, t, x, false, src);
    }
    if text.is_empty()
        && let Err(e) = direct
    {
        return json!({ "ok": false, "error": format!("{e:#}") });
    }
    let total = text.chars().count();
    let slice: String = text.chars().skip(offset).take(PAGE_CHARS).collect();
    let next = offset + PAGE_CHARS;
    let mut out = json!({
        "ok": true,
        "url": final_url,
        "title": title,
        "text": slice,
        "chars": total,
        "next_offset": (next < total).then_some(next),
        "truncated": truncated,
    });
    if source != "direct" {
        out["source"] = json!(source);
    }
    out
}

fn keys_can_read(k: &WebKeys) -> bool {
    k.firecrawl.is_some()
        || k.jina.is_some()
        || k.tinyfish.is_some()
        || k.you.is_some()
        || k.zenrows.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_special_addresses_are_rejected() {
        for bad in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.5",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
        ] {
            assert!(
                !is_public_ip(bad.parse().unwrap()),
                "{bad} should be private"
            );
        }
        for good in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(
                is_public_ip(good.parse().unwrap()),
                "{good} should be public"
            );
        }
    }

    #[tokio::test]
    async fn urls_are_checked_before_any_request() {
        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/x",
            "javascript:alert(1)",
            "http://127.0.0.1:8080/admin",
            "http://[::1]/",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost:3000/",
            "http://user:pw@example.com/",
        ] {
            assert!(check_url(bad).await.is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn html_becomes_readable_text() {
        let html = "<html><head><title>Rust &amp; Tokio</title><style>x{}</style></head><body><nav>Menu</nav><h1>Tokio 2.0</h1><p>Released&nbsp;today.<script>evil()</script></p><p>It&#39;s fast &#x2014; really.</p><footer>Cookies</footer></body></html>";
        assert_eq!(title_of(html), "Rust & Tokio");
        let t = html_to_text(html);
        assert!(
            t.contains("Tokio 2.0")
                && t.contains("Released today.")
                && t.contains("It's fast — really.")
        );
        assert!(
            !t.contains("evil")
                && !t.contains("Menu")
                && !t.contains("Cookies")
                && !t.contains("x{}")
        );
    }

    #[test]
    fn html_preserves_markdown_structure_and_drops_unsafe_links() {
        let html = concat!(
            "<h2>Install</h2>",
            "<p>Use <code>cargo test</code> and see ",
            "<a href=\"https://example.com/docs\">Docs</a>, ",
            "<a href=\"javascript:alert(1)\">Bad</a>, ",
            "<a href=\"#top\">Top</a>.</p>",
            "<ul><li>First</li><li>Second</li></ul>",
            "<blockquote>Quoted note</blockquote>",
            "<pre><code>fn main() {\n    println!(\"hi\");\n}</code></pre>",
            "<table><tr><th>Name</th><th>Role</th></tr><tr><td>Groq</td><td>Fast</td></tr></table>"
        );
        let md = html_to_text(html);
        assert!(md.contains("## Install"), "{md}");
        assert!(md.contains("`cargo test`"), "{md}");
        assert!(md.contains("[Docs](https://example.com/docs)"), "{md}");
        assert!(md.contains("Bad") && !md.contains("javascript:"), "{md}");
        assert!(md.contains("Top") && !md.contains("(#top)"), "{md}");
        assert!(md.contains("- First") && md.contains("- Second"), "{md}");
        assert!(md.contains("> Quoted note"), "{md}");
        assert!(
            md.contains("```\nfn main() {\n    println!(\"hi\");\n}\n```"),
            "{md}"
        );
        assert!(
            md.contains("| Name | Role |") && md.contains("| Groq | Fast |"),
            "{md}"
        );
    }

    #[test]
    fn boilerplate_without_query_words_is_not_relevant() {
        assert!(relevant(
            "tokio release date",
            "Tokio 2.0 was released in May"
        ));
        assert!(!relevant(
            "tokio release date",
            "Accept all cookies to continue"
        ));
    }

    #[test]
    fn parses_ddg_and_unwraps_redirects() {
        let html = r#"<a rel="nofollow" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Ftokio.rs%2Fblog%3Fa%3D1&amp;rut=x" class='result-link'>Tokio <b>blog</b></a>
<a class="result-link" href="https://docs.rs/tokio">docs.rs</a>"#;
        let r = parse_ddg(html);
        assert_eq!(
            r[0],
            ("Tokio blog".into(), "https://tokio.rs/blog?a=1".into())
        );
        assert_eq!(r[1].1, "https://docs.rs/tokio");
        assert!(ddg_blocked(202, "") && ddg_blocked(200, "<div class=\"anomaly-modal\">"));
        assert!(!ddg_blocked(200, "<html>results</html>"));
    }

    #[test]
    fn parses_bing_and_decodes_its_redirect() {
        let target =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("https://rust-lang.org/");
        let html = format!(
            r#"<li><h2><a target="_blank" href="https://www.bing.com/ck/a?!&amp;&amp;p=abc&amp;u=a1{target}&amp;ntb=1">Rust <strong>Programming</strong> Language</a></h2></li>"#
        );
        assert_eq!(
            parse_bing(&html),
            vec![(
                "Rust Programming Language".into(),
                "https://rust-lang.org/".into()
            )]
        );
    }
}

/// Live checks against the real web: `cargo test -p jarvis-core --lib web::live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    fn ai_tool_results_take_one_shape() {
        let tav = json!({"answer":"x","results":[{"title":"T","url":"https://a","content":"c"}]});
        assert_eq!(parse_tavily(&tav).unwrap()["results"][0]["snippet"], "c");
        let exa = json!({"results":[{"title":"E","url":"https://e","text":"page text"}]});
        let e = parse_exa(&exa).unwrap();
        assert_eq!(e["content"]["text"], "page text");
        let you = json!({"results":{"web":[{"title":"Y","url":"https://y","description":"d","snippets":["s1","s2"]}]}});
        assert_eq!(parse_you(&you).unwrap()["results"][0]["snippet"], "s1 s2");
        let tf =
            json!({"results":[{"title":"F","url":"https://f","snippet":"sn"}],"total_results":1});
        assert_eq!(parse_tinyfish(&tf).unwrap()["source"], "tinyfish");
        let fc = json!({"success":true,"data":{"web":[{"title":"A","url":"https://a","description":"d"},{"title":"B","url":"https://b","markdown":"# B"}]}});
        let f = parse_firecrawl(&fc).unwrap();
        assert_eq!(
            f["content"]["url"], "https://b",
            "the first result with page text"
        );
        assert_eq!(f["results"][0]["snippet"], "d");
        let ji = json!({"code":200,"data":[{"title":"J","url":"https://j","description":"d","content":""}]});
        let j = parse_jina(&ji).unwrap();
        assert_eq!(j["results"][0]["snippet"], "d");
        assert!(j.get("content").is_none(), "empty page text is left out");
        assert!(parse_tavily(&json!({"results":[]})).is_none());
        assert!(parse_you(&json!({"error":"x"})).is_none());
    }

    #[test]
    fn web_keys_never_print() {
        let k = WebKeys {
            exa: Some("exa-secret".into()),
            jina: Some("jina_secret".into()),
            ..WebKeys::default()
        };
        assert_eq!(format!("{k:?}"), "WebKeys(exa, jina)");
    }

    #[test]
    fn zenrows_key_enables_reader_and_extracts_title() {
        let k = WebKeys::from_vars(&|name| {
            (name == "ZENROWS_API_KEY").then(|| "zr_test_key_value".to_string())
        });
        assert!(k.names().contains(&"zenrows"));
        assert!(keys_can_read(&k));
        assert_eq!(zenrows_title("# Hello World\n\nBody"), "Hello World");
        assert_eq!(zenrows_title("Plain text without headings"), "");
    }

    #[tokio::test]
    async fn private_pages_never_reach_a_reader() {
        // A key is set but the address is private: the reader is never asked.
        let keys = WebKeys {
            jina: Some("jina_x".into()),
            ..WebKeys::default()
        };
        let http = reqwest::Client::new();
        let p = read_page(&http, &keys, "http://127.0.0.1:1/", 0).await;
        assert_eq!(p["ok"], false);
    }

    /// `cargo test -p jarvis-core ai_tools_live -- --ignored` with the keys in the
    /// environment: each service on its own, then the reader fallback.
    #[tokio::test]
    #[ignore]
    async fn ai_tools_live() {
        let http = reqwest::Client::new();
        let all = WebKeys::from_vars(&|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
        let q = "rust tokio join_all example";
        for name in all.names() {
            if name == "zenrows" {
                continue;
            }
            let one = WebKeys {
                tavily: all.tavily.clone().filter(|_| name == "tavily"),
                exa: all.exa.clone().filter(|_| name == "exa"),
                you: all.you.clone().filter(|_| name == "you.com"),
                tinyfish: all.tinyfish.clone().filter(|_| name == "tinyfish"),
                firecrawl: all.firecrawl.clone().filter(|_| name == "firecrawl"),
                jina: all.jina.clone().filter(|_| name == "jina"),
                ..WebKeys::default()
            };
            let t = Instant::now();
            let v = keyed_search(&http, &one, q).await;
            let n = v
                .as_ref()
                .and_then(|v| v["results"].as_array().map(Vec::len));
            println!(
                "search {name}: {:?} results in {:?}, page text: {}",
                n,
                t.elapsed(),
                v.as_ref().is_some_and(|v| v.get("content").is_some())
            );
            assert!(n.is_some_and(|n| n > 0), "{name} returned nothing");
        }
        for (name, r) in [
            (
                "firecrawl",
                read_firecrawl(
                    &http,
                    all.firecrawl.as_deref().unwrap_or(""),
                    "https://example.com",
                )
                .await,
            ),
            (
                "jina",
                read_jina(
                    &http,
                    all.jina.as_deref().unwrap_or(""),
                    "https://example.com",
                )
                .await,
            ),
            (
                "tinyfish",
                read_tinyfish(
                    &http,
                    all.tinyfish.as_deref().unwrap_or(""),
                    "https://example.com",
                )
                .await,
            ),
            (
                "you.com",
                read_you(
                    &http,
                    all.you.as_deref().unwrap_or(""),
                    "https://example.com",
                )
                .await,
            ),
        ] {
            println!(
                "read {name}: {:?}",
                r.as_ref()
                    .map(|(_, u, t, x)| (u.clone(), t.clone(), x.len()))
            );
        }
    }

    #[tokio::test]
    #[ignore]
    async fn keyless_search_and_read() {
        let http = reqwest::Client::new();
        let v = search(&http, &WebKeys::default(), "tokio rust async runtime").await;
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        assert_eq!(v["ok"], true);
        assert!(
            v["results"].as_array().is_some_and(|r| !r.is_empty()) || v.get("answer").is_some()
        );
        let none = WebKeys::default();
        let p = read_page(&http, &none, "https://www.rust-lang.org/", 0).await;
        println!("{}", p["title"]);
        assert_eq!(p["ok"], true);
        assert!(read_page(&http, &none, "http://127.0.0.1:1/", 0).await["ok"] == false);
    }
}
