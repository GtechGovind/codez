//! `<details><summary>…</summary>…</details>` in replies: a section that folds, closed unless it says `open`.
//! What is inside is Markdown.
//!
//! The parser makes one block of the opening tag and others of what follows it, when there are blank lines.
//! So the block that opens a section shows all of it, and the blocks inside it show nothing.

use std::{
    ops::Range,
    sync::{LazyLock, Mutex, PoisonError},
};

use gpui_kit::{
    App, ElementId, FontWeight, IntoElement, Rems, SharedString, Window,
    component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView, markdown_ast::Node},
    div,
    prelude::*,
    px, rems,
};

use crate::{theme::colors, ui::Chevron};

const NAME: &str = "details";
const OPEN: &str = "<details";
const CLOSE: &str = "</details>";
/// The gap below each block of a reply.
const PARAGRAPH_GAP: Rems = rems(0.75);

/// Finds the foldable sections in a reply.
pub struct Details;

/// One section.
#[derive(Debug, PartialEq)]
struct Section {
    summary: SharedString,
    body: SharedString,
    is_open: bool,
}

/// A block inside a section, which is shown by the section.
struct Inside;

impl MarkdownPlugin for Details {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        NAME
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let source = cx.source();
        if !source.contains(OPEN) {
            return None;
        }
        let start = node.position()?.start.offset;
        let range = sections_of(source).into_iter().find(|range| range.contains(&start))?;
        if start > range.start {
            return Some(MarkdownNode::new(NAME, Inside).text(""));
        }
        let section = section(&source[range])?;
        let text = format!("{}\n{}", section.summary, section.body);
        Some(MarkdownNode::new(NAME, section).text(text).markdown(cx.node_source(node)?.to_owned()))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(section) = node.data::<Section>() else {
            // Takes back the gap below the block before, or below itself. The last block of a reply has none.
            return div().mt(-PARAGRAPH_GAP);
        };
        let start = node.source_range().map_or(0, |range| range.start);
        let is_open = window.use_keyed_state(("details-open", start), cx, |_, _| section.is_open);
        let open = *is_open.read(cx);
        let colors = colors(cx);
        let (ink, secondary) = (colors.ink, colors.secondary);
        let summary = div()
            .id(("details-summary", start))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .debug_selector(|| "details-summary".into())
            .font_weight(FontWeight::MEDIUM)
            .hover(move |summary| summary.text_color(ink))
            .child(Chevron::new(("details-chevron", start), !open, 12.0, secondary))
            .child(section.summary.clone())
            .on_click(move |_, _, cx| {
                is_open.update(cx, |is_open, cx| {
                    *is_open = !*is_open;
                    cx.notify();
                })
            });
        let body = TextView::markdown(ElementId::from(("details-body", start)), section.body.clone())
            .selectable(true);
        div().child(summary).when(open, |section| {
            section.child(div().pl(px(18.0)).pt(px(6.0)).debug_selector(|| "details-body".into()).child(body))
        })
    }
}

fn opens(line: &str) -> bool {
    let line = line.trim_start();
    let after =
        line.get(..OPEN.len()).filter(|tag| tag.eq_ignore_ascii_case(OPEN)).map(|_| &line[OPEN.len()..]);
    after.is_some_and(|after| after.starts_with(['>', ' ', '\t']) || after.is_empty())
}

/// The last sections that were found, with the text they were found in. The parser asks for each block.
static FOUND: LazyLock<Mutex<(String, Vec<Range<usize>>)>> = LazyLock::new(Mutex::default);

/// Where the sections are in `source`: each from the line that opens it to the end of the line that closes
/// it, or to the end of the text while it is still written. Sections inside a section belong to it. Tags in
/// fenced code are code.
fn sections_of(source: &str) -> Vec<Range<usize>> {
    let mut found = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    if found.0 != source {
        *found = (source.to_owned(), find_sections(source));
    }
    found.1.clone()
}

fn find_sections(source: &str) -> Vec<Range<usize>> {
    let mut sections = Vec::new();
    let (mut depth, mut start, mut at) = (0usize, 0, 0);
    let mut fence: Option<&str> = None;
    for line in source.split_inclusive('\n') {
        let marker = fence_of(line);
        match (fence, marker) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if marker.starts_with(open) && line.trim().len() == marker.len() => {
                fence = None
            }
            _ => {}
        }
        if fence.is_some() || marker.is_some() {
            at += line.len();
            continue;
        }
        if opens(line) {
            if depth == 0 {
                start = at;
            }
            depth += 1;
        }
        at += line.len();
        let closes = line.to_ascii_lowercase().matches(CLOSE).count();
        if depth > 0 && closes > 0 {
            depth = depth.saturating_sub(closes);
            if depth == 0 {
                sections.push(start..at);
            }
        }
    }
    if depth > 0 {
        sections.push(start..source.len());
    }
    sections
}

