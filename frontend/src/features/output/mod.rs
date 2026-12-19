//! Story F5: the side panel, with the terminal of a session and the files that Codez wrote.

mod background;
mod cards;
mod files;
mod runs;
pub mod state;
pub mod text;

pub(crate) use files::opens_as_program;

use std::{
    collections::HashSet,
    ops::Range,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, ClickEvent, ClipboardItem, Context, Div, Entity, FollowMode, FontWeight, Hsla, ListAlignment,
    ListOffset, ListState, MouseButton, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::{
    app::{AppEvent, AppState, SessionState},
    theme::{
        TextStyles, colors, mix, motion, radius,
        tokens::{hex, terminal},
    },
    title_bar::HEADER_HEIGHT,
    ui::{self, IconName, SegmentColors, icon, take_press},
};
use files::Files;
use runs::Runs;
use state::{Log, Tab, whole_text};
use text::OVERDRAW;

pub struct OutputPane {
    app: Entity<AppState>,
    tab: Tab,
    pub log: Log,
    /// The rows of the log. It follows the end, unless the user scrolled up to read.
    pub list: ListState,
    wraps: bool,
    /// The commands that the user clicked in the chat.
    shown: Moment,
    /// The cards that were unfolded last.
    opened: Moment,
    /// The cards that came last.
    added: Moment,
    /// When the last task started. A new one takes the terminal back to its end.
    task: Option<Instant>,
    files: Files,
    /// The background processes that show the end of their output.
    opened_processes: HashSet<usize>,
    /// What the user ran from a reply.
    runs: Runs,
}

/// The colours of the bar: the terminal is dark in both themes, a file is a page.
struct BarColors {
    line: Hsla,
    control: Hsla,
    raised: Hsla,
    text: Hsla,
    quiet: Hsla,
    hovered: Hsla,
    pressed: Hsla,
}

/// What happened to some cards, and shows for a short time. It is kept here and not in the rows, because
/// the list forgets a row that is off the screen.
#[derive(Debug, Clone)]
struct Moment {
    cards: Range<usize>,
    started: Instant,
    time: Duration,
}

impl Moment {
    fn new(cards: Range<usize>, time: Duration, cx: &App) -> Self {
        let time = if cx.reduce_motion() { Duration::ZERO } else { time };
        Self { cards, started: cx.background_executor().now(), time }
    }

    /// From 0 to 1. A card that it is not about is always at 1.
    fn progress(&self, card: usize, cx: &App) -> f32 {
        match self.cards.contains(&card) && self.is_running(cx) {
            true => {
                let passed = cx.background_executor().now() - self.started;
                motion::ease(passed.as_secs_f32() / self.time.as_secs_f32())
            }
            false => 1.0,
        }
    }

    fn is_running(&self, cx: &App) -> bool {
        !self.cards.is_empty() && cx.background_executor().now() - self.started < self.time
    }
}

impl OutputPane {
    pub fn new(app: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&app, |pane, _, event, cx| match event {
            AppEvent::ShowCommands(commands) => pane.show_commands(commands.clone(), cx),
            AppEvent::ShowFile(name) => {
                pane.tab = Tab::Files;
                pane.files.pick(name.clone());
                cx.notify();
            }
            AppEvent::ShowFileAt(path, line) => {
                pane.tab = Tab::Files;
                let folder = pane.app.read(cx).session().map(|session| session.info.folder.clone());
                pane.files.pick_at(path.clone(), *line, folder.as_deref());
                cx.notify();
            }
            AppEvent::RunInTerminal(command) => pane.run_command(command.clone(), cx),
            _ => {}
        })
        .detach();
        let nothing = Moment::new(0..0, Duration::ZERO, cx);
        Self {
            app,
            tab: Tab::default(),
            log: Log::default(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all(),
            wraps: true,
            shown: nothing.clone(),
            opened: nothing.clone(),
            added: nothing,
            task: None,
            files: Files::default(),
            opened_processes: HashSet::new(),
            runs: Runs::default(),
        }
    }

    fn show_commands(&mut self, commands: Range<usize>, cx: &mut Context<Self>) {
        self.tab = Tab::Terminal;
        self.update_terminal(cx);
        self.fold(commands.clone(), false, cx);
        if let Some(item_ix) = self.log.row_of(commands.start) {
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.0) });
        }
        self.shown = Moment::new(commands, motion::GENTLE, cx);
        cx.notify();
    }

    /// Puts what is new in the terminal.
    fn update_terminal(&mut self, cx: &Context<Self>) {
        let app = self.app.clone();
        let Some(session) = app.read(cx).session() else { return };
        let is_other = !self.log.is_of(&session.info.id);
        let task = session.task.as_ref().map(|task| task.started);
        let is_new_task = task.is_some() && task != self.task;
        self.task = task.or(self.task);
        let known = self.log.card_count();
        if let Some(change) = self.log.update(session) {
            // Rows that only changed keep their place, so what the user reads does not move.
            let both = change.old.len().min(change.count);
            self.list.splice(change.old.start + both..change.old.end, change.count - both);
            self.list.remeasure_items(change.old.start..change.old.start + change.count);
        }
        let count = self.log.card_count();
        if !is_other && count > known {
            self.added = Moment::new(known..count, motion::GENTLE, cx);
        }
        if is_other {
            self.opened_processes.clear();
        }
        if is_other || is_new_task {
            self.shown.cards = 0..0;
            self.list.set_follow_mode(FollowMode::Tail);
        }
    }

    /// Leaves only the line of these commands, or shows their output again.
    fn fold(&mut self, places: Range<usize>, is_folded: bool, cx: &mut Context<Self>) {
        if !is_folded {
            // The list would go to its end, away from the command.
            self.list.pause_following_tail();
        }
        if !is_folded && places.clone().any(|place| self.log.is_folded(place)) {
            self.opened = Moment::new(places.clone(), motion::STANDARD, cx);
        }
        self.log.fold(places, is_folded);
        cx.notify();
    }

    /// Shows every line of a command, also those that the backend left out.
    fn show_all(&mut self, place: usize, cx: &mut Context<Self>) {
        self.list.pause_following_tail();
        self.log.show_all(place);
        self.app.update(cx, |app, cx| app.load_full_output(place, cx));
        cx.notify();
    }

    fn copy(&self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.app.update(cx, |app, cx| app.toast_success("Copied", cx));
    }

    /// `page` is how far the pane has turned from the terminal at 0 to a page at 1.
    fn bar(&self, page: f32, cx: &Context<Self>) -> Div {
        let colors = BarColors::terminal().mix(BarColors::page(cx), page);
        let is_running =
            self.app.read(cx).session().is_some_and(|session| session.running_command().is_some());
        let is_terminal = self.tab == Tab::Terminal;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(HEADER_HEIGHT))
            .pl(px(10.0))
            .pr(px(12.0))
            .border_b_1()
            .border_color(colors.line)
            .child(self.tabs(&colors, cx))
            .child(div().flex_1())
            .when(is_terminal, |bar| {
                let copy = cx.listener(|pane: &mut Self, _: &ClickEvent, _, cx| {
                    let text = pane.app.read(cx).session().map(whole_text);
                    pane.copy(text.unwrap_or_default(), cx);
                });
                bar.children(self.fold_button(&colors, cx))
                    .child(self.wrap_button(&colors, cx))
                    .child(bar_button("copy-all", IconName::Copy, "Copy all", &colors).on_click(copy))
            })
            .when(is_terminal && is_running, |bar| bar.child(self.stop_button(cx)))
    }

    fn tabs(&self, colors: &BarColors, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pane = cx.entity();
        let select = move |index: usize, _: &mut Window, cx: &mut App| {
            pane.update(cx, |pane, cx| {
                pane.tab = if index == 0 { Tab::Terminal } else { Tab::Files };
                cx.notify();
            });
        };
        let labels = vec!["Terminal".into(), "Files".into()];
        let BarColors { control, raised, text, quiet, .. } = *colors;
        ui::segmented("output-tabs", labels, self.tab as usize, select, cx)
            .colors(SegmentColors { track: control, raised, text, quiet })
            .own_widths()
    }

    fn wrap_button(&self, colors: &BarColors, cx: &Context<Self>) -> Stateful<Div> {
        let label = if self.wraps { "Do not wrap long lines" } else { "Wrap long lines" };
        let toggle = cx.listener(|pane: &mut Self, _: &ClickEvent, _, cx| {
            pane.wraps = !pane.wraps;
            pane.list.remeasure();
            cx.notify();
        });
        bar_button("wrap", IconName::Wrap, label, colors).on_click(toggle)
    }

    /// Folds all commands, or unfolds them if they are folded.
    fn fold_button(&self, colors: &BarColors, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let count = self.log.card_count();
        let is_folded = self.log.is_all_folded();
        let (name, label) = match is_folded {
            true => (IconName::Unfold, "Unfold all commands"),
            false => (IconName::Fold, "Fold all commands"),
        };
        let toggle = cx.listener(move |pane, _: &ClickEvent, _, cx| {
            pane.fold(0..count, !is_folded, cx);
        });
        (count > 0).then(|| bar_button("fold", name, label, colors).on_click(toggle))
    }

    /// Stops the task, and the command with it.
    fn stop_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let is_stopping = self.app.read(cx).session().is_some_and(SessionState::is_stopping);
        div()
            .id("stop-command")
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.0))
            .ml(px(6.0))
            .px(px(13.0))
            .rounded(radius::PILL)
            .border_1()
            .border_color(hex(terminal::BUTTON_EDGE))
            .text_caption()
            .font_weight(FontWeight::MEDIUM)
            .text_color(hex(terminal::ERROR))
            .cursor_pointer()
            .when(is_stopping, |button| button.opacity(0.5))
            .hover(|button| button.bg(hex(terminal::CONTROL)))
            .active(|button| button.bg(hex(terminal::RAISED)))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(|pane, _: &ClickEvent, _, cx| pane.app.update(cx, AppState::stop)))
            .child(if is_stopping { "Stopping…" } else { "Stop" })
    }
}

