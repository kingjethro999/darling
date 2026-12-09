//! Microsoft Edge "Read Aloud" neural voices over WebSocket: free, keyless, natural.
//!
//! Protocol and the v2 `Sec-MS-GEC` token are ported from rany2/edge-tts 7.4.2 (LGPL/GPL-compatible
//! reimplementation; the algorithm, constants and message framing match `drm.py`, `protocol.py` and
//! `communicate.py`). The token is checked against golden vectors produced by that package.
//! This is an unofficial endpoint: when Microsoft changes it, this engine fails and the chain moves on.

use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest, http::HeaderValue};

const TRUSTED_CLIENT_TOKEN: &str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";
const WSS_URL: &str = "wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1";
const CHROMIUM_FULL_VERSION: &str = "143.0.3650.75";
const CHROMIUM_MAJOR_VERSION: &str = "143";
const WIN_EPOCH: f64 = 11_644_473_600.0;

// ------------------------------------------------------------------ Sec-MS-GEC v2

const SHA256_INITIAL: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];
/// SHA-256 working state after the first 14 rounds of the hidden-prefix block.
const SHA256_STATE: [u32; 8] = [
    0xFD9FBEA2, 0x91243CE7, 0xBE499094, 0xCD2E1E0A, 0x6C006F49, 0x04BD35AB, 0xFEB0A7E4, 0x03EFFBD2,
];
/// Partial message-schedule words 16..30 of the hidden-prefix block.
const SHA256_SCHEDULE: [u32; 14] = [
    0xEB24BF9E, 0x1558691F, 0xA0C09EE2, 0x0CFA32BA, 0xA622EE8C, 0xD1DD9491, 0xC0DD25A0, 0xF9E70AB6,
    0xF0C31573, 0x7058CE4E, 0x7188E606, 0x00E5AB33, 0xD258B060, 0x72766564,
];
const K: [u32; 64] = [
    0x428A2F98, 0x71374491, 0xB5C0FBCF, 0xE9B5DBA5, 0x3956C25B, 0x59F111F1, 0x923F82A4, 0xAB1C5ED5,
    0xD807AA98, 0x12835B01, 0x243185BE, 0x550C7DC3, 0x72BE5D74, 0x80DEB1FE, 0x9BDC06A7, 0xC19BF174,
    0xE49B69C1, 0xEFBE4786, 0x0FC19DC6, 0x240CA1CC, 0x2DE92C6F, 0x4A7484AA, 0x5CB0A9DC, 0x76F988DA,
    0x983E5152, 0xA831C66D, 0xB00327C8, 0xBF597FC7, 0xC6E00BF3, 0xD5A79147, 0x06CA6351, 0x14292967,
    0x27B70A85, 0x2E1B2138, 0x4D2C6DFC, 0x53380D13, 0x650A7354, 0x766A0ABB, 0x81C2C92E, 0x92722C85,
    0xA2BFE8A1, 0xA81A664B, 0xC24B8B70, 0xC76C51A3, 0xD192E819, 0xD6990624, 0xF40E3585, 0x106AA070,
    0x19A4C116, 0x1E376C08, 0x2748774C, 0x34B0BCB5, 0x391C0CB3, 0x4ED8AA4A, 0x5B9CCA4F, 0x682E6FF3,
    0x748F82EE, 0x78A5636F, 0x84C87814, 0x8CC70208, 0x90BEFFFA, 0xA4506CEB, 0xBEF9A3F7, 0xC67178F2,
];
const SHA256_ADJUSTMENT: u32 = 0xC9DC06A7;
const SHA256_SIGMA0_ADJUSTMENT: u32 = 0x059C0B80;
const SHA256_SIGMA1_ADJUSTMENT: u32 = 0x000B92C0;

const CS64_COEFFICIENTS: [(u32, u32); 14] = [
    (0xE82E91B1, 0xB32700D0),
    (0x44DE24C6, 0x88DFF51D),
    (0x3BEB65BC, 0x29514038),
    (0xC89C5933, 0xB328CBDF),
    (0x8D1EC211, 0xD405B4D5),
    (0x314EF5D5, 0x26E55F3C),
    (0xE92491B1, 0x607801C6),
    (0xF0A5B9D5, 0x82B2C1FB),
    (0x06064CF3, 0xFA51A3DA),
    (0xDA79FA60, 0x207CC464),
    (0xBED20560, 0x3C3C74F3),
    (0x89F9C9F8, 0xD2D14B61),
    (0x35FA38C6, 0xBB04A2C1),
    (0xCB49E3C6, 0xC5626167),
];
const CS64_FACTOR: u32 = 0x82893933;
const CS64_ADJUSTMENT0: u32 = 0xF2F90B1A;
const CS64_ADJUSTMENT1: u32 = 0x0B1A0000;

