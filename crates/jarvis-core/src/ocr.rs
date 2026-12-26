//! OCR.space integration with an obfuscated built-in free key (overridable via `OCR_API_KEY`).
//!
//! Pairs automatically with text-only AI models when no vision model is available (or fails)
//! during `look_at_screen` and image `read_file`, and falls back cleanly on scanned PDFs
//! without a text layer. Never stores the bundled key in plaintext.

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{
    Client,
    multipart::{Form, Part},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};
use zeroize::Zeroizing;

const ENDPOINT: &str = "https://api.ocr.space/parse/image";
const TIMEOUT: Duration = Duration::from_secs(45);
const FREE_FILE_LIMIT: u64 = 1_024 * 1_024;
const CUSTOM_FILE_LIMIT: u64 = 5 * 1_024 * 1_024;

/// Obfuscated built-in free OCR.space API key (decoded into zeroized memory on demand).
const BUNDLED_OBF: [u8; 20] = [
    9, 110, 105, 30, 101, 81, 86, 144, 99, 77, 218, 157, 99, 206, 155, 147, 149, 219, 148, 133,
];

/// Shown to users when using the built-in free OCR key or hitting its limits.
pub const PRO_UPGRADE_HINT: &str = "You can get a Pro or Premium OCR.space key at https://ocr.space/ocrapi to override the built-in free key and unlock higher limits.";

fn bundled_key() -> Zeroizing<String> {
    let mask = Sha256::digest(b"darling.ocr.space.v1.default");
    let mut raw = Zeroizing::new(Vec::with_capacity(BUNDLED_OBF.len()));
    for (i, &v) in BUNDLED_OBF.iter().enumerate() {
        let shift = ((i * 17 + 41) & 0xFF) as u8;
        raw.push(v.wrapping_sub(shift) ^ mask[i]);
    }
    Zeroizing::new(String::from_utf8(raw.to_vec()).unwrap_or_default())
}

/// True when the user supplied their own `OCR_API_KEY` override.
pub fn is_custom_key(override_key: Option<&str>) -> bool {
    override_key.is_some_and(|k| !k.trim().is_empty())
}

/// Returns the user's `OCR_API_KEY` if non-empty, otherwise decodes the built-in free key.
pub fn resolve_key(override_key: Option<&str>) -> Zeroizing<String> {
    if let Some(k) = override_key.map(str::trim).filter(|k| !k.is_empty()) {
        return Zeroizing::new(k.to_string());
    }
    bundled_key()
}

#[derive(Clone, Debug)]
pub struct OcrOpts {
    /// 2 (default, auto language detection) or 3 (highest accuracy, tables/handwriting).
    pub engine: u8,
    pub overlay: bool,
    pub detect_orientation: bool,
    pub scale: bool,
    pub is_table: bool,
    pub language: Option<String>,
    pub filetype: Option<String>,
    pub searchable_pdf: bool,
}

