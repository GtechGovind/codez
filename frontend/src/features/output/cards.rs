//! The terminal: the turns of a session, each with a row for every command, and the box of an open one.

use std::f32::consts::TAU;

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, ElementId, FontWeight,
    HighlightStyle, Hsla, MouseButton, SharedString, Stateful, Window, component::scroll::ScrollableElement,
    div, list, prelude::*, px,
};

use super::{
    OutputPane,
    state::{Mark, Row, card_text, has_failed, result_text, time_of, turn_parts, turn_result},
    text::{Chunk, OUTPUT_TEXT, chunk_text},
};
use crate::{
    app::{AppState, Command, SessionState},
    theme::{TextStyles, colors, mix, motion, radius, tokens::scaled},
    ui::{self, IconName, icon, take_press},
};

/// From the edge of the panel to the turns, and to the right end of each row.
pub(super) const EDGE: f32 = 14.0;
/// From the edge of the panel to a row, and to the box of an open command, which is one shape with its row.
const ROW_EDGE: f32 = 6.0;
/// From the edge of the panel to the titles, and to the output below them.
const TEXT_LEFT: f32 = 34.0;
/// The title of a turn and of a command.
const TITLE: f32 = 13.0;
/// The quiet lines below the titles, and the time.
pub(super) const SMALL: f32 = 11.5;

/// The sign at the left of a row.
pub(super) enum Dot {
    Good,
    Bad,
    /// A background process that runs.
    Live,
    Quiet,
    Running,
}

/// One row of the list: a sign, a title, the command on one line, maybe a tag, and what stands at the right.
pub(super) struct Line {
    pub dot: Dot,
    pub title: SharedString,
    pub command: SharedString,
    pub tag: Option<&'static str>,
    pub right: AnyElement,
}