/// The ``` or ~~~ that a line of fenced code starts with.
fn fence_of(line: &str) -> Option<&str> {
    let start = line.trim_start_matches(' ');
    if line.len() - start.len() > 3 {
        return None;
    }
    let letter = start.chars().next().filter(|letter| *letter == '`' || *letter == '~')?;
    let marker = &start[..start.len() - start.trim_start_matches(letter).len()];
    (marker.len() >= 3).then_some(marker)
}

/// The summary and the body of the Markdown of a section.
fn section(markdown: &str) -> Option<Section> {
    let lower = markdown.to_ascii_lowercase();
    let tag_end = lower.find('>')? + 1;
    let is_open =
        lower[..tag_end].split(|letter: char| !letter.is_ascii_alphanumeric()).any(|word| word == "open");
    let (summary, body_start) =
        match lower.find("<summary").and_then(|at| Some((at, lower[at..].find('>')? + at + 1))) {
            Some((_, text_start)) => {
                let text_end =
                    lower[text_start..].find("</summary>").map_or(markdown.len(), |end| end + text_start);
                let after = (text_end + "</summary>".len()).min(markdown.len());
                (without_tags(&markdown[text_start..text_end]), after)
            }
            None => (String::new(), tag_end),
        };
    let body_end = lower.rfind(CLOSE).filter(|end| *end >= body_start).unwrap_or(markdown.len());
    let summary = if summary.is_empty() { "Details".to_owned() } else { summary };
    let body = markdown[body_start..body_end].trim_matches(['\n', '\r']).to_owned();
    Some(Section { summary: summary.into(), body: dedent(&body).into(), is_open })
}

/// `**Log** <b>now</b>` → `**Log** now`. A summary shows as plain text.
fn without_tags(text: &str) -> String {
    let mut plain = String::new();
    let mut is_in_tag = false;
    for letter in text.chars() {
        match letter {
            '<' => is_in_tag = true,
            '>' if is_in_tag => is_in_tag = false,
            _ if !is_in_tag => plain.push(letter),
            _ => {}
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The body without the indent that all of its lines share, so that it is not read as code.
fn dedent(body: &str) -> String {
    // Spaces and tabs only, which are one byte each: other blank letters are longer.
    let indent = |line: &&str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let common =
        body.lines().filter(|line| !line.trim().is_empty()).map(|line| indent(&line)).min().unwrap_or(0);
    body.lines().map(|line| line.get(common..).unwrap_or("")).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str =
        "Done.\n\n<details>\n<summary>Full build log</summary>\n\n```\nok\n```\n\n</details>\n\nAfter.";

    #[test]
    fn a_section_reaches_to_its_closing_tag() {
        let sections = find_sections(REPLY);
        assert_eq!(sections.len(), 1);
        assert!(REPLY[sections[0].clone()].starts_with("<details>"));
        assert!(REPLY[sections[0].clone()].ends_with("</details>\n"));
        const STILL_WRITTEN: &str = "<details>\n<summary>Log</summary>\n\nstill written";
        assert_eq!(find_sections(STILL_WRITTEN), vec![0..STILL_WRITTEN.len()]);
        assert!(find_sections("Use `<details>` for that.").is_empty());
        const IN_CODE: &str = "Write:\n\n```html\n<details>\n```\n\nThe rest shows.";
        assert!(find_sections(IN_CODE).is_empty(), "a tag in code opens nothing");
        assert_eq!(dedent("  a\n\u{3000}b"), "  a\n\u{3000}b", "no line is lost");
    }

    #[test]
    fn a_section_has_a_summary_and_markdown_inside() {
        let range = find_sections(REPLY)[0].clone();
        let shown = section(&REPLY[range]).unwrap();
        assert_eq!(shown.summary, "Full build log");
        assert_eq!(shown.body, "```\nok\n```");
        assert!(!shown.is_open);
        let open = section("<details open><summary><b>Why</b></summary>Because.</details>").unwrap();
        assert_eq!((open.summary.as_ref(), open.body.as_ref(), open.is_open), ("Why", "Because.", true));
    }
}
