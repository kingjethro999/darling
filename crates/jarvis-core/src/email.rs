//! Sending email from the user's own account over SMTP. Gmail by default
//! (`GMAIL_USER` + `GMAIL_APP_PASSWORD`, a Google app password), or any server through
//! `SMTP_HOST` / `SMTP_USER` / `SMTP_PASSWORD`. The password stays in memory, is
//! zeroized on drop, and never appears in Debug output, logs or tool results.

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use std::{path::PathBuf, time::Duration};
use zeroize::Zeroizing;

/// Largest total attachment size Gmail accepts (25 MB, less encoding overhead).
pub const MAX_ATTACH_BYTES: u64 = 18 * 1024 * 1024;

pub struct Account {
    pub user: String,
    pub host: String,
    password: Zeroizing<String>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("user", &self.user)
            .field("host", &self.host)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl Account {
    /// The account from the environment, if one is configured.
    pub fn from_vars(get: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        if let (Some(user), Some(pw)) = (get("SMTP_USER"), get("SMTP_PASSWORD")) {
            return Some(Account {
                user,
                host: get("SMTP_HOST").unwrap_or_else(|| "smtp.gmail.com".into()),
                password: Zeroizing::new(pw),
            });
        }
        let user = get("GMAIL_USER")?;
        // Google shows app passwords in groups of four; the spaces aren't part of it.
        let pw: String = get("GMAIL_APP_PASSWORD")?
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        Some(Account {
            user,
            host: "smtp.gmail.com".into(),
            password: Zeroizing::new(pw),
        })
    }
}

pub struct Draft {
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<PathBuf>,
}

/// Splits "a@x.com, Bo <b@y.org>; c@z.net" into addresses, rejecting anything that isn't one.
pub fn parse_recipients(list: &str) -> Result<Vec<Mailbox>, String> {
    parse_recipients_for(list, None)
}

/// As [`parse_recipients`], with "me", "myself" and "my email" meaning `own` (the user's
/// own address).
pub fn parse_recipients_for(list: &str, own: Option<&str>) -> Result<Vec<Mailbox>, String> {
    list.split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let s = match (s.to_lowercase().as_str(), own) {
                ("me" | "myself" | "my email" | "my address" | "my inbox", Some(o)) => o,
                _ => s,
            };
            s.parse::<Mailbox>()
                .map_err(|_| format!("'{s}' is not an email address"))
        })
        .collect()
}

/// A content type for an attachment from its extension; mail clients sniff the rest.
pub fn content_type(path: &std::path::Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "md" | "log" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Builds the message (plain text, plus any attachments).
pub fn build(acct: &Account, draft: &Draft) -> Result<Message, String> {
    let from: Mailbox = acct
        .user
        .parse()
        .map_err(|_| format!("The sender '{}' is not an email address", acct.user))?;
    if draft.to.is_empty() {
        return Err("No recipient".into());
    }
    let mut m = Message::builder().from(from).subject(draft.subject.clone());
    for to in &draft.to {
        m = m.to(to.clone());
    }
    for cc in &draft.cc {
        m = m.cc(cc.clone());
    }
    if draft.attachments.is_empty() {
        return m
            .header(ContentType::TEXT_PLAIN)
            .body(draft.body.clone())
            .map_err(|e| e.to_string());
    }
    let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(draft.body.clone()));
    for p in &draft.attachments {
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "attachment".into());
        let ct = ContentType::parse(content_type(p)).map_err(|e| e.to_string())?;
        parts = parts.singlepart(Attachment::new(name).body(bytes, ct));
    }
    m.multipart(parts).map_err(|e| e.to_string())
}

/// Sends over implicit TLS (port 465). Success means the server accepted the message.
pub async fn send(acct: &Account, draft: &Draft) -> Result<String, String> {
    let msg = build(acct, draft)?;
    let mailer = AsyncSmtpTransport::<Tokio1Executor>::relay(&acct.host)
        .map_err(|e| e.to_string())?
        .credentials(Credentials::new(
            acct.user.clone(),
            acct.password.as_str().to_owned(),
        ))
        .timeout(Some(Duration::from_secs(30)))
        .build();
    match tokio::time::timeout(Duration::from_secs(60), mailer.send(msg)).await {
        Err(_) => Err("The mail server didn't answer in time".into()),
        Ok(Err(e)) => {
            let e = e.to_string();
            if e.contains("535") || e.to_lowercase().contains("credentials") {
                Err("The mail server rejected the login. For Gmail, GMAIL_APP_PASSWORD must be an app password (myaccount.google.com/apppasswords), not the account password.".into())
            } else {
                Err(e)
            }
        }
        Ok(Ok(r)) => Ok(r.message().collect::<Vec<_>>().join(" ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn acct(vars: &[(&str, &str)]) -> Option<Account> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Account::from_vars(&|k| m.get(k).cloned())
    }

    #[test]
    fn account_from_gmail_or_smtp_vars_and_password_never_printed() {
        assert!(acct(&[("GMAIL_USER", "me@gmail.com")]).is_none());
        let a = acct(&[
            ("GMAIL_USER", "me@gmail.com"),
            ("GMAIL_APP_PASSWORD", "abcd efgh ijkl mnop"),
        ])
        .unwrap();
        assert_eq!(a.host, "smtp.gmail.com");
        assert_eq!(a.password.as_str(), "abcdefghijklmnop");
        let dbg = format!("{a:?}");
        assert!(!dbg.contains("abcd") && dbg.contains("redacted"));
        let s = acct(&[
            ("SMTP_USER", "me@x.org"),
            ("SMTP_PASSWORD", "pw"),
            ("SMTP_HOST", "mail.x.org"),
        ])
        .unwrap();
        assert_eq!(s.host, "mail.x.org");
    }

    #[test]
    fn recipients_parse_and_reject_garbage() {
        let r = parse_recipients("a@x.com, Bo <b@y.org>; ").unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].email.to_string(), "b@y.org");
        assert!(parse_recipients("not an address").is_err());
        assert!(parse_recipients("").unwrap().is_empty());
        let mine = parse_recipients_for("Myself, a@x.com", Some("me@gmail.com")).unwrap();
        assert_eq!(mine[0].email.to_string(), "me@gmail.com");
        assert!(parse_recipients("me").is_err());
    }

    #[test]
    fn builds_plain_and_with_attachment() {
        let a = acct(&[("GMAIL_USER", "me@gmail.com"), ("GMAIL_APP_PASSWORD", "x")]).unwrap();
        let mut d = Draft {
            to: parse_recipients("you@x.com").unwrap(),
            cc: vec![],
            subject: "Hi".into(),
            body: "Hello there".into(),
            attachments: vec![],
        };
        let raw = String::from_utf8(build(&a, &d).unwrap().formatted()).unwrap();
        assert!(raw.contains("Subject: Hi") && raw.contains("Hello there"));
        let dir = std::env::temp_dir().join(format!("darling-mail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("notes.txt");
        std::fs::write(&f, "attached words").unwrap();
        d.attachments.push(f);
        let raw = String::from_utf8(build(&a, &d).unwrap().formatted()).unwrap();
        assert!(raw.contains("notes.txt") && raw.contains("multipart/mixed"));
        d.to.clear();
        assert!(build(&a, &d).is_err());
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(
            content_type(std::path::Path::new("a.PDF")),
            "application/pdf"
        );
    }
}