impl OutputPane {
    pub(super) fn terminal(&self, cx: &mut Context<Self>) -> Div {
        if self.log.rows.is_empty() {
            return empty(cx);
        }
        let rows = list(self.list.clone(), cx.processor(Self::row)).size_full().pt(px(4.0)).pb(px(14.0));
        div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.list)
    }

    fn row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.log.rows.get(index).cloned() else { return div().into_any_element() };
        let (added, shown) = self.arrival(&row, cx);
        let colors = colors(cx).clone();
        let row = match row {
            Row::Turn { turn, title, is_open } => {
                let head = self.turn_head(turn, title, is_open, cx);
                div().when(index > 0, |row| row.child(separator(cx))).child(head)
            }
            Row::Head { card, title, command, is_open } => {
                div().child(self.head(card, title, command, is_open, cx))
            }
            // The whole command stands where the row had its first line. A short one is still in the row.
            Row::Top { .. } => match self.log.rows.get(index + 1) {
                Some(Row::Command { .. }) => part(cx),
                _ => part(cx).child(divider(cx)),
            },
            Row::Command { text, .. } => part(cx)
                .text_code()
                .text_size(scaled(SMALL))
                .line_height(scaled(16.0))
                .text_color(colors.secondary)
                .child(text)
                .when(!matches!(self.log.rows.get(index + 1), Some(Row::Foot { .. })), |row| {
                    row.child(divider(cx))
                }),
            Row::Lines { card, place, lines: Chunk { text, marks } } => {
                let tints = [colors.done_text, colors.accent, colors.stop_text];
                let marks = marks.into_iter().map(move |(range, mark)| (range, mark_style(mark, tints)));
                let lines = chunk_text(
                    ("lines", (card as u64) << 32 | place as u64),
                    text,
                    marks,
                    self.wraps,
                    OUTPUT_TEXT,
                );
                part(cx).text_color(colors.secondary).child(lines)
            }
            Row::Cursor { card } => {
                let cursor = div().w(px(7.0)).h(scaled(14.0)).bg(colors.ink);
                // It starts visible, and stays so when motion is reduced.
                let blink = Animation::new(motion::BREATHE).repeat_synced().with_max_fps(20.0);
                let cursor = cursor.with_animation(("cursor", card), blink, |cursor, t| {
                    cursor.opacity(0.6 + 0.4 * (t * TAU).cos())
                });
                part(cx).py(px(3.0)).child(cursor)
            }
            Row::More { card, label } => part(cx).pt(px(4.0)).child(self.more(card, label, cx)),
            Row::Foot { .. } => div().pb(px(6.0)).child(part(cx).h(px(10.0)).rounded_b(radius::ROW)),
            Row::Extra { extra, .. } => {
                let previous = index.checked_sub(1).and_then(|previous| self.log.rows.get(previous));
                let follows_extra = matches!(previous, Some(Row::Extra { .. } | Row::ExtraOutput { .. }));
                div()
                    .when(index > 0 && !follows_extra, |row| row.child(separator(cx).mb(px(6.0))))
                    .child(self.extra_row(extra, cx))
            }
            Row::ExtraOutput { extra } => self.extra_output(extra, cx),
        };
        motion::rise(div().w_full(), added).opacity(shown).child(row).into_any_element()
    }

    /// How far a new row has risen, and how far it has faded in. Only the rows below a command fade in when
    /// it opens, and the commands of a turn when the turn opens.
    fn arrival(&self, row: &Row, cx: &App) -> (f32, f32) {
        match *row {
            Row::Turn { .. } | Row::Extra { .. } | Row::ExtraOutput { .. } => (1.0, 1.0),
            Row::Head { card, .. } => {
                let added = self.added.progress(card, cx);
                (added, added.min(self.unfolded.progress(card, cx)))
            }
            Row::Top { card }
            | Row::Command { card, .. }
            | Row::Lines { card, .. }
            | Row::Cursor { card }
            | Row::More { card, .. }
            | Row::Foot { card } => {
                let added = self.added.progress(card, cx);
                let opened = self.opened.progress(card, cx).min(self.unfolded.progress(card, cx));
                (added, added.min(opened))
            }
        }
    }

    /// The message that started a turn, what its commands did, and a click folds it.
    fn turn_head(
        &self,
        turn: usize,
        title: SharedString,
        is_open: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let colors = colors(cx);
        let session = self.app.read(cx).session();
        let cards = self.log.turns().get(turn).map(|turn| turn.cards.clone()).unwrap_or_default();
        let commands: Vec<&Command> = match session {
            Some(session) => session.commands().skip(cards.start).take(cards.len()).collect(),
            None => Vec::new(),
        };
        let time = commands.first().and_then(|command| command.started).and_then(time_of);
        let parts = turn_parts(&commands, is_open, time);
        let entry = self.log.turns().get(turn).map(|turn| turn.entry);
        let right = match (is_open, entry) {
            (true, Some(entry)) => div().child(self.to_chat(("turn-chat", turn), "↩ in chat", entry, cx)),
            (true, None) => div(),
            (false, _) => div().child(turn_result(&commands)),
        };
        let chevron = if is_open { IconName::ChevronDown } else { IconName::ChevronRight };
        let first = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(scaled(TITLE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.ink)
                    .child(title),
            )
            .child(right.flex_none().text_size(scaled(SMALL)).text_color(colors.faint))
            .child(icon(chevron, 11.0, colors.faint));
        let second = div().mt(px(2.0)).truncate().text_size(scaled(SMALL)).text_color(colors.faint).children(
            parts.into_iter().map(|(text, is_bad)| {
                div().when(is_bad, |part| part.text_color(colors.stop_text)).child(text)
            }),
        );
        div()
            .id(("turn", turn))
            .px(px(EDGE))
            .pt(px(12.0))
            .pb(px(8.0))
            .cursor_pointer()
            .active(|head| head.opacity(0.7))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.toggle_turn(turn, cx)))
            .child(first)
            .child(second.flex().whitespace_nowrap().overflow_hidden())
    }

    /// A command: how it went, what it did and the command. A click opens its output.
    fn head(
        &self,
        card: usize,
        title: SharedString,
        command: SharedString,
        is_open: Option<bool>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let session = self.app.read(cx).session();
        let Some(about) = session.and_then(|session| session.commands().nth(card)) else {
            return div().id(("head", card));
        };
        let colors = colors(cx);
        let group: SharedString = format!("row-{card}").into();
        let (dot, right) = match about.result {
            None if about.is_quick() => (Dot::Running, div().into_any_element()),
            None => (Dot::Running, stop_pill(card, about, session, cx).into_any_element()),
            Some(_) => {
                let dot = if has_failed(about) { Dot::Bad } else { Dot::Good };
                (dot, self.time_and_copy(card, about, group.clone(), cx).into_any_element())
            }
        };
        let line = Line { dot, title, command, tag: None, right };
        let shown = match self.shown.cards.contains(&card) {
            true => mix(colors.fill.opacity(0.0), colors.fill, self.shown.progress(card, cx)),
            false => colors.fill.opacity(0.0),
        };
        let row = line_row(("head", card), group, line, cx).bg(shown);
        let row = row.when(is_open == Some(true), |row| row.pb_0().rounded_b_none().bg(colors.group));
        row.when_some(is_open, |head, is_open| {
            head.cursor_pointer()
                .on_mouse_down(MouseButton::Left, take_press)
                .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.toggle_card(card, is_open, cx)))
        })
    }

    /// The time, and in its place while the mouse is on the row, Copy.
    fn time_and_copy(
        &self,
        card: usize,
        command: &Command,
        group: SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let time_color = if has_failed(command) { colors.stop_text } else { colors.faint };
        let call = command.call_id.clone();
        // Until the full output is loaded, the box has only a part of a long one.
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
        let time = div().text_color(time_color).group_hover(group.clone(), |time| time.opacity(0.0));
        let entry = self.log.turn_of(card).and_then(|turn| self.log.turns().get(turn)).map(|turn| turn.entry);
        let actions = div()
            .absolute()
            .right_0()
            .flex()
            .whitespace_nowrap()
            .text_color(colors.secondary)
            .opacity(0.0)
            .group_hover(group, |actions| actions.opacity(1.0))
            .child(action(("copy", card), "Copy", cx).tooltip(ui::tooltip(label)).on_click(copy))
            .when_some(entry, |actions, entry| {
                actions.child("\u{a0}·\u{a0}").child(self.to_chat(("card-chat", card), "↩ chat", entry, cx))
            });
        div()
            .relative()
            .flex()
            .flex_none()
            .justify_end()
            .child(time.child(result_text(command)))
            .child(actions)
    }

    /// A word that scrolls the chat to the message of a turn. The click goes no further, so the row under it
    /// stays as it is.
    fn to_chat(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        entry: usize,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        action(id, label, cx).tooltip(ui::tooltip("Show the message in the chat")).on_click(cx.listener(
            move |pane, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                pane.app.update(cx, |app, cx| app.show_in_chat(entry, cx));
            },
        ))
    }

    fn more(&self, card: usize, label: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (faint, ink) = (colors(cx).faint, colors(cx).ink);
        div()
            .id(("more", card))
            .text_size(scaled(SMALL))
            .text_color(faint)
            .cursor_pointer()
            .hover(move |label| label.text_color(ink))
            .active(|label| label.opacity(0.7))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.show_all(card, cx)))
            .child(format!("{label} ›"))
    }
}

