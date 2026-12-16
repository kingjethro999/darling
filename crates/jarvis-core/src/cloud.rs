//! The user's own cloud storage on Cloudinary: upload a file (or a URL) and get a link,
//! list what's there, delete. Keys come from `CLOUDINARY_CLOUD_NAME` /
//! `CLOUDINARY_API_KEY` / `CLOUDINARY_SECRET` (or one `CLOUDINARY_URL`,
//! `cloudinary://key:secret@cloud`). The secret signs requests here and is never sent,
//! printed or returned.

use reqwest::Client;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{path::Path, time::Duration};
use zeroize::Zeroizing;

/// Cloudinary's upload endpoint takes up to 100 MB per request.
pub const MAX_UPLOAD_BYTES: u64 = 100 * 1024 * 1024;

pub struct Account {
    pub cloud: String,
    key: String,
    secret: Zeroizing<String>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("cloud", &self.cloud)
            .field("secret", &"<redacted>")
            .finish()
    }
}

impl Account {
    pub fn from_vars(get: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        if let Some(url) = get("CLOUDINARY_URL")
            && let Some(rest) = url.trim().strip_prefix("cloudinary://")
            && let Some((cred, cloud)) = rest.split_once('@')
            && let Some((key, secret)) = cred.split_once(':')
        {
            return Some(Account {
                cloud: cloud.trim_end_matches('/').into(),
                key: key.into(),
                secret: Zeroizing::new(secret.into()),
            });
        }
        Some(Account {
            cloud: get("CLOUDINARY_CLOUD_NAME")?,
            key: get("CLOUDINARY_API_KEY")?,
            secret: Zeroizing::new(
                get("CLOUDINARY_SECRET").or_else(|| get("CLOUDINARY_API_SECRET"))?,
            ),
        })
    }

    fn api(&self, path: &str) -> String {
        format!("https://api.cloudinary.com/v1_1/{}/{path}", self.cloud)
    }
}

/// Cloudinary's request signature: the signed params sorted by name, joined
/// `k=v&k=v`, the secret appended, SHA-1, lower-case hex.
pub fn sign(params: &[(&str, &str)], secret: &str) -> String {
    let mut p: Vec<_> = params.iter().filter(|(_, v)| !v.is_empty()).collect();
    p.sort_by_key(|(k, _)| *k);
    let joined = p
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    Sha1::digest(format!("{joined}{secret}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .to_string()
}

async fn json_of(resp: reqwest::Response) -> Result<Value, String> {
    let status = resp.status();
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("request failed")
            .to_string();
        return Err(format!("Cloudinary: {msg} ({status})"));
    }
    Ok(body)
}

/// Uploads a local file or a public URL; resource type is detected. Verified by
/// fetching the returned link back.
pub async fn upload(
    http: &Client,
    acct: &Account,
    source: &str,
    folder: Option<&str>,
) -> Result<Value, String> {
    let ts = now();
    let folder = folder.unwrap_or("");
    let signature = sign(&[("folder", folder), ("timestamp", &ts)], &acct.secret);
    let mut form = reqwest::multipart::Form::new()
        .text("api_key", acct.key.clone())
        .text("timestamp", ts)
        .text("signature", signature);
    if !folder.is_empty() {
        form = form.text("folder", folder.to_string());
    }
    form = if source.starts_with("https://") || source.starts_with("http://") {
        form.text("file", source.to_string())
    } else {
        let path = Path::new(source);
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "upload".into());
        form.part(
            "file",
            reqwest::multipart::Part::bytes(bytes).file_name(name),
        )
    };
    let resp = http
        .post(acct.api("auto/upload"))
        .multipart(form)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let r = json_of(resp).await?;
    let url = r["secure_url"].as_str().unwrap_or_default().to_string();
    let live = !url.is_empty()
        && http
            .head(&url)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .is_ok_and(|h| h.status().is_success());
    Ok(json!({
        "ok": live,
        "verified": live,
        "url": url,
        "public_id": r["public_id"],
        "resource_type": r["resource_type"],
        "bytes": r["bytes"],
        "note": "Anyone with the link can open it.",
    }))
}

