//! The messages of the chat: what you wrote, and the Markdown of the AI.

mod callouts;
mod details;
mod tables;
mod tasks;
#[cfg(test)]
mod window_tests;

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    App, ClipboardItem, Div, Entity, IntoElement, Rems, SharedString, StyleRefinement, Window,
    base::text::CodeBlock,
    component::text::{MarkdownExtensions, TextView, TextViewState, TextViewStyle},
    div,
    prelude::*,
    px, relative, rems,
};

use self::{details::Details, tables::TableActions, tasks::Tasks};
use super::{
    check::drawn_check,
    code_block::CodeBlocks,
    diagram::Diagrams,
    links::{self, FilePaths},
    math::{FormulaBlocks, Formulas},
    pictures::{self, InlinePictures},
    state::Entry,
};
use crate::{
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, scaled},
    },
    ui::{IconName, icon},
};

/// Hovering a reply shows the copy buttons that would hide code, and those of tables.
const REPLY: &str = "reply";
/// A first line of code up to this long leaves room for the language and the copy button beside it.
const SHORT_LINE: usize = 56;
/// The gap below each block of a reply.
pub(super) const PARAGRAPH_GAP: Rems = rems(0.5);
const COPIED_TIME: Duration = Duration::from_millis(1500);

/// The text of an entry that is a message.
pub fn source(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::User(text) | Entry::Reply(text) => Some(text),
        _ => None,
    }
}

/// What is shown for it. Your own text is Markdown too, but each line break stays where you made it.
pub fn markdown(entry: &Entry) -> Option<String> {
    match entry {
        Entry::User(text) => Some(kept_breaks(text)),
        Entry::Reply(text) => Some(text.clone()),
        _ => None,
    }
}

/// Markdown joins the lines of a paragraph. Two spaces at the end of a line keep them apart. Code is left
/// as it is.
fn kept_breaks(text: &str) -> String {
    let mut shown = String::with_capacity(text.len() + text.len() / 16);
    let mut fence: Option<&str> = None;
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        shown.push_str(line);
        let Some(next) = lines.peek() else { break };
        let marker = fence_of(line);
        match (fence, marker) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if marker.starts_with(open) && line.trim().len() == marker.len() => {
                fence = None
            }
            (None, None) if !line.trim().is_empty() && !next.trim().is_empty() && !line.ends_with("  ") => {
                shown.push_str("  ")
            }
            _ => {}
        }
        shown.push('\n');
    }
    shown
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

/// What the Markdown of a reply can show besides the usual. The same for every reply and every frame, so
/// that a text is parsed only when it changes. Diagrams come first, and code blocks last: each takes the
/// blocks that the ones before it left.
fn extensions(folder: PathBuf, is_finished: bool, cx: &App) -> MarkdownExtensions {
    let extensions = MarkdownExtensions::default()
        .plugin(Diagrams::new(cx).with_pictures_in(folder.clone()).finished(is_finished))
        .plugin(InlinePictures::new(folder.clone()))
        .plugin(Formulas)
        .plugin(FormulaBlocks)
        .plugin(Tasks)
        .plugin(Details)
        .plugin(FilePaths::new(folder.clone()));
    callouts::add(extensions).plugin(CodeBlocks::new(folder))
}

pub fn user_bubble(text: &Entity<TextViewState>, cx: &App) -> Div {
    let colors = colors(cx);
    let code = StyleRefinement::default().bg(colors.sheet).text_size(scaled(13.0)).line_height(scaled(20.0));
    // So that `Vec<String>` stays text.
    let no_html = MarkdownExtensions::default().raw_html(false);
    let text = TextView::new(text)
        .selectable(true)
        .style(TextViewStyle::default().code_block(code).table(tables::style()))
        .markdown_extensions(no_html);
    let bubble = div()
        .min_w_0()
        .max_w(relative(0.8))
        .px(px(16.0))
        .py(px(10.0))
        .rounded(px(18.0))
        .bg(colors.fill)
        .font_family(tokens::FONT)
        .text_size(scaled(14.0))
        .line_height(scaled(22.0))
        .child(text);
    div().flex().justify_end().w_full().child(bubble)
}

