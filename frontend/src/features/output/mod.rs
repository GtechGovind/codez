//! Story F5: see command output.

pub mod state;

use std::{ops::Range, time::Instant};

use gpui_kit::{
    AnimationExt, App, ClickEvent, Context, Div, DragMoveEvent, EmptyView, Entity, FontWeight,
    HighlightStyle, ListHorizontalSizingBehavior, MouseButton, SharedString, Stateful, StyledText,
    UniformListScrollHandle, Window,
    component::scroll::{ScrollableElement, ScrollbarAxis},
    div,
    prelude::*,
    px, uniform_list,
};

use crate::{
    app::{AppState, Command, SessionState},
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui,
};
use state::{OutputState, Tab, Verdict, result_text, verdict};

const MIN_WIDTH: f32 = 280.0;
/// The pane takes at most this much of the window.
const MAX_SHARE: f32 = 0.6;
const PADDING: f32 = 14.0;

pub struct OutputPane {
    app: Entity<AppState>,
    state: OutputState,
    scroll: UniformListScrollHandle,
    commands_scroll: UniformListScrollHandle,
    is_resizing: bool,
}

/// What is dragged to change the width.
struct LeftEdge;

impl OutputPane {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self {
            app,
            state: OutputState::default(),
            scroll: UniformListScrollHandle::new(),
            commands_scroll: UniformListScrollHandle::new(),
            is_resizing: false,
        }
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.state.tab = tab;
        if tab == Tab::AllCommands {
            self.commands_scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    fn pick(&mut self, command: usize, cx: &mut Context<Self>) {
        if let Some(session) = self.app.read(cx).session() {
            self.state.pick(session, command);
            cx.notify();
        }
    }

    fn resize(&mut self, drag: &DragMoveEvent<LeftEdge>, window: &mut Window, cx: &mut Context<Self>) {
        let widest = (f32::from(window.viewport_size().width) * MAX_SHARE).max(MIN_WIDTH);
        let width = f32::from(drag.bounds.right() - drag.event.position.x).clamp(MIN_WIDTH, widest);
        self.is_resizing = true;
        self.app.update(cx, |app, cx| {
            app.preferences.output_pane_width = width;
            cx.notify();
        });
    }

    /// The width is saved once, when the drag ends.
    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_resizing) {
            self.app.update(cx, |app, cx| app.save_preferences(|_| {}, cx));
        }
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement {
        let pane = cx.entity();
        let selected = usize::from(self.state.tab == Tab::AllCommands);
        let select = move |index, _: &mut Window, cx: &mut App| {
            let tab = if index == 0 { Tab::Output } else { Tab::AllCommands };
            pane.update(cx, |pane, cx| pane.show_tab(tab, cx));
        };
        let labels = vec!["Output".into(), "All commands".into()];
        div().flex().flex_none().child(ui::segmented("output-tabs", labels, selected, select, cx))
    }

    fn output(&self, session: &SessionState, cx: &Context<Self>) -> Div {
        let page = div().flex().flex_col().flex_1().min_h_0();
        let shown = self.state.shown(session);
        let Some(command) = shown.and_then(|index| session.commands().nth(index)) else {
            return page.px(px(PADDING)).child(note("No commands yet", cx));
        };
        let text = match command.result {
            None => note("The output shows when the command finishes.", cx).into_any_element(),
            Some(_) if self.state.lines.is_empty() => note("It printed nothing.", cx).into_any_element(),
            Some(_) => self.lines(cx).into_any_element(),
        };
        let output = div()
            .flex_1()
            .min_h_0()
            .mx(px(PADDING))
            .mb(px(PADDING))
            .px(px(PADDING))
            .py(px(10.0))
            .rounded(radius::ROW)
            .bg(colors(cx).group)
            .child(text);
        page.child(heading(command, cx)).child(output).children(self.other_commands(session, cx))
    }