/// The newest files, optionally only those whose name or folder matches `query`.
pub async fn list(
    http: &Client,
    acct: &Account,
    query: Option<&str>,
    max: u32,
) -> Result<Value, String> {
    let mut body =
        json!({ "max_results": max.clamp(1, 50), "sort_by": [{ "created_at": "desc" }] });
    if let Some(q) = query.map(str::trim).filter(|q| !q.is_empty()) {
        // Search syntax: quote the user's words so they can't change the expression.
        let q = q.replace(['"', '\\'], "");
        body["expression"] = json!(format!("filename:\"{q}*\" OR folder:\"{q}*\""));
    }
    let resp = http
        .post(acct.api("resources/search"))
        .basic_auth(&acct.key, Some(acct.secret.as_str()))
        .json(&body)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let r = json_of(resp).await?;
    let files: Vec<Value> = r["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            json!({
                "public_id": f["public_id"],
                "type": f["resource_type"],
                "format": f["format"],
                "bytes": f["bytes"],
                "created": f["created_at"],
                "url": f["secure_url"],
            })
        })
        .collect();
    Ok(json!({ "ok": true, "total": r["total_count"], "files": files }))
}

/// Deletes one file. `ok` only when Cloudinary reports it gone.
pub async fn delete(
    http: &Client,
    acct: &Account,
    public_id: &str,
    resource_type: &str,
) -> Result<Value, String> {
    let kind = match resource_type {
        "video" | "raw" => resource_type,
        _ => "image",
    };
    let ts = now();
    let signature = sign(
        &[("public_id", public_id), ("timestamp", &ts)],
        &acct.secret,
    );
    let resp = http
        .post(acct.api(&format!("{kind}/destroy")))
        .multipart(
            reqwest::multipart::Form::new()
                .text("public_id", public_id.to_string())
                .text("timestamp", ts)
                .text("api_key", acct.key.clone())
                .text("signature", signature),
        )
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let r = json_of(resp).await?;
    let result = r["result"].as_str().unwrap_or("");
    Ok(
        json!({ "ok": result == "ok", "verified": result == "ok", "result": result, "public_id": public_id }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn signature_matches_cloudinary_examples() {
        // Both vectors are from Cloudinary's "Generating authentication signatures" docs.
        assert_eq!(
            sign(&[("timestamp", "1315060510")], "abcd"),
            "a21ad0f63beb4de2e5575204b79ab90bffb02c10"
        );
        assert_eq!(
            sign(
                &[
                    ("timestamp", "1315060510"),
                    ("public_id", "sample_image"),
                    ("eager", "w_400,h_300,c_pad|w_260,h_200,c_crop"),
                ],
                "abcd"
            ),
            "bfd09f95f331f558cbd1320e67aa8d488770583e"
        );
        // An empty folder is left out of the signature, as it is left out of the form.
        assert_eq!(
            sign(&[("folder", ""), ("timestamp", "1315060510")], "abcd"),
            "a21ad0f63beb4de2e5575204b79ab90bffb02c10"
        );
    }

    #[test]
    fn account_from_vars_or_url_and_secret_never_printed() {
        let get =
            |m: HashMap<&'static str, &'static str>| move |k: &str| m.get(k).map(|v| v.to_string());
        let a = Account::from_vars(&get(HashMap::from([
            ("CLOUDINARY_CLOUD_NAME", "demo"),
            ("CLOUDINARY_API_KEY", "123"),
            ("CLOUDINARY_SECRET", "shh-secret"),
        ])))
        .unwrap();
        assert_eq!(
            a.api("auto/upload"),
            "https://api.cloudinary.com/v1_1/demo/auto/upload"
        );
        assert!(!format!("{a:?}").contains("shh"));
        let u = Account::from_vars(&get(HashMap::from([(
            "CLOUDINARY_URL",
            "cloudinary://k:s@mycloud",
        )])))
        .unwrap();
        assert_eq!((u.cloud.as_str(), u.key.as_str()), ("mycloud", "k"));
        assert!(Account::from_vars(&get(HashMap::from([("CLOUDINARY_API_KEY", "1")]))).is_none());
    }
}