/// New words fade in. `folder` is where its pictures and the files it names are. `is_finished`: the reply
/// is written to its end.
pub fn reply(text: &Entity<TextViewState>, folder: PathBuf, is_finished: bool, cx: &App) -> Div {
    // With more padding, a full stop behind the code looks like it stands alone.
    let padding = px(2.0);
    let code = StyleRefinement::default().text_size(scaled(13.0)).line_height(scaled(20.0));
    let text = TextView::new(text)
        .selectable(true)
        .stream_fade(true)
        .style(TextViewStyle::default().paragraph_gap(PARAGRAPH_GAP).code_block(code).table(tables::style()))
        .inline_code_style(StyleRefinement::default().px(padding).rounded(px(4.0)))
        .code_block_actions(|block, _, _| CodeActions::of(block))
        .table_actions(|table, _, _| TableActions::of(table))
        .image_source({
            let folder = folder.clone();
            move |address| pictures::source(address, &folder)
        })
        .on_link_click(links::on_link_click(folder.clone()))
        .link_tooltip(links::link_tooltip(folder.clone()))
        .markdown_extensions(extensions(folder, is_finished, cx));
    div().group(REPLY).w_full().text_reading().child(text)
}

/// The language of a code block and its copy button. They are above the code, in its corner.
#[derive(IntoElement)]
pub struct CodeActions {
    language: SharedString,
    code: SharedString,
    /// Shown only while the mouse is over the reply.
    is_quiet: bool,
}

impl CodeActions {
    fn of(block: &CodeBlock) -> Self {
        let code = block.code();
        let is_long = |line: &str| line.chars().count() > SHORT_LINE;
        let is_quiet = code.lines().next().is_some_and(is_long);
        Self { language: block.lang().unwrap_or_default(), code, is_quiet }
    }

    pub fn of_diagram(source: SharedString) -> Self {
        Self { language: "mermaid".into(), code: source, is_quiet: true }
    }
}

impl RenderOnce for CodeActions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_copied = window.use_keyed_state("is-copied", cx, |_, _| false);
        let colors = colors(cx);
        let (secondary, hovered, pressed) = (colors.secondary, colors.line, colors.off);
        let sign = match *is_copied.read(cx) {
            true => drawn_check("copied", 13.0, colors.done, motion::standard()).into_any_element(),
            false => icon(IconName::Copy, 13.0, secondary).into_any_element(),
        };
        let label = if *is_copied.read(cx) { "Copied".into() } else { self.language };
        let code = self.code;
        div()
            .id("copy-code")
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(22.0))
            .px(px(6.0))
            .rounded(radius::ROW)
            .bg(colors.fill)
            .text_size(scaled(12.0))
            .line_height(scaled(16.0))
            .font_family(tokens::FONT)
            .text_color(secondary)
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .active(move |button| button.bg(pressed))
            .when(self.is_quiet, |button| button.invisible().group_hover(REPLY, |button| button.visible()))
            .children((!label.is_empty()).then_some(label))
            .child(sign)
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
                is_copied.update(cx, |is_copied, cx| {
                    *is_copied = true;
                    cx.notify();
                });
                let is_copied = is_copied.downgrade();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(COPIED_TIME).await;
                    let _ = is_copied.update(cx, |is_copied, cx| {
                        *is_copied = false;
                        cx.notify();
                    });
                })
                .detach();
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_text_is_markdown_with_its_line_breaks() {
        let shown = |text: &str| markdown(&Entry::User(text.into())).unwrap();
        assert_eq!(shown("Plan\nthen diagrams"), "Plan  \nthen diagrams");
        assert_eq!(shown("# Plan\n\n- a\n- b"), "# Plan\n\n- a  \n- b");
        assert_eq!(shown("plain"), "plain");
        assert_eq!(
            shown("run:\n```sh\ncargo test\ncargo build\n```\nok"),
            "run:  \n```sh\ncargo test\ncargo build\n```\nok"
        );
        assert_eq!(shown("````\na\n```\nb\n````"), "````\na\n```\nb\n````");
    }
}
