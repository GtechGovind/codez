//! Documents as text, so that search can find them and the agent can read and quote them: PDF, Word,
//! PowerPoint and spreadsheets become Markdown with a heading for each page, slide or sheet.
//!
//! The text is kept in `.codez/docs/<path>.md`, where the agent reads it with `sed` like any other file.
//! Nothing is sent to an AI: a scanned PDF without text stays out of the index.

use std::{
    fmt::Write as _,
    fs,
    io::{Cursor, Read},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

use calamine::Reader;

/// The files that are read as documents.
const ENDINGS: &[&str] = &[".pdf", ".docx", ".pptx", ".xlsx", ".xlsm", ".xls", ".ods"];
/// Documents are larger than code: a PDF with pictures has little text for its size.
pub const MAX_BYTES: u64 = 50_000_000;
/// The rows taken from one sheet, so that a table of data does not fill the index.
const MAX_ROWS: usize = 2000;

pub fn is_document(path: &str) -> bool {
    let path = path.to_lowercase();
    ENDINGS.iter().any(|end| path.ends_with(end))
}

/// Where the text of a document is kept, relative to the project.
pub fn text_path(path: &str) -> String {
    format!("{}/docs/{path}.md", super::STORE)
}

/// The document as Markdown, or `None` if it has no text that can be read: scanned, locked or damaged.
pub fn text_of(full: &Path) -> Option<String> {
    let name = full.file_name()?.to_string_lossy().to_lowercase();
    let text = if name.ends_with(".pdf") {
        pdf(&fs::read(full).ok()?)
    } else if name.ends_with(".docx") {
        docx(&fs::read(full).ok()?)
    } else if name.ends_with(".pptx") {
        pptx(&fs::read(full).ok()?)
    } else {
        sheets(full)
    }?;
    (!text.trim().is_empty()).then_some(text)
}

fn pdf(bytes: &[u8]) -> Option<String> {
    // The PDF reader panics on some files. A file it cannot read is only left out.
    let pages =
        catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem_by_pages(bytes))).ok()?.ok()?;
    let mut text = String::new();
    for (at, page) in pages.iter().enumerate() {
        let page = tidy(page);
        if !page.is_empty() {
            let _ = write!(text, "## Page {}\n\n{page}\n\n", at + 1);
        }
    }
    Some(text)
}

fn docx(bytes: &[u8]) -> Option<String> {
    let xml = zip_entry(bytes, "word/document.xml")?;
    let mut text = String::new();
    for (level, paragraph) in paragraphs(&xml, "w:p", "w:t") {
        match level {
            Some(level) => text.push_str(&format!("{} {paragraph}\n\n", "#".repeat(level.clamp(1, 6)))),
            None => text.push_str(&format!("{paragraph}\n\n")),
        }
    }
    Some(text)
}

fn pptx(bytes: &[u8]) -> Option<String> {
    let mut text = String::new();
    for number in 1.. {
        let Some(xml) = zip_entry(bytes, &format!("ppt/slides/slide{number}.xml")) else { break };
        let lines: Vec<String> = paragraphs(&xml, "a:p", "a:t").into_iter().map(|(_, line)| line).collect();
        let _ = write!(text, "## Slide {number}\n\n{}\n\n", lines.join("\n"));
    }
    Some(text)
}

fn sheets(full: &Path) -> Option<String> {
    let mut book = calamine::open_workbook_auto(full).ok()?;
    let mut text = String::new();
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let _ = write!(text, "## Sheet: {name}\n\n");
        for row in range.rows().take(MAX_ROWS) {
            let cells: Vec<String> = row.iter().map(|cell| cell.to_string().trim().to_owned()).collect();
            if cells.iter().any(|cell| !cell.is_empty()) {
                let _ = writeln!(text, "{}", cells.join(" | "));
            }
        }
        text.push('\n');
    }
    Some(text)
}

fn zip_entry(bytes: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut entry = archive.by_name(name).ok()?;
    let mut xml = String::new();
    entry.read_to_string(&mut xml).ok()?;
    Some(xml)
}

/// The text of each paragraph of Office XML, with its heading level when its style is `Heading1`…`Heading6`
/// or `Title`. `paragraph` and `run` are the tag names, such as `w:p` and `w:t` in Word.
fn paragraphs(xml: &str, paragraph: &str, run: &str) -> Vec<(Option<usize>, String)> {
    let mut found = Vec::new();
    let (mut line, mut level) = (String::new(), None);
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>') else { break };
        let tag = &rest[open + 1..open + close];
        rest = &rest[open + close + 1..];
        let is_end = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        if name == run && !is_end && !tag.ends_with('/') {
            line.push_str(&unescape(&rest[..rest.find('<').unwrap_or(rest.len())]));
        } else if name == "w:pStyle" {
            let style = attribute(tag, "w:val").unwrap_or_default();
            level = match style.strip_prefix("Heading").and_then(|number| number.parse().ok()) {
                Some(number) => Some(number),
                None if style == "Title" => Some(1),
                None => level,
            };
        } else if name == "w:tab" {
            line.push('\t');
        } else if name == "w:br" || name == "a:br" {
            line.push(' ');
        } else if name == paragraph && is_end {
            let text = line.trim();
            if !text.is_empty() {
                found.push((level, text.to_owned()));
            }
            (line, level) = (String::new(), None);
        }
    }
    found
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let length = tag[start..].find('"')?;
    Some(&tag[start..start + length])
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| entity.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match decoded {
            Some(character) => {
                out.push(character);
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

/// Lines without the spaces at their end, and at most one empty line in a row.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut empty = 0;
    for line in text.lines().map(str::trim_end) {
        empty = if line.trim().is_empty() { empty + 1 } else { 0 };
        if empty <= 1 {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_paragraphs_keep_their_headings() {
        let xml = r#"<w:body><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Retry &amp; wait</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Wait </w:t></w:r><w:r><w:t>5 s.</w:t></w:r></w:p><w:p/></w:body>"#;
        assert_eq!(
            paragraphs(xml, "w:p", "w:t"),
            [(Some(2), "Retry & wait".to_owned()), (None, "Wait 5 s.".to_owned())]
        );
    }

    #[test]
    fn entities_are_decoded() {
        assert_eq!(unescape("a &lt;b&gt; &#233;&#x41; & c &bogus;"), "a <b> éA & c &bogus;");
    }

    #[test]
    fn documents_are_known_by_their_ending() {
        assert!(is_document("specs/API.PDF") && is_document("a/b.xlsx"));
        assert!(!is_document("src/pdf.rs"));
        assert_eq!(text_path("specs/a.pdf"), ".codez/docs/specs/a.pdf.md");
    }
}
