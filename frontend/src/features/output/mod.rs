//! Story F5: see command output.

pub mod state;
pub mod text;

use std::{ops::Range, time::Instant};

use gpui_kit::{
    AnimationExt, App, ClickEvent, ClipboardItem, Context, Div, Entity, FontWeight, SharedString, Stateful,
    UniformListScrollHandle, Window,
    base::SelectableText,
    component::{scroll::ScrollableElement, tooltip::Tooltip},
    div,
    prelude::*,
    px, uniform_list,
};

use crate::{
    app::{AppEvent, AppState, Command, SessionState},
    features::session::plain_words::useful_line,
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui::{self, Button, ButtonStyle, IconName, icon, round_button},
};
use state::{Change, OutputState, Tab, result_text, size_note, text_of};
use text::OutputText;

const PADDING: f32 = 14.0;
/// A longer command scrolls, so that the output keeps its room.
const COMMAND_HEIGHT: f32 = 160.0;
/// A command up to this many characters needs no folding.
const SHORT_COMMAND: usize = 40;

pub struct OutputPane {
    app: Entity<AppState>,
    state: OutputState,
    pub text: OutputText,
    /// Only the first line of the command is shown.
    is_command_folded: bool,
    commands_scroll: UniformListScrollHandle,
}

impl OutputPane {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&app, |pane, _, event, cx| {
            if let AppEvent::ShowCommand(command) = event {
                pane.pick(*command, cx);
            }
        })
        .detach();
        Self {
            app,
            state: OutputState::default(),
            text: OutputText::new(window, cx),
            is_command_folded: false,
            commands_scroll: UniformListScrollHandle::new(),
        }
    }

    /// Puts what is new in the text area.
    fn update_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.tab != Tab::Output {
            return;
        }
        let app = self.app.read(cx);
        let Some(session) = app.session() else { return };
        let change = self.state.update(session);
        if change == Change::Nothing {
            return;
        }
        let command = self.state.shown(session).and_then(|index| session.commands().nth(index));
        let text = command.map(text_of).unwrap_or_default();
        let is_running = command.is_some_and(|command| command.result.is_none());
        match change {
            Change::Command => self.text.show(text, is_running, window, cx),
            _ => self.text.follow(text, window, cx),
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

    fn copy(&self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.app.update(cx, |app, cx| app.toast_success("Copied", cx));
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

    /// The way back from an older command.
    fn newest_link(&self, session: &SessionState, cx: &Context<Self>) -> Option<impl IntoElement> {
        let is_needed = self.state.tab == Tab::Output && !self.state.is_newest(session);
        let follow = cx.listener(|pane: &mut Self, _: &ClickEvent, _, cx| {
            pane.state.follow_newest();
            cx.notify();
        });
        let link = Button::new("newest", "Newest command", ButtonStyle::Link).small();
        is_needed.then(|| link.on_click(follow))
    }

    fn output(&self, session: &SessionState, text: impl IntoElement, cx: &Context<Self>) -> Div {
        let page = div().flex().flex_col().flex_1().min_h_0();
        let Some(place) = self.state.shown(session) else {
            return page.px(px(PADDING)).child(note("No commands yet", cx));
        };
        let Some(command) = session.commands().nth(place) else { return page };
        let text = match command.result {
            _ if !self.text.text.is_empty() => text.into_any_element(),
            None => empty(note("Nothing printed yet", cx)).into_any_element(),
            Some(_) => empty(note("It printed nothing.", cx)).into_any_element(),
        };
        let output = div()
            .flex_1()
            .min_h_0()
            .mx(px(PADDING))
            .mb(px(PADDING))
            .pl(px(4.0))
            .py(px(2.0))
            .rounded(radius::ROW)
            .bg(colors(cx).group)
            .child(text);
        page.child(self.heading(command, cx))
            .child(self.tools(place, command, cx))
            .child(output)
            .children(self.other_commands(session, cx))
    }

    /// The shown command, with Stop or how it ended.
    fn heading(&self, command: &Command, cx: &Context<Self>) -> Div {
        let text = command.text.trim();
        let can_fold = text.lines().count() > 1 || text.chars().count() > SHORT_COMMAND;
        let is_folded = can_fold && self.is_command_folded;
        let fold = can_fold.then(|| {
            let name = if is_folded { IconName::ChevronRight } else { IconName::ChevronDown };
            let toggle = cx.listener(|pane, _: &ClickEvent, _, cx| {
                pane.is_command_folded ^= true;
                cx.notify();
            });
            let chevron = icon(name, 12.0, colors(cx).secondary);
            let button = div().id("fold-command").flex_none().cursor_pointer().py(px(8.0)).pr(px(8.0));
            button.child(chevron).on_click(toggle)
        });
        let line = || div().flex_1().min_w_0().py(px(4.0)).text_code().font_weight(FontWeight::MEDIUM);
        let command_text = if is_folded {
            line().truncate().child(useful_line(text)).into_any_element()
        } else {
            let text = SelectableText::new("command-text", text.replace('\t', "    "));
            line().id("command").max_h(px(COMMAND_HEIGHT)).overflow_y_scroll().child(text).into_any_element()
        };
        let stop = command.result.is_none().then(|| self.stop_button(cx));
        div()
            .flex()
            .flex_none()
            .items_start()
            .min_h(px(28.0))
            .px(px(PADDING))
            .children(fold)
            .child(command_text)
            .child(self.copy_button("copy-command", "Copy the command", command.text.clone(), cx).ml(px(8.0)))
            .child(status(command, cx).ml(px(8.0)).py(px(5.0)))
            .children(stop)
    }

    /// Stops the task, and the command with it.
    fn stop_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let hovered = colors(cx).fill;
        div()
            .id("stop-command")
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.0))
            .ml(px(8.0))
            .px(px(11.0))
            .rounded(radius::PILL)
            .border_1()
            .border_color(colors(cx).line)
            .text_caption()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors(cx).stop_text)
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .on_click(cx.listener(|pane, _: &ClickEvent, _, cx| pane.app.read(cx).stop()))
            .child("Stop")
    }

    fn copy_button(
        &self,
        id: &'static str,
        tooltip: &'static str,
        text: String,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        round_button(id, IconName::Copy, cx)
            .size(px(28.0))
            .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| pane.copy(text.clone(), cx)))
    }

    /// How much of the output is shown, wrapping, and copying it.
    fn tools(&self, place: usize, command: &Command, cx: &Context<Self>) -> Div {
        let bar = div().flex().flex_none().items_center().gap(px(4.0)).min_h(px(32.0)).px(px(PADDING));
        if self.text.text.is_empty() {
            return bar;
        }
        let show_all = command.cut().map(|_| {
            let load = cx.listener(move |pane: &mut Self, _: &ClickEvent, _, cx| {
                pane.app.update(cx, |app, cx| app.load_full_output(place, cx));
            });
            Button::new("show-all", "Show all", ButtonStyle::Link).small().on_click(load)
        });
        let wraps = self.text.wraps;
        let wrap = round_button("wrap", IconName::TextWrap, cx)
            .size(px(28.0))
            .when(wraps, |button| button.bg(colors(cx).fill))
            .tooltip(move |window, cx| {
                Tooltip::new(if wraps { "Do not wrap long lines" } else { "Wrap long lines" })
                    .build(window, cx)
            })
            .on_click(cx.listener(|pane, _: &ClickEvent, window, cx| {
                pane.text.toggle_wrap(window, cx);
                cx.notify();
            }));
        let copy = round_button("copy-output", IconName::Copy, cx)
            .size(px(28.0))
            .tooltip(|window, cx| Tooltip::new("Copy the output").build(window, cx))
            .on_click(cx.listener(|pane, _: &ClickEvent, _, cx| pane.copy(pane.text.text.clone(), cx)));
        bar.child(note(size_note(command, self.text.line_count), cx).min_w_0().truncate())
            .children(show_all)
            .child(div().flex_1())
            .child(wrap)
            .child(copy)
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

/// The line that says what it is about.
fn command_text(command: &Command) -> Div {
    div().flex_1().min_w_0().truncate().text_code().child(useful_line(&command.text))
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

fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_caption().text_color(colors(cx).secondary).child(text.into())
}

fn empty(note: Div) -> Div {
    div().px(px(10.0)).py(px(8.0)).child(note)
}

impl Render for OutputPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_text(window, cx);
        let text = self.text.element(cx);
        let session = self.app.read(cx).session();
        let newest = session.and_then(|session| self.newest_link(session, cx));
        let content = session.map(|session| match self.state.tab {
            Tab::Output => self.output(session, text, cx),
            Tab::AllCommands => self.all_commands(session, cx),
        });
        let top = div().flex().flex_none().flex_wrap().items_center().gap(px(12.0)).p(px(PADDING));
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(top.child(self.tabs(cx)).children(newest))
            .children(content)
            .with_animation("slide-in", motion::gentle(), |pane, t| {
                pane.left(px(32.0 * (1.0 - t))).opacity(t)
            })
    }
}
