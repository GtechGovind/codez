//! The terminal: one card for every command, with its output below it.

use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, HighlightStyle, MouseButton, SharedString, Window,
    component::{scroll::ScrollableElement, tooltip::Tooltip},
    div, list,
    prelude::*,
    px,
};

use super::{
    OutputPane,
    state::{Mark, Row, card_text, result_text},
    text::{Chunk, chunk_text},
};
use crate::{
    app::{Command, CommandResult},
    theme::{
        TextStyles,
        tokens::{hex, scaled, terminal},
    },
    ui::{IconName, icon, take_press},
};

const CORNER: f32 = 10.0;
/// From the edge of a card to what is in it.
const INSET: f32 = 14.0;
/// Above a command, and below what stands last in its card.
const SPACE: f32 = 10.0;
/// The sign before a command, and the space after it.
const PROMPT_WIDTH: f32 = 17.0;

impl OutputPane {
    pub(super) fn terminal(&self, cx: &mut Context<Self>) -> Div {
        let rows = list(self.list.clone(), cx.processor(Self::row)).size_full().pt(px(4.0)).pb(px(14.0));
        div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.list)
    }

    fn row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.log.rows.get(index).cloned() else { return div().into_any_element() };
        let row = match row {
            Row::Folder(folder) => {
                let folder = div().px(px(INSET)).pt(px(8.0)).pb(px(4.0)).text_code().child(folder);
                folder.text_color(hex(terminal::QUIET))
            }
            Row::Head { card, command, is_open } => self.head(card, command, is_open, cx),
            Row::More { card, label } => self.part(card).pb(px(4.0)).child(self.more(card, label, cx)),
            Row::Lines { card, place, lines: Chunk { text, marks } } => {
                let marks = marks.into_iter().map(|(range, mark)| (range, mark_style(mark)));
                let lines = chunk_text(("lines", card << 32 | place), text, marks, self.wraps);
                self.part(card).text_color(hex(terminal::QUIET)).child(lines)
            }
            Row::Cursor { card } => {
                let cursor = div().w(px(8.0)).h(scaled(16.0)).bg(hex(terminal::TEXT));
                self.part(card).py(px(2.0)).child(cursor)
            }
            Row::Foot { card } => {
                // Round corners need more height than there is, so the upper half is cut off.
                let edge = self.part(card).absolute().bottom_0().h(px(2.0 * CORNER));
                let edge = edge.border_b_1().rounded_b(px(CORNER));
                div().relative().h(px(SPACE)).overflow_hidden().child(edge)
            }
        };
        div().w_full().px(px(12.0)).child(row).into_any_element()
    }

    /// A slice of a card, from its left edge to its right edge.
    fn part(&self, card: usize) -> Div {
        let edge = if self.shown.contains(&card) { terminal::SHOWN_EDGE } else { terminal::CARD_EDGE };
        div().w_full().px(px(INSET)).bg(hex(terminal::CARD)).border_l_1().border_r_1().border_color(hex(edge))
    }

    /// The command and how it went. A click folds the output.
    fn head(&self, card: usize, command: SharedString, is_open: Option<bool>, cx: &Context<Self>) -> Div {
        let session = self.app.read(cx).session();
        let Some(about) = session.and_then(|session| session.commands().nth(card)) else { return div() };
        let has_failed = !matches!(about.result, None | Some(CommandResult::Exit { code: 0, .. }));
        let sign = if has_failed { terminal::ERROR } else { terminal::PROMPT };
        let result = if has_failed { terminal::ERROR } else { terminal::QUIET };
        let chevron = is_open.map(|is_open| match is_open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        });
        let time = (!about.is_quick()).then(|| result_text(about));
        let name = format!("card-{card}");
        let title = div()
            .flex_1()
            .min_w_0()
            .text_color(hex(terminal::COMMAND))
            .when(is_open == Some(false), |title| title.truncate())
            .child(command);
        let head = div()
            .id(("head", card))
            .group(name.clone())
            .flex()
            .items_start()
            .text_code()
            .line_height(scaled(20.0))
            .child(div().flex_none().w(px(PROMPT_WIDTH)).text_color(hex(sign)).child("❯"))
            .child(title)
            .child(copy_button(card, name, about, cx))
            .child(div().flex_none().ml(px(6.0)).text_color(hex(result)).children(time))
            // Without output there is nothing to fold, but the times still stand below each other.
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w(px(18.0))
                    .h(scaled(20.0))
                    .justify_end()
                    .children(chevron.map(|name| icon(name, 12.0, hex(terminal::QUIET)))),
            )
            .when_some(is_open, |head, is_open| {
                head.cursor_pointer().on_mouse_down(MouseButton::Left, take_press).on_click(
                    cx.listener(move |pane, _: &ClickEvent, _, cx| pane.fold(card..card + 1, is_open, cx)),
                )
            });
        let part = self.part(card).pt(px(SPACE)).pb(px(6.0)).border_t_1().rounded_t(px(CORNER)).child(head);
        // The margin of a row is not a part of its height.
        div().pt(px(10.0)).child(match is_open {
            Some(true) => part,
            _ => part.pb(px(SPACE)).border_b_1().rounded_b(px(CORNER)),
        })
    }

    fn more(&self, card: usize, label: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .id(("more", card))
            .flex()
            .items_center()
            .gap(px(5.0))
            .text_caption()
            .text_color(hex(terminal::PATH))
            .cursor_pointer()
            .hover(|label| label.text_color(hex(terminal::COMMAND)))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.show_all(card, cx)))
            .child(label)
    }
}

/// Shows while the mouse is on the command.
fn copy_button(
    card: usize,
    group: String,
    command: &Command,
    cx: &Context<OutputPane>,
) -> impl IntoElement + use<> {
    let call = command.call_id.clone();
    let copy = cx.listener(move |pane: &mut OutputPane, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        let session = pane.app.read(cx).session();
        let command = session.and_then(|session| session.commands().find(|one| one.call_id == call));
        if let Some(text) = command.map(card_text) {
            pane.copy(text, cx);
        }
    });
    div()
        .id(("copy", card))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .ml(px(6.0))
        .rounded(px(5.0))
        .opacity(0.0)
        .group_hover(group, |button| button.opacity(1.0))
        .hover(|button| button.bg(hex(terminal::RAISED)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, take_press)
        .on_click(copy)
        .tooltip(|window, cx| Tooltip::new("Copy the command and its output").build(window, cx))
        .child(icon(IconName::Copy, 12.0, hex(terminal::QUIET)))
}

fn mark_style(mark: Mark) -> HighlightStyle {
    let color = match mark {
        Mark::Good => terminal::PROMPT,
        Mark::Path => terminal::PATH,
        Mark::Bad => terminal::ERROR,
    };
    HighlightStyle { color: Some(hex(color)), ..HighlightStyle::default() }
}
