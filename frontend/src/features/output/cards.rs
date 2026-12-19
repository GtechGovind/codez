//! The terminal: one card for every command, with its output below it.

use std::f32::consts::TAU;

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, ElementId, HighlightStyle,
    MouseButton, SharedString, Svg, Transformation, Window, component::scroll::ScrollableElement, div, list,
    percentage, prelude::*, px,
};

use super::{
    OutputPane,
    state::{Mark, Row, card_text, result_text},
    text::{Chunk, chunk_text},
};
use crate::{
    app::{Command, CommandResult},
    theme::{
        TextStyles, mix, motion,
        tokens::{hex, scaled, terminal},
    },
    ui::{self, IconName, icon, take_press},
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

    fn row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.log.rows.get(index).cloned() else { return div().into_any_element() };
        let (added, shown) = self.arrival(&row, cx);
        let row = match row {
            Row::Folder(folder) => {
                let folder = div().px(px(INSET)).pt(px(8.0)).pb(px(4.0)).text_code().child(folder);
                folder.text_color(hex(terminal::QUIET))
            }
            Row::Head { card, command, is_open } => {
                let turned = if is_open == Some(true) { 1.0 } else { 0.0 };
                let id = ElementId::from(("chevron", card));
                let turned = motion::glide(id, turned, motion::STANDARD, window, cx);
                self.head(card, command, is_open, turned, cx)
            }
            Row::More { card, label } => self.part(card, cx).pb(px(4.0)).child(self.more(card, label, cx)),
            Row::Lines { card, place, lines: Chunk { text, marks } } => {
                let marks = marks.into_iter().map(|(range, mark)| (range, mark_style(mark)));
                let lines =
                    chunk_text(("lines", (card as u64) << 32 | place as u64), text, marks, self.wraps);
                self.part(card, cx).text_color(hex(terminal::QUIET)).child(lines)
            }
            Row::Cursor { card } => {
                let cursor = div().w(px(8.0)).h(scaled(16.0)).bg(hex(terminal::TEXT));
                // It starts visible, and stays so when motion is reduced.
                let blink = Animation::new(motion::BREATHE).repeat_synced().with_max_fps(20.0);
                let cursor = cursor.with_animation(("cursor", card), blink, |cursor, t| {
                    cursor.opacity(0.6 + 0.4 * (t * TAU).cos())
                });
                self.part(card, cx).py(px(2.0)).child(cursor)
            }
            Row::Foot { card } => {
                // Round corners need more height than there is, so the upper half is cut off.
                let edge = self.part(card, cx).absolute().bottom_0().h(px(2.0 * CORNER));
                let edge = edge.border_b_1().rounded_b(px(CORNER));
                div().relative().h(px(SPACE)).overflow_hidden().child(edge)
            }
        };
        motion::rise(div().w_full().px(px(12.0)), added).opacity(shown).child(row).into_any_element()
    }

    /// How far a new card has risen, and how far the row has faded in. Only the rows below the command
    /// fade in when a card is unfolded.
    fn arrival(&self, row: &Row, cx: &App) -> (f32, f32) {
        match *row {
            Row::Folder(_) => (1.0, 1.0),
            Row::Head { card, .. } => {
                let added = self.added.progress(card, cx);
                (added, added)
            }
            Row::More { card, .. } | Row::Lines { card, .. } | Row::Cursor { card } | Row::Foot { card } => {
                let added = self.added.progress(card, cx);
                (added, added.min(self.opened.progress(card, cx)))
            }
        }
    }

    /// A slice of a card, from its left edge to its right edge.
    fn part(&self, card: usize, cx: &App) -> Div {
        let (quiet, shown) = (hex(terminal::CARD_EDGE), hex(terminal::SHOWN_EDGE));
        let edge = match self.shown.cards.contains(&card) {
            true => mix(quiet, shown, self.shown.progress(card, cx)),
            false => quiet,
        };
        div().w_full().px(px(INSET)).bg(hex(terminal::CARD)).border_l_1().border_r_1().border_color(edge)
    }

    /// The command and how it went. A click folds the output. `turned` is how far the chevron points down.
    fn head(
        &self,
        card: usize,
        command: SharedString,
        is_open: Option<bool>,
        turned: f32,
        cx: &Context<Self>,
    ) -> Div {
        let session = self.app.read(cx).session();
        let Some(about) = session.and_then(|session| session.commands().nth(card)) else { return div() };
        let has_failed = !matches!(about.result, None | Some(CommandResult::Exit { code: 0, .. }));
        let sign = if has_failed { terminal::ERROR } else { terminal::PROMPT };
        let result = if has_failed { terminal::ERROR } else { terminal::QUIET };
        let time = (!about.is_quick()).then(|| result_text(about));
        let name = format!("card-{card}");
        let lit = hex(terminal::COMMAND);
        let chevron = is_open.map(|_| chevron(turned).group_hover(name.clone(), |icon| icon.text_color(lit)));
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
                    .w(scaled(20.0))
                    .h(scaled(20.0))
                    .justify_end()
                    .children(chevron),
            )
            .when_some(is_open, |head, is_open| {
                head.cursor_pointer()
                    .active(|head| head.opacity(0.7))
                    .on_mouse_down(MouseButton::Left, take_press)
                    .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                        pane.fold(card..card + 1, is_open, cx);
                    }))
            });
        let part =
            self.part(card, cx).pt(px(SPACE)).pb(px(6.0)).border_t_1().rounded_t(px(CORNER)).child(head);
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
            .active(|label| label.opacity(0.7))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.show_all(card, cx)))
            .child(label)
    }
}

/// It points right at 0 and down at 1.
fn chevron(turned: f32) -> Svg {
    let quiet = hex(terminal::QUIET);
    if turned == 1.0 {
        return icon(IconName::ChevronDown, 12.0, quiet);
    }
    icon(IconName::ChevronRight, 12.0, quiet)
        .with_transformation(Transformation::rotate(percentage(turned / 4.0)))
}

/// Shows while the mouse is on the command.
fn copy_button(
    card: usize,
    group: String,
    command: &Command,
    cx: &Context<OutputPane>,
) -> impl IntoElement + use<> {
    let call = command.call_id.clone();
    // Until the full output is loaded, the card has only a part of a long one.
    let label = match command.cut() {
        Some(_) => "Copy the command and the output shown",
        None => "Copy the command and its output",
    };
    let copy = cx.listener(move |pane: &mut OutputPane, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        let session = pane.app.read(cx).session();
        // The place, because some providers use a call id again.
        let command =
            session.and_then(|session| session.commands().nth(card)).filter(|one| one.call_id == call);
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
        .active(|button| button.bg(hex(terminal::BUTTON_EDGE)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, take_press)
        .on_click(copy)
        .tooltip(ui::tooltip(label))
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