fn sigma0(v: u32) -> u32 {
    v.rotate_right(7) ^ v.rotate_right(18) ^ (v >> 3)
}

fn sigma1(v: u32) -> u32 {
    v.rotate_right(17) ^ v.rotate_right(19) ^ (v >> 10)
}

fn expand_schedule(words: &mut Vec<u32>, first: usize) {
    for i in first..64 {
        let w = sigma1(words[i - 2])
            .wrapping_add(words[i - 7])
            .wrapping_add(sigma0(words[i - 15]))
            .wrapping_add(words[i - 16]);
        words.push(w);
    }
}

/// Standard SHA-256 compression rounds, optionally resuming at `first_round` of a block.
fn rounds(state: [u32; 8], words: &[u32], first_round: usize) -> [u32; 8] {
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for i in first_round..64 {
        let k = if first_round == 14 && i == 14 {
            SHA256_ADJUSTMENT
        } else {
            K[i]
        };
        let t1 = h
            .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
            .wrapping_add(g ^ (e & (f ^ g)))
            .wrapping_add(k)
            .wrapping_add(words[i]);
        let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
            .wrapping_add((a & b) | (c & (a | b)));
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    [a, b, c, d, e, f, g, h]
}

fn add_state(x: [u32; 8], y: [u32; 8]) -> [u32; 8] {
    std::array::from_fn(|i| x[i].wrapping_add(y[i]))
}

/// Midstate after the hidden 57-byte prefix plus the first 7 bytes of `data`.
fn sha256_init(data7: &[u8]) -> [u32; 8] {
    let mut words = vec![0u32; 14];
    words.push(u32::from_be_bytes([0, data7[0], data7[1], data7[2]]));
    words.push(u32::from_be_bytes([data7[3], data7[4], data7[5], data7[6]]));
    for index in 16..30 {
        let mut value = SHA256_SCHEDULE[index - 16];
        if index - 2 >= 14 {
            let s = sigma1(words[index - 2]);
            value = value.wrapping_add(if index == 16 {
                s ^ SHA256_SIGMA1_ADJUSTMENT
            } else {
                s
            });
        }
        if index - 7 >= 14 {
            value = value.wrapping_add(words[index - 7]);
        }
        if index - 15 >= 14 {
            let s = sigma0(words[index - 15]);
            value = value.wrapping_add(if index == 29 {
                s ^ SHA256_SIGMA0_ADJUSTMENT
            } else {
                s
            });
        }
        words.push(value);
    }
    words.push(
        sigma1(words[28])
            .wrapping_add(words[23])
            .wrapping_add(sigma0(words[15]))
            .wrapping_add(words[14])
            .wrapping_add(SHA256_ADJUSTMENT)
            .wrapping_sub(K[14]),
    );
    expand_schedule(&mut words, 31);
    add_state(SHA256_INITIAL, rounds(SHA256_STATE, &words, 14))
}

fn sha256_digest(data: &[u8]) -> [u8; 32] {
    debug_assert!(data.len() >= 7);
    let length = 57 + data.len();
    let mut padded = data[7..].to_vec();
    padded.push(0x80);
    let zeros = (55 - length as i64).rem_euclid(64) as usize;
    padded.extend(std::iter::repeat_n(0u8, zeros));
    padded.extend_from_slice(&((length as u64) * 8).to_be_bytes());
    let mut state = sha256_init(&data[..7]);
    for block in padded.as_chunks::<64>().0 {
        let mut words: Vec<u32> = block
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_be_bytes(*c))
            .collect();
        expand_schedule(&mut words, 16);
        state = add_state(state, rounds(state, &words, 0));
    }
    let mut out = [0u8; 32];
    for (i, w) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
    }
    out
}

fn rol16(v: u32) -> u32 {
    v.rotate_left(16)
}

/// Little-endian 32-bit words of `data`, zero-padded to an even word count.
fn words_le4_even(data: &[u8]) -> Vec<u32> {
    let mut padded = data.to_vec();
    padded.resize(data.len().div_ceil(4) * 4, 0);
    let mut words: Vec<u32> = padded
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    if words.len() % 2 == 1 {
        words.push(0);
    }
    words
}