impl Default for OcrOpts {
    fn default() -> Self {
        Self {
            engine: 2,
            overlay: false,
            detect_orientation: true,
            scale: true,
            is_table: false,
            language: None,
            filetype: None,
            searchable_pdf: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

impl OcrWord {
    pub fn rect(&self) -> [i64; 4] {
        [self.left, self.top, self.width, self.height]
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OcrResult {
    pub text: String,
    pub words: Vec<OcrWord>,
    pub engine: u8,
    pub searchable_pdf_url: Option<String>,
    pub processing_ms: Option<u64>,
    pub custom_key: bool,
}

fn base_form(opts: &OcrOpts) -> Form {
    let engine = match opts.engine {
        1..=3 => opts.engine,
        _ => 2,
    };
    let mut form = Form::new()
        .text("OCREngine", engine.to_string())
        .text("isOverlayRequired", opts.overlay.to_string())
        .text("detectOrientation", opts.detect_orientation.to_string())
        .text("scale", opts.scale.to_string())
        .text("isTable", opts.is_table.to_string());
    if let Some(lang) = opts
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        form = form.text("language", lang.to_string());
    }
    if let Some(ft) = opts
        .filetype
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        form = form.text("filetype", ft.to_ascii_uppercase());
    }
    if opts.searchable_pdf {
        form = form
            .text("isCreateSearchablePdf", "true")
            .text("isSearchablePdfHideTextLayer", "false");
    }
    form
}

async fn send_form(
    http: &Client,
    form: Form,
    override_key: Option<&str>,
    opts: &OcrOpts,
) -> Result<OcrResult> {
    let custom = is_custom_key(override_key);
    let key = resolve_key(override_key);
    let engine = match opts.engine {
        1..=3 => opts.engine,
        _ => 2,
    };
    let resp = http
        .post(ENDPOINT)
        .header("apikey", key.as_str())
        .multipart(form)
        .timeout(TIMEOUT)
        .send()
        .await
        .context("OCR.space request failed")?;
    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .with_context(|| format!("OCR.space returned HTTP {status} with non-JSON body"))?;
    if !status.is_success() {
        let detail = body["ErrorMessage"]
            .as_str()
            .or_else(|| body["ErrorDetails"].as_str())
            .unwrap_or("request failed");
        if custom {
            bail!("OCR.space HTTP {status}: {detail}");
        }
        bail!("OCR.space HTTP {status}: {detail}. {PRO_UPGRADE_HINT}");
    }
    parse_response(&body, engine, custom)
}

/// OCR a base64 data URL (e.g. `data:image/jpeg;base64,...`).
pub async fn parse_base64(
    http: &Client,
    data_url: &str,
    override_key: Option<&str>,
    opts: &OcrOpts,
) -> Result<OcrResult> {
    let form = base_form(opts).text("base64Image", data_url.to_string());
    send_form(http, form, override_key, opts).await
}

fn detect_filetype(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => Some("PDF".into()),
        "png" => Some("PNG".into()),
        "jpg" | "jpeg" => Some("JPG".into()),
        "gif" => Some("GIF".into()),
        "tif" | "tiff" => Some("TIF".into()),
        "bmp" => Some("BMP".into()),
        _ => None,
    }
}

/// OCR a local image or PDF file via multipart upload.
pub async fn parse_file(
    http: &Client,
    path: &Path,
    override_key: Option<&str>,
    opts: &OcrOpts,
) -> Result<OcrResult> {
    let custom = is_custom_key(override_key);
    let md = std::fs::metadata(path).with_context(|| path.display().to_string())?;
    let max_bytes = if custom {
        CUSTOM_FILE_LIMIT
    } else {
        FREE_FILE_LIMIT
    };
    if md.len() > max_bytes {
        let mb = md.len() as f64 / (1024.0 * 1024.0);
        let limit_mb = max_bytes as f64 / (1024.0 * 1024.0);
        if custom {
            bail!(
                "File is {mb:.1} MB, above the {limit_mb:.0} MB OCR.space upload limit for this path."
            );
        }
        bail!(
            "File is {mb:.1} MB, above the {limit_mb:.0} MB free-tier OCR.space limit. {PRO_UPGRADE_HINT}"
        );
    }
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.bin")
        .to_string();
    let mut local_opts = opts.clone();
    if local_opts.filetype.is_none() {
        local_opts.filetype = detect_filetype(path);
    }
    let part = Part::bytes(bytes).file_name(name);
    let form = base_form(&local_opts).part("file", part);
    send_form(http, form, override_key, &local_opts).await
}

/// OCR a remote image or PDF URL.
pub async fn parse_url(
    http: &Client,
    url: &str,
    override_key: Option<&str>,
    opts: &OcrOpts,
) -> Result<OcrResult> {
    let form = base_form(opts).text("url", url.to_string());
    send_form(http, form, override_key, opts).await
}

fn error_message_text(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.trim().to_string();
    }
    if let Some(arr) = v.as_array() {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("; ");
    }
    String::new()
}

fn exit_code(v: &Value) -> i64 {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        .unwrap_or(0)
}

/// Parses an OCR.space JSON response into text and word-level bounding boxes.
pub fn parse_response(v: &Value, engine: u8, custom_key: bool) -> Result<OcrResult> {
    let errored = v["IsErroredOnProcessing"].as_bool().unwrap_or(false);
    let code = exit_code(&v["OCRExitCode"]);
    let msg = error_message_text(&v["ErrorMessage"]);
    let details = error_message_text(&v["ErrorDetails"]);

    if errored || (code != 0 && code != 1 && code != 2) {
        let mut err_text = if !msg.is_empty() {
            msg
        } else if !details.is_empty() {
            details
        } else {
            format!("OCR failed (exit code {code})")
        };
        let lower = err_text.to_lowercase();
        if !custom_key
            && (lower.contains("limit")
                || lower.contains("quota")
                || lower.contains("maximum")
                || lower.contains("too large")
                || lower.contains("e101")
                || lower.contains("e201"))
        {
            err_text.push(' ');
            err_text.push_str(PRO_UPGRADE_HINT);
        }
        return Err(anyhow!("{err_text}"));
    }

    let mut pages = vec![];
    let mut words = vec![];
    if let Some(results) = v["ParsedResults"].as_array() {
        for page in results {
            if let Some(text) = page["ParsedText"].as_str() {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    pages.push(trimmed.to_string());
                }
            }
            if let Some(lines) = page.pointer("/TextOverlay/Lines").and_then(Value::as_array) {
                for line in lines {
                    if let Some(ws) = line["Words"].as_array() {
                        for w in ws {
                            let text = w["WordText"].as_str().unwrap_or("").trim();
                            if text.is_empty() {
                                continue;
                            }
                            let num = |k: &str| w[k].as_f64().unwrap_or(0.0).round() as i64;
                            words.push(OcrWord {
                                text: text.to_string(),
                                left: num("Left"),
                                top: num("Top"),
                                width: num("Width").max(1),
                                height: num("Height").max(1),
                            });
                        }
                    }
                }
            }
        }
    }