impl BarColors {
    fn terminal() -> Self {
        Self {
            line: hex(terminal::HAIRLINE),
            control: hex(terminal::CONTROL),
            raised: hex(terminal::RAISED),
            text: hex(0xF2F2F3),
            quiet: hex(terminal::QUIET),
            hovered: hex(terminal::CONTROL),
            pressed: hex(terminal::RAISED),
        }
    }

    fn page(cx: &App) -> Self {
        let colors = colors(cx);
        Self {
            line: colors.hairline,
            control: colors.fill,
            raised: colors.raised,
            text: colors.ink,
            quiet: colors.secondary,
            hovered: colors.fill,
            pressed: colors.line,
        }
    }

    fn mix(self, to: Self, t: f32) -> Self {
        Self {
            line: mix(self.line, to.line, t),
            control: mix(self.control, to.control, t),
            raised: mix(self.raised, to.raised, t),
            text: mix(self.text, to.text, t),
            quiet: mix(self.quiet, to.quiet, t),
            hovered: mix(self.hovered, to.hovered, t),
            pressed: mix(self.pressed, to.pressed, t),
        }
    }
}

fn bar_button(
    id: &'static str,
    name: IconName,
    label: impl Into<SharedString>,
    colors: &BarColors,
) -> Stateful<Div> {
    let (hovered, pressed) = (colors.hovered, colors.pressed);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |button| button.bg(hovered))
        .active(move |button| button.bg(pressed))
        .on_mouse_down(MouseButton::Left, take_press)
        .tooltip(ui::tooltip(label))
        .child(icon(name, 15.0, colors.quiet))
}

