//! The messages of the chat: what you wrote, and the Markdown of the AI.

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    App, ClipboardItem, Div, Entity, IntoElement, SharedString, StyleRefinement, Window,
    base::text::CodeBlock,
    component::text::{MarkdownExtensions, TextView, TextViewState, TextViewStyle},
    div,
    prelude::*,
    px, relative, transparent_black,
};

use super::{check::drawn_check, diagram::Diagrams, pictures, state::Entry};
use crate::{
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, scaled},
    },
    ui::{IconName, icon},
};

/// Hovering a reply shows the copy buttons that would hide code.
const REPLY: &str = "reply";
/// A first line of code up to this long leaves room for the language and the copy button beside it.
const SHORT_LINE: usize = 56;
const COPIED_TIME: Duration = Duration::from_millis(1500);

/// The text of an entry that is a message.
pub fn source(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::User(text) | Entry::Reply(text) => Some(text),
        _ => None,
    }
}

/// What is shown for it. Your own text is not Markdown, but it uses the same text element, because only
/// then one selection can go over several messages. A code block shows a text as it is.
pub fn markdown(entry: &Entry) -> Option<String> {
    match entry {
        Entry::User(text) => {
            let longest = text.split(|letter| letter != '`').map(str::len).max().unwrap_or(0);
            let fence = "`".repeat(longest.max(2) + 1);
            Some(format!("{fence}\n{text}\n{fence}"))
        }
        Entry::Reply(text) => Some(text.clone()),
        _ => None,
    }
}

pub fn user_bubble(text: &Entity<TextViewState>, cx: &App) -> Div {
    let plain = StyleRefinement::default()
        .p_0()
        .border_0()
        .bg(transparent_black())
        .font_family(tokens::FONT)
        .text_size(scaled(14.0))
        .line_height(scaled(22.0));
    let text = TextView::new(text).selectable(true).style(TextViewStyle::default().code_block(plain));
    let bubble = div()
        .min_w_0()
        .max_w(relative(0.8))
        .px(px(16.0))
        .py(px(10.0))
        .rounded(px(18.0))
        .bg(colors(cx).fill)
        .child(text);
    div().flex().justify_end().w_full().child(bubble)
}

/// New words fade in. `source` is the Markdown of `text`, and `folder` is where its pictures are.
pub fn reply(text: &Entity<TextViewState>, source: &str, folder: PathBuf, cx: &App) -> Div {
    // With more padding, a full stop behind the code looks like it stands alone.
    let padding = px(2.0);
    let code = StyleRefinement::default().text_size(scaled(13.0)).line_height(scaled(20.0));
    let text = TextView::new(text)
        .selectable(true)
        .stream_fade(true)
        .style(TextViewStyle::default().code_block(code))
        .inline_code_style(StyleRefinement::default().px(padding).rounded(px(4.0)))
        .code_block_actions(|block, _, _| CodeActions::of(block))
        .image_source(move |address| pictures::source(address, &folder))
        // Not for every reply, because a text is parsed again when it gets this.
        .when(Diagrams::are_in(source), |text| {
            text.markdown_extensions(MarkdownExtensions::default().plugin(Diagrams::new(cx)))
        });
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
    fn your_text_is_not_read_as_markdown() {
        let shown = |text: &str| markdown(&Entry::User(text.into())).unwrap();
        assert_eq!(shown("# not a title\n  *x*"), "```\n# not a title\n  *x*\n```");
        assert_eq!(shown("a ```` b"), "`````\na ```` b\n`````");
    }
}
