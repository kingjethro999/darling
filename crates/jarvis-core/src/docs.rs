//! Reading files that aren't plain text: PDFs (poppler's `pdftotext`), Word, LibreOffice
//! and PowerPoint documents (their XML, unzipped in-process), and pictures (scaled and
//! handed to a vision model). "Summarise the PDF on my desktop" and "what's in this photo"
//! (sukeesh's readpdf, EricTechPro's see_photo) then work like any text file.

use anyhow::{Context, Result, bail};
use base64::Engine;
use std::{io::Read, path::Path, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    /// .docx, .odt, .pptx, .odp: zipped XML.
    Office,
    Image,
    Other,
}

pub fn kind(path: &Path) -> Kind {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => Kind::Pdf,
        "docx" | "odt" | "pptx" | "odp" => Kind::Office,
        "png" | "jpg" | "jpeg" => Kind::Image,
        _ => Kind::Other,
    }
}

/// Text from document XML: paragraphs, line breaks and table cells become line breaks or
/// tabs, every other tag goes, and the five XML entities (plus numeric ones) are decoded.
pub fn xml_text(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        let name = tag
            .trim_start_matches('/')
            .split([' ', '/', '\t', '\n'])
            .next()
            .unwrap_or("");
        let closing = tag.starts_with('/');
        let empty = tag.ends_with('/');
        match name {
            // Word paragraphs/breaks/tabs; OpenDocument paragraphs, headings, breaks;
            // PowerPoint paragraphs.
            "w:p" | "text:p" | "text:h" | "a:p" if closing => out.push('\n'),
            "w:br" | "w:cr" | "text:line-break" | "a:br" => out.push('\n'),
            "w:tab" | "text:tab" => out.push('\t'),
            "w:tc" | "table:table-cell" if closing => out.push('\t'),
            "text:s" if empty => out.push(' '),
            _ => {}
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    decode_entities(&out)
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let Some(semi) = tail[..tail.len().min(12)].find(';') else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The XML parts holding a document's text, in reading order.
fn office_parts(names: &[String], path: &Path) -> Vec<String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" => vec!["word/document.xml".into()],
        "odt" | "odp" => vec!["content.xml".into()],
        "pptx" => {
            let mut slides: Vec<(u32, String)> = names
                .iter()
                .filter_map(|n| {
                    let num = n
                        .strip_prefix("ppt/slides/slide")?
                        .strip_suffix(".xml")?
                        .parse()
                        .ok()?;
                    Some((num, n.clone()))
                })
                .collect();
            slides.sort();
            slides.into_iter().map(|(_, n)| n).collect()
        }
        _ => vec![],
    }
}

/// Plain text of a .docx/.odt/.pptx/.odp. Each XML part is capped, so a zip bomb can't
/// exhaust memory.
pub fn office_text(path: &Path) -> Result<String> {
    const PART_CAP: u64 = 20 * 1024 * 1024;
    let file = std::fs::File::open(path).with_context(|| path.display().to_string())?;
    let mut zip = zip::ZipArchive::new(file).context("not a valid document (zip) file")?;
    let names: Vec<String> = zip
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.to_string()))
        .collect();
    let parts = office_parts(&names, path);
    if parts.is_empty() {
        bail!("no text parts found in this document");
    }
    let mut out = vec![];
    for (i, part) in parts.iter().enumerate() {
        let Ok(entry) = zip.by_name(part) else {
            continue;
        };
        let mut xml = String::new();
        entry.take(PART_CAP).read_to_string(&mut xml)?;
        let text = xml_text(&xml);
        if parts.len() > 1 {
            out.push(format!("--- slide {} ---\n{text}", i + 1));
        } else {
            out.push(text);
        }
    }
    Ok(out.join("\n\n"))
}

/// Text of a PDF through `pdftotext` (poppler-utils on Linux; Poppler for Windows when it
/// is on PATH), first `max_pages` pages, layout kept.
pub async fn pdf_text(path: &Path, max_pages: u32) -> Result<String> {
    let mut cmd = tokio::process::Command::new("pdftotext");
    cmd.args(["-layout", "-q", "-l", &max_pages.to_string()])
        .arg(path)
        .arg("-")
        .kill_on_drop(true);
    let out = match tokio::time::timeout(Duration::from_secs(30), cmd.output()).await {
        Err(_) => bail!("reading the PDF took too long"),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => bail!(if cfg!(windows) {
            "Reading PDFs needs Poppler: winget install oschwartz10612.Poppler, then restart Darling."
        } else if cfg!(target_os = "macos") {
            "Reading PDFs needs pdftotext: brew install poppler"
        } else {
            "Reading PDFs needs pdftotext: sudo apt install poppler-utils"
        }),
        Ok(r) => r?,
    };
    if !out.status.success() {
        bail!(
            "pdftotext failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&out.stdout).replace('\u{c}', "\n");
    if text.trim().is_empty() {
        bail!(
            "This PDF has no text layer (it's scanned pictures). Open it and use look_at_screen to read it."
        );
    }
    Ok(text)
}

/// A picture scaled to at most 1600 px wide, as a JPEG data URL for a vision model.
pub fn image_data_url(path: &Path) -> Result<(String, u32, u32)> {
    let img = image::open(path)
        .with_context(|| format!("can't open {} as a picture", path.display()))?
        .to_rgb8();
    let (w, h) = img.dimensions();
    let small = if w > 1600 {
        image::imageops::resize(
            &img,
            1600,
            (h as f32 * 1600.0 / w as f32) as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let mut jpg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82).encode_image(&small)?;
    Ok((
        format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(jpg)
        ),
        w,
        h,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind(Path::new("a/Report.PDF")), Kind::Pdf);
        assert_eq!(kind(Path::new("x.docx")), Kind::Office);
        assert_eq!(kind(Path::new("x.odt")), Kind::Office);
        assert_eq!(kind(Path::new("me.JPG")), Kind::Image);
        assert_eq!(kind(Path::new("notes.txt")), Kind::Other);
    }

    #[test]
    fn xml_to_text_keeps_paragraphs_tabs_and_entities() {
        let docx = r#"<w:document><w:body><w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p><w:p><w:r><w:t>Line</w:t><w:tab/><w:t>two &#x2014; &#169;</w:t></w:r></w:p></w:body></w:document>"#;
        assert_eq!(xml_text(docx), "Hello & welcome\nLine\ttwo — ©");
        let odt = r#"<office:text><text:h>Title</text:h><text:p>a<text:s/>b &lt;c&gt;</text:p></office:text>"#;
        assert_eq!(xml_text(odt), "Title\na b <c>");
        assert_eq!(decode_entities("AT&T &bogus; &"), "AT&T &bogus; &");
    }

    #[test]
    fn reads_a_docx_and_orders_slides() {
        let dir = std::env::temp_dir().join(format!("darling-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.docx");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        z.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(b"<w:p><w:t>Quarterly plan</w:t></w:p><w:p><w:t>Ship it</w:t></w:p>")
            .unwrap();
        z.finish().unwrap();
        assert_eq!(office_text(&p).unwrap(), "Quarterly plan\nShip it");
        let names: Vec<String> = [
            "ppt/slides/slide10.xml",
            "ppt/slides/slide2.xml",
            "ppt/slides/slide1.xml",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            office_parts(&names, Path::new("d.pptx")),
            vec![
                "ppt/slides/slide1.xml",
                "ppt/slides/slide2.xml",
                "ppt/slides/slide10.xml"
            ]
        );
        let not_zip = dir.join("bad.docx");
        std::fs::write(&not_zip, "plain").unwrap();
        assert!(office_text(&not_zip).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