/// The row of a command, or of something the user or a background process ran. The right part stands where
/// the time is, and gets the height of the title.
pub(super) fn line_row(id: impl Into<ElementId>, group: SharedString, line: Line, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.group;
    let tag = line.tag.map(|tag| {
        div()
            .flex_none()
            .px(px(8.0))
            .h(scaled(18.0))
            .flex()
            .items_center()
            .rounded(radius::PILL)
            .bg(colors.fill)
            .text_size(scaled(11.0))
            .text_color(colors.secondary)
            .child(tag)
    });
    let text = div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_size(scaled(TITLE))
                .line_height(scaled(18.0))
                .text_color(colors.soft)
                .child(line.title),
        )
        .when(!line.command.is_empty(), |text| {
            text.child(
                div()
                    .truncate()
                    .text_code()
                    .text_size(scaled(SMALL))
                    .line_height(scaled(16.0))
                    .text_color(colors.faint)
                    .child(line.command),
            )
        });
    div()
        .id(id)
        .group(group)
        .flex()
        .items_start()
        .gap(px(8.0))
        .mx(px(ROW_EDGE))
        .pl(px(12.0))
        .pr(px(8.0))
        .py(px(6.0))
        .rounded(radius::ROW)
        .hover(move |row| row.bg(hovered))
        .child(div().flex().flex_none().items_center().h(scaled(18.0)).child(dot(line.dot, cx)))
        .child(text)
        .children(tag)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(scaled(18.0))
                .text_size(scaled(SMALL))
                .child(line.right),
        )
}

fn dot(dot: Dot, cx: &App) -> AnyElement {
    let colors = colors(cx);
    let color = match dot {
        Dot::Running => return ui::spinner("terminal-running", 10.0, colors.secondary).into_any_element(),
        Dot::Good => colors.done,
        Dot::Bad => colors.stop_text,
        Dot::Live => colors.accent,
        Dot::Quiet => colors.faint,
    };
    div().size(px(8.0)).rounded_full().bg(color).into_any_element()
}