    fn lines(&self, cx: &Context<Self>) -> impl IntoElement {
        let draw = |pane: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
            pane.state.lines[range].iter().map(|text| line(text.clone().into(), cx)).collect::<Vec<_>>()
        };
        let lines = uniform_list("output-lines", self.state.lines.len(), cx.processor(draw))
            .with_width_from_item(self.state.longest_line())
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .track_scroll(&self.scroll)
            .size_full();
        div().relative().size_full().child(lines).scrollbar(&self.scroll, ScrollbarAxis::Both)
    }

    fn other_commands(&self, session: &SessionState, cx: &Context<Self>) -> Option<impl IntoElement> {
        let others = self.state.others(session);
        let rows: Vec<_> = others
            .into_iter()
            .filter_map(|index| Some(self.command_row(index, session.commands().nth(index)?, cx)))
            .collect();
        let bar = div().flex().flex_col().flex_none().px(px(PADDING - 8.0)).py(px(6.0));
        (!rows.is_empty()).then(|| bar.border_t_1().border_color(colors(cx).line).children(rows))
    }

    fn all_commands(&self, session: &SessionState, cx: &Context<Self>) -> Div {
        let page = div().relative().flex_1().min_h_0().px(px(PADDING - 8.0)).pb(px(PADDING));
        let count = session.commands().count();
        if count == 0 {
            return page.px(px(PADDING)).child(note("No commands yet", cx));
        }
        let draw = |pane: &mut Self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>| {
            let Some(session) = pane.app.read(cx).session() else { return Vec::new() };
            let commands = session.commands().skip(range.start);
            range.zip(commands).map(|(index, command)| pane.command_row(index, command, cx)).collect()
        };
        let rows = uniform_list("all-commands", count, cx.processor(draw))
            .track_scroll(&self.commands_scroll)
            .size_full();
        page.child(rows).vertical_scrollbar(&self.commands_scroll)
    }

    /// A click shows its output.
    fn command_row(&self, index: usize, command: &Command, cx: &Context<Self>) -> Stateful<Div> {
        let fill = colors(cx).fill;
        div()
            .id(("command", index))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .w_full()
            .h(scaled(24.0))
            .px(px(8.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .hover(move |row| row.bg(fill))
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.pick(index, cx)))
            .child(command_text(command))
            .child(status(command, cx))
    }
}

/// The shown command, with Stop or how it ended.
fn heading(command: &Command, cx: &App) -> Div {
    let end = match command.result {
        None => ui::coming_soon("stop-command", stop_button(cx)).flex_none().into_any_element(),
        Some(_) => status(command, cx).into_any_element(),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .min_h(px(28.0))
        .px(px(PADDING))
        .mb(px(12.0))
        .child(command_text(command).font_weight(FontWeight::MEDIUM))
        .child(end)
}

fn stop_button(cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(28.0))
        .px(px(11.0))
        .rounded(radius::PILL)
        .border_1()
        .border_color(colors(cx).line)
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors(cx).stop_text)
        .child("Stop command")
}

/// Its first line.
fn command_text(command: &Command) -> Div {
    let text = command.text.lines().next().unwrap_or_default().to_owned();
    div().flex_1().min_w_0().truncate().text_code().child(text)
}

/// How it ended, or how long it runs.
fn status(command: &Command, cx: &App) -> Div {
    let running = || {
        let seconds = command.started.map_or(0, |started| (Instant::now() - started).as_secs());
        format!("{}:{:02}", seconds / 60, seconds % 60)
    };
    let text = result_text(command).unwrap_or_else(running);
    div().flex_none().text_caption().text_color(colors(cx).secondary).child(text)
}

fn line(text: SharedString, cx: &App) -> Div {
    let mark = verdict(&text).map(|(word, verdict)| {
        let color = match verdict {
            Verdict::Good => colors(cx).done_text,
            Verdict::Bad => colors(cx).stop_text,
        };
        (word, HighlightStyle { color: Some(color), ..HighlightStyle::default() })
    });
    let text = StyledText::new(text).with_highlights(mark);
    div().h(scaled(19.75)).line_height(scaled(19.75)).text_code().whitespace_nowrap().child(text)
}

fn note(text: &'static str, cx: &App) -> Div {
    div().text_caption().text_color(colors(cx).secondary).child(text)
}

impl Render for OutputPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.clone();
        let session = app.read(cx).session();
        if session.is_some_and(|session| self.state.read_lines(session)) {
            self.scroll = UniformListScrollHandle::new();
        }
        let content = session.map(|session| match self.state.tab {
            Tab::Output => self.output(session, cx),
            Tab::AllCommands => self.all_commands(session, cx),
        });
        let edge = div()
            .id("left-edge")
            .absolute()
            .left_0()
            .top_0()
            .h_full()
            .w(px(6.0))
            .cursor_col_resize()
            .on_drag(LeftEdge, |_, _, _, cx| cx.new(|_| EmptyView));
        let pane = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(div().flex_none().p(px(PADDING)).child(self.tabs(cx)))
            .children(content)
            .with_animation("slide-in", motion::gentle(), |pane, t| {
                pane.left(px(32.0 * (1.0 - t))).opacity(t)
            });
        div()
            .relative()
            .size_full()
            .on_drag_move(cx.listener(Self::resize))
            .capture_any_mouse_up(cx.listener(|pane, _, _, cx| pane.end_resize(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|pane, _, _, cx| pane.end_resize(cx)))
            .child(pane)
            .child(edge)
    }
}