    let words = explode_multi_word_tokens(words);
    let searchable_pdf_url = v["SearchablePDFURL"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let processing_ms = v["ProcessingTimeInMilliseconds"]
        .as_u64()
        .or_else(|| v["ProcessingTimeInMilliseconds"].as_str()?.parse().ok());

    Ok(OcrResult {
        text: pages.join("\n\n"),
        words,
        engine,
        searchable_pdf_url,
        processing_ms,
        custom_key,
    })
}

/// Splits multi-word OCR boxes proportionally by character span so individual words inside
/// a grouped box remain individually clickable.
pub fn explode_multi_word_tokens(words: Vec<OcrWord>) -> Vec<OcrWord> {
    let mut out = Vec::with_capacity(words.len());
    for w in words {
        let parts: Vec<(usize, &str)> = {
            let mut v = vec![];
            let mut offset = 0usize;
            for slice in w.text.split_whitespace() {
                if let Some(rel) = w.text[offset..].find(slice) {
                    let byte_start = offset + rel;
                    let char_start = w.text[..byte_start].chars().count();
                    v.push((char_start, slice));
                    offset = byte_start + slice.len();
                }
            }
            v
        };
        if parts.len() <= 1 {
            out.push(w);
            continue;
        }
        let total_chars = w.text.chars().count().max(1) as f64;
        for (char_start, part) in parts {
            let part_chars = part.chars().count().max(1) as f64;
            let left = w.left + ((char_start as f64 / total_chars) * w.width as f64).round() as i64;
            let width = ((part_chars / total_chars) * w.width as f64)
                .round()
                .max(1.0) as i64;
            out.push(OcrWord {
                text: part.to_string(),
                left,
                top: w.top,
                width,
                height: w.height,
            });
        }
    }
    out
}

fn fold_confusable(c: char) -> char {
    match c.to_ascii_lowercase() {
        '0' | 'o' => 'o',
        '1' | 'i' | '|' | 'l' => 'l',
        '5' | 's' => 's',
        '8' | 'b' => 'b',
        '2' | 'z' => 'z',
        other => other,
    }
}

/// Case-insensitive word equality that folds OCR lookalike glyphs (`0↔o`, `1/i/|↔l`,
/// `5↔s`, `8↔b`, `2↔z`) for short UI labels (≤ 4 chars).
pub fn confusable_equal(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let al = a.chars().count();
    let bl = b.chars().count();
    if al != bl || al > 4 || al == 0 {
        return false;
    }
    a.chars()
        .zip(b.chars())
        .all(|(x, y)| fold_confusable(x) == fold_confusable(y))
}

fn clean_token(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphanumeric() && c != '|')
}

/// Finds pixel rectangles `[x, y, w, h]` matching a single word or contiguous phrase.
pub fn find_text_boxes(result: &OcrResult, query: &str) -> Vec<[i64; 4]> {
    let want: Vec<&str> = query
        .split_whitespace()
        .map(clean_token)
        .filter(|s| !s.is_empty())
        .collect();
    if want.is_empty() || result.words.is_empty() {
        return vec![];
    }
    let mut hits = vec![];
    let n = want.len();
    if n > result.words.len() {
        return hits;
    }
    for i in 0..=(result.words.len() - n) {
        let matched = want
            .iter()
            .enumerate()
            .all(|(k, w)| confusable_equal(clean_token(&result.words[i + k].text), w));
        if matched {
            let slice = &result.words[i..i + n];
            let x0 = slice.iter().map(|w| w.left).min().unwrap_or(0);
            let y0 = slice.iter().map(|w| w.top).min().unwrap_or(0);
            let x1 = slice.iter().map(|w| w.left + w.width).max().unwrap_or(x0);
            let y1 = slice.iter().map(|w| w.top + w.height).max().unwrap_or(y0);
            hits.push([x0, y0, (x1 - x0).max(1), (y1 - y0).max(1)]);
        }
    }
    hits
}