/// A word at the right of a row, which shows while the mouse is on the row.
pub(super) fn hover_action(
    id: impl Into<ElementId>,
    label: &'static str,
    group: SharedString,
    cx: &App,
) -> Stateful<Div> {
    let (quiet, ink) = (colors(cx).secondary, colors(cx).ink);
    div()
        .id(id)
        .absolute()
        .right_0()
        .text_color(quiet)
        .opacity(0.0)
        .group_hover(group, |action| action.opacity(1.0))
        .hover(move |action| action.text_color(ink))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, take_press)
        .child(label)
}

/// A word that does something when clicked.
fn action(id: impl Into<ElementId>, label: &'static str, cx: &App) -> Stateful<Div> {
    let ink = colors(cx).ink;
    div()
        .id(id)
        .hover(move |action| action.text_color(ink))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, take_press)
        .child(label)
}

/// `Stop · 0:14` on the row of the running command. It stops the task, and the command with it.
/// The place of the command is in the id, because tools can run side by side.
fn stop_pill(
    card: usize,
    command: &Command,
    session: Option<&SessionState>,
    cx: &Context<OutputPane>,
) -> Stateful<Div> {
    let is_stopping = session.is_some_and(SessionState::is_stopping);
    let label = match is_stopping {
        true => "Stopping…".to_owned(),
        false => format!("Stop · {}", result_text(command)),
    };
    pill(("stop-command", card), label, cx).when(is_stopping, |pill| pill.opacity(0.5)).on_click(cx.listener(
        |pane, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            pane.app.update(cx, AppState::stop);
        },
    ))
}

/// A quiet round button at the right of a row.
pub(super) fn pill(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let (pressed, hovered) = (colors.line, mix(colors.fill, colors.line, 0.5));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(px(22.0))
        .px(px(10.0))
        .rounded(radius::PILL)
        .bg(colors.fill)
        .text_size(scaled(SMALL))
        .text_color(colors.soft)
        .cursor_pointer()
        .hover(move |pill| pill.bg(hovered))
        .active(move |pill| pill.bg(pressed))
        .on_mouse_down(MouseButton::Left, take_press)
        .child(label.into())
}

/// A slice of the box of an open command, from its left edge to its right edge.
fn part(cx: &App) -> Div {
    div().mx(px(ROW_EDGE)).pl(px(TEXT_LEFT - ROW_EDGE)).pr(px(EDGE - ROW_EDGE)).bg(colors(cx).group)
}

/// Between a command and its output.
fn divider(cx: &App) -> Div {
    div().py(px(8.0)).child(div().h(px(1.0)).bg(colors(cx).hairline))
}

/// The box of the output of something the user or a background process ran.
pub(super) fn output_box(text: String, cx: &App) -> Div {
    let colors = colors(cx);
    div()
        .mx(px(ROW_EDGE))
        .mb(px(6.0))
        .pl(px(TEXT_LEFT - ROW_EDGE))
        .pr(px(EDGE - ROW_EDGE))
        .py(px(8.0))
        .rounded(radius::ROW)
        .bg(colors.group)
        .text_code()
        .text_size(scaled(OUTPUT_TEXT.0))
        .line_height(scaled(OUTPUT_TEXT.1))
        .text_color(colors.secondary)
        .child(text)
}

/// The line between turns.
fn separator(cx: &App) -> Div {
    div().mx(px(EDGE)).h(px(1.0)).bg(colors(cx).hairline)
}

/// Before the first command.
fn empty(cx: &App) -> Div {
    let colors = colors(cx);
    let sign = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(40.0))
        .rounded(px(10.0))
        .bg(colors.fill)
        .text_code()
        .text_color(colors.secondary)
        .child("❯_");
    let quiet = |text: &'static str| div().text_caption().text_color(colors.faint).child(text);
    div()
        .flex()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .px(px(24.0))
        .pb(px(40.0))
        .text_center()
        .debug_selector(|| "terminal-empty".into())
        .child(sign)
        .child(
            div()
                .mt(px(14.0))
                .mb(px(6.0))
                .text_size(scaled(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.ink)
                .child("No commands yet"),
        )
        .child(quiet("Commands Codez runs show here,"))
        .child(quiet("grouped by the message that ran them."))
}

/// `tints` are for good, for a path and for bad.
fn mark_style(mark: Mark, [good, path, bad]: [Hsla; 3]) -> HighlightStyle {
    let color = match mark {
        Mark::Good => good,
        Mark::Path => path,
        Mark::Bad => bad,
    };
    HighlightStyle { color: Some(color), ..HighlightStyle::default() }
}