impl Render for OutputPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_terminal(cx);
        self.update_files(window.rem_size(), cx);
        if [&self.shown, &self.opened, &self.added].into_iter().any(|moment| moment.is_running(cx)) {
            window.request_animation_frame();
        }
        let is_terminal = self.tab == Tab::Terminal;
        let page = if is_terminal { 0.0 } else { 1.0 };
        let page = motion::glide("page", page, motion::STANDARD, window, cx);
        let theme = colors(cx);
        let background = mix(hex(terminal::BACKGROUND), theme.sheet, page);
        let edge = mix(hex(terminal::EDGE), theme.sheet_edge, page);
        let text = mix(hex(terminal::TEXT), theme.ink, page);
        div()
            .flex()
            .flex_col()
            .size_full()
            .rounded(radius::GROUP)
            .border_1()
            .border_color(edge)
            .bg(background)
            .text_color(text)
            .overflow_hidden()
            .child(self.bar(page, cx))
            // While another session is read from disk, the old commands have nothing to show.
            .when(self.app.read(cx).session().is_some(), |pane| match is_terminal {
                true => pane
                    .children(self.background(cx))
                    .children(self.runs(cx))
                    .child(self.terminal(cx).opacity(1.0 - page)),
                false => pane.child(self.files(cx).opacity(page)),
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn a_moment_is_about_its_cards_and_ends(cx: &mut TestAppContext) {
        let moment = cx.update(|cx| Moment::new(2..4, motion::STANDARD, cx));
        let progress =
            |card: usize, cx: &mut TestAppContext| cx.update(|cx| moment.clone().progress(card, cx));
        assert_eq!((progress(1, cx), progress(4, cx)), (1.0, 1.0), "the other cards do not move");
        assert!(progress(2, cx) < 0.01);

        cx.executor().advance_clock(motion::QUICK);
        assert!((0.5..1.0).contains(&progress(3, cx)));
        cx.executor().advance_clock(motion::QUICK);
        assert_eq!(progress(3, cx), 1.0);
        assert!(!cx.update(|cx| moment.is_running(cx)));
    }
}