fn cs64_digest(data: &[u8], digest: &[u8; 32]) -> (u32, u32) {
    let key_a = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) | 1;
    let key_b = u32::from_le_bytes([digest[4], digest[5], digest[6], digest[7]]) | 1;
    let factors = [
        key_a.wrapping_mul(CS64_FACTOR),
        key_b.wrapping_mul(CS64_FACTOR),
    ];
    let mut terms: Vec<u32> = CS64_COEFFICIENTS
        .iter()
        .enumerate()
        .map(|(i, (c, _))| c.wrapping_mul(factors[i % 2]))
        .collect();
    let mut offsets: Vec<u32> = CS64_COEFFICIENTS.iter().map(|(_, o)| *o).collect();
    let mut prefixed = vec![0u8];
    prefixed.extend_from_slice(data);
    for (index, word) in words_le4_even(&prefixed).into_iter().enumerate() {
        let even = index % 2 == 0;
        let mut term = word.wrapping_mul(if even { key_a } else { key_b });
        let mut offset = rol16(word).wrapping_mul(if even { 0xEF0569FB } else { 0xC31713DB });
        if index == 0 {
            term = term.wrapping_add(CS64_ADJUSTMENT0.wrapping_mul(factors[0]));
            offset = offset.wrapping_add(CS64_ADJUSTMENT1);
        }
        terms.push(term);
        offsets.push(offset);
    }
    let (mut swap_acc, mut swap_last, mut state, mut acc) = (0u32, 0u32, 0u32, 0u32);
    for index in (0..terms.len()).step_by(2) {
        let (x, y) = (terms[index], terms[index + 1]);
        let t = rol16(offsets[index].wrapping_add(x));
        let q = t.wrapping_mul(0x76F50F34);
        swap_acc = swap_acc.wrapping_add(rol16(q).wrapping_mul(0xC3EFEA97).wrapping_add(q));
        let t = rol16(offsets[index + 1].wrapping_add(y));
        let q = t.wrapping_mul(0x1881CE3C);
        swap_last = rol16(q).wrapping_mul(0x35BD1EC9).wrapping_add(q);
        swap_acc = swap_acc.wrapping_add(swap_last);

        state = state.wrapping_mul(key_a).wrapping_add(x);
        state = rol16(state).wrapping_mul(0xCF98B111);
        state = rol16(state).wrapping_mul(0x87085B9F);
        state = rol16(state).wrapping_mul(0x12CEB96D);
        state = rol16(state).wrapping_mul(0x257E1D83);
        acc = acc.wrapping_add(state);
        let mut t = state.wrapping_mul(key_b).wrapping_add(y);
        t = rol16(t).wrapping_mul(0xA27416F5);
        t = rol16(t).wrapping_mul(0xD38396FF);
        state = rol16(rol16(t).wrapping_mul(0x7C932B89)).wrapping_mul(0xBFA49F69);
        acc = acc.wrapping_add(state);
    }
    (swap_last ^ state, swap_acc ^ acc)
}

fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// The v2 token for a Unix timestamp: `<16 hex CS64>-<64 hex SHA-256>`.
pub fn sec_ms_gec(unix_seconds: f64) -> String {
    let mut ticks = unix_seconds + WIN_EPOCH;
    ticks -= ticks % 300.0;
    ticks *= 1e9 / 100.0;
    let data = format!("{ticks:.0}{TRUSTED_CLIENT_TOKEN}");
    let digest = sha256_digest(data.as_bytes());
    let (lo, hi) = cs64_digest(data.as_bytes(), &digest);
    let mut cs64 = lo.to_le_bytes().to_vec();
    cs64.extend_from_slice(&hi.to_le_bytes());
    format!("{}-{}", hex_upper(&cs64), hex_upper(&digest))
}

// ------------------------------------------------------------------ synthesis

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom(&mut buf);
    hex_upper(&buf)
}

/// Fills `buf` from the OS RNG; falls back to time-seeded bytes if /dev/urandom is unavailable.
fn getrandom(buf: &mut [u8]) {
    use std::io::Read;
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(buf))
        .is_ok()
    {
        return;
    }
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for b in buf.iter_mut() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *b = (seed >> 64) as u8;
    }
}

/// Characters the service rejects (control characters other than tab/newline/CR).
fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if (c as u32) < 32 && !matches!(c, '\t' | '\n' | '\r') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn js_date() -> String {
    chrono::Utc::now()
        .format("%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)")
        .to_string()
}

/// Splits `data` of a binary frame into (headers, body). The first two bytes are the header length.
fn split_binary(data: &[u8]) -> Option<(&[u8], &[u8])> {
    if data.len() < 2 {
        return None;
    }
    let len = u16::from_be_bytes([data[0], data[1]]) as usize;
    if 2 + len > data.len() {
        return None;
    }
    Some((&data[2..2 + len], &data[2 + len..]))
}

fn header<'a>(headers: &'a [u8], name: &str) -> Option<&'a str> {
    std::str::from_utf8(headers)
        .ok()?
        .split("\r\n")
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            (k.trim_matches(|c: char| !c.is_ascii_graphic()) == name).then(|| v.trim())
        })
}

/// Synthesizes `text` with an Edge neural voice (e.g. `en-US-AvaMultilingualNeural`). Returns MP3.
pub async fn synthesize(text: &str, voice: &str, timeout: Duration) -> Result<Vec<u8>> {
    tokio::time::timeout(timeout, synthesize_inner(text, voice))
        .await
        .context("Edge TTS timed out")?
}