/// Formats OCR text and normalized 0–1000 word coordinates for text-only LLMs.
pub fn format_for_llm(result: &OcrResult, img_w: u32, img_h: u32) -> String {
    let mut out = String::new();
    let text = result.text.trim();
    if text.is_empty() {
        out.push_str("Extracted text: (none)\n");
    } else {
        let clipped: String = text.chars().take(6_000).collect();
        out.push_str("Extracted text:\n");
        out.push_str(&clipped);
        out.push('\n');
    }
    if !result.words.is_empty() && img_w > 0 && img_h > 0 {
        out.push_str("\nClickable word positions (centre on 0-1000 grid):\n");
        for w in result.words.iter().take(120) {
            let cx = ((w.left + w.width / 2) as f64 / img_w as f64 * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as i64;
            let cy = ((w.top + w.height / 2) as f64 / img_h as f64 * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as i64;
            out.push_str(&format!("- \"{}\" @ ({cx}, {cy})\n", w.text));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bundled_key_decodes_and_override_wins() {
        let k = bundled_key();
        assert_eq!(k.len(), 20);
        assert!(k.starts_with('K'));
        assert!(k[1..].chars().all(|c| c.is_ascii_digit()));
        assert!(!is_custom_key(None));
        assert!(!is_custom_key(Some("   ")));
        assert!(is_custom_key(Some("my-pro-key")));
        assert_eq!(resolve_key(Some("  my-pro-key ")).as_str(), "my-pro-key");
        assert_eq!(resolve_key(None).as_str(), k.as_str());
    }

    #[test]
    fn parses_text_overlay_and_errors_with_hint() {
        let ok = json!({
            "OCRExitCode": 1,
            "IsErroredOnProcessing": false,
            "ProcessingTimeInMilliseconds": "420",
            "ParsedResults": [{
                "ParsedText": "Total: $42\nPay Now",
                "TextOverlay": {
                    "Lines": [{
                        "Words": [
                            { "WordText": "Pay Now", "Left": 100, "Top": 200, "Width": 70, "Height": 20 },
                            { "WordText": "0k", "Left": 200, "Top": 200, "Width": 20, "Height": 20 }
                        ]
                    }]
                }
            }]
        });
        let r = parse_response(&ok, 2, false).unwrap();
        assert_eq!(r.text, "Total: $42\nPay Now");
        assert_eq!(r.processing_ms, Some(420));
        // Multi-word box split into "Pay" + "Now".
        assert_eq!(r.words.len(), 3);
        assert_eq!(r.words[0].text, "Pay");
        assert_eq!(r.words[1].text, "Now");
        assert_eq!(find_text_boxes(&r, "pay now").len(), 1);
        assert_eq!(find_text_boxes(&r, "OK").len(), 1);

        let err_json = json!({
            "OCRExitCode": 3,
            "IsErroredOnProcessing": true,
            "ErrorMessage": ["Maximum page limit reached (E101)"]
        });
        let err = parse_response(&err_json, 2, false).unwrap_err().to_string();
        assert!(err.contains("ocr.space/ocrapi"));
        let custom_err = parse_response(&err_json, 2, true).unwrap_err().to_string();
        assert!(!custom_err.contains("built-in free key"));
    }

    #[test]
    fn confusable_and_llm_formatting() {
        assert!(confusable_equal("0k", "OK"));
        assert!(confusable_equal("1n", "in"));
        assert!(!confusable_equal("hello", "he11o"), "short labels only");
        let r = OcrResult {
            text: "Sign in".into(),
            words: vec![OcrWord {
                text: "Sign".into(),
                left: 480,
                top: 490,
                width: 40,
                height: 20,
            }],
            engine: 2,
            ..Default::default()
        };
        let formatted = format_for_llm(&r, 1000, 1000);
        assert!(formatted.contains("Sign in"));
        assert!(formatted.contains("\"Sign\" @ (500, 500)"));
    }
}