async fn synthesize_inner(text: &str, voice: &str) -> Result<Vec<u8>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
    let url = format!(
        "{WSS_URL}?TrustedClientToken={TRUSTED_CLIENT_TOKEN}&ConnectionId={}&Sec-MS-GEC={}&Sec-MS-GEC-Version=2-{CHROMIUM_FULL_VERSION}",
        random_hex(16).to_lowercase(),
        sec_ms_gec(now),
    );
    let mut req = url.into_client_request()?;
    let ua = format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{CHROMIUM_MAJOR_VERSION}.0.0.0 Safari/537.36 Edg/{CHROMIUM_MAJOR_VERSION}.0.0.0"
    );
    let h = req.headers_mut();
    h.insert("Pragma", HeaderValue::from_static("no-cache"));
    h.insert("Cache-Control", HeaderValue::from_static("no-cache"));
    h.insert(
        "Origin",
        HeaderValue::from_static("chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold"),
    );
    h.insert("User-Agent", HeaderValue::from_str(&ua)?);
    h.insert(
        "Accept-Encoding",
        HeaderValue::from_static("gzip, deflate, br, zstd"),
    );
    h.insert(
        "Accept-Language",
        HeaderValue::from_static("en-US,en;q=0.9"),
    );
    h.insert(
        "Cookie",
        HeaderValue::from_str(&format!("muid={};", random_hex(16)))?,
    );

    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .context("Edge TTS handshake failed")?;
    let config = format!(
        "X-Timestamp:{}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n\
{{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"true\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}\r\n",
        js_date()
    );
    ws.send(Message::Text(config.into())).await?;
    let ssml = format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'><voice name='{voice}'><prosody pitch='+0Hz' rate='+0%' volume='+0%'>{}</prosody></voice></speak>",
        xml_escape(&sanitize(text))
    );
    let request = format!(
        "X-RequestId:{}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{}Z\r\nPath:ssml\r\n\r\n{ssml}",
        random_hex(16).to_lowercase(),
        js_date()
    );
    ws.send(Message::Text(request.into())).await?;

    let mut audio = Vec::with_capacity(32 * 1024);
    let mut ended = false;
    while let Some(msg) = ws.next().await {
        match msg? {
            Message::Text(t) => {
                let head = t.split("\r\n\r\n").next().unwrap_or("");
                if header(head.as_bytes(), "Path") == Some("turn.end") {
                    ended = true;
                    break;
                }
            }
            Message::Binary(b) => {
                let Some((headers, body)) = split_binary(&b) else {
                    bail!("malformed audio frame")
                };
                if header(headers, "Path") == Some("audio") {
                    audio.extend_from_slice(body);
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let _ = ws.close(None).await;
    if !ended || audio.len() < 512 {
        bail!("Edge TTS returned no audio");
    }
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden vectors from rany2/edge-tts 7.4.2 `generate_sec_ms_gec_v2`.
    #[test]
    fn token_matches_reference_implementation() {
        assert_eq!(
            sec_ms_gec(1_700_000_000.0),
            "2CD23A2CA0B2595A-F3C846C370E05F9CC83ACC5F995C5F5D87A4D0F14CE8936A0F902E64099E38A2"
        );
        assert_eq!(
            sec_ms_gec(1_796_515_200.0),
            "DF50052DC716B05A-369E82618095A6A9405C2157F9F5D262C1E5E2EEA4E0D0451A1CC03FE1B9999B"
        );
        assert_eq!(
            sec_ms_gec(1_797_000_123.5),
            "3298E4C826B51F7F-28F0607C4078688F95820B34B8BC8919F9CC126FF56D4A86C3076F6D54CDE289"
        );
    }

    #[test]
    fn token_is_stable_within_a_five_minute_window() {
        assert_eq!(
            sec_ms_gec(1_796_515_200.0),
            sec_ms_gec(1_796_515_200.0 + 299.0)
        );
        assert_ne!(
            sec_ms_gec(1_796_515_200.0),
            sec_ms_gec(1_796_515_200.0 + 300.0)
        );
    }

    #[test]
    fn parses_binary_frames() {
        let mut frame = vec![0u8, 11];
        frame.extend_from_slice(b"Path:audio\n");
        frame.extend_from_slice(b"MP3");
        let (h, body) = split_binary(&frame).unwrap();
        assert_eq!(header(h, "Path"), Some("audio"));
        assert_eq!(body, b"MP3");
        assert!(split_binary(&[0, 50, 1]).is_none());
    }

    #[test]
    fn escapes_ssml_and_strips_controls() {
        assert_eq!(
            xml_escape(&sanitize("a<b> & c\u{000b}")),
            "a&lt;b&gt; &amp; c "
        );
    }
}
