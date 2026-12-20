//! Story F5: the side panel, with the terminal of a session and the files that Codez wrote.

mod background;
mod cards;
mod files;
pub mod progress;
mod runs;
pub mod state;
pub mod text;

pub(crate) use files::opens_as_program;

use std::{
    collections::HashMap,
    ops::Range,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, ClickEvent, ClipboardItem, Context, Div, Entity, FollowMode, FontWeight, ListAlignment, ListOffset,
    ListState, MouseButton, Pixels, Point, Stateful, Task, Window, anchored, deferred, div, prelude::*, px,
};

use crate::{
    app::{AppEvent, AppState},
    features::session::state::NOTICE_TIME,
    theme::{
        colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
    title_bar::HEADER_HEIGHT,
    ui::{self, menu_button, take_press},
    workspace::SHEET_CORNER,
};
use files::Files;
use progress::Progress;
use runs::Runs;
use state::{Extra, Log, Row, Tab, ran_parts, whole_text, written_files};
use text::OVERDRAW;

/// The width of the menu of the panel.
const MENU_WIDTH: f32 = 196.0;

pub struct OutputPane {
    app: Entity<AppState>,
    tab: Tab,
    pub log: Log,
    /// The rows of the log. It follows the end, unless the user scrolled up to read.
    pub list: ListState,
    wraps: bool,
    /// The commands that the user clicked in the chat.
    shown: Moment,
    /// The commands whose output was opened last.
    opened: Moment,
    /// The commands of the turn that was opened last.
    unfolded: Moment,
    /// The commands that came last.
    added: Moment,
    /// When the last task started. A new one takes the terminal back to its end.
    task: Option<Instant>,
    files: Files,
    /// How many files Codez wrote, for the tab, and what it was counted from: the session, its commands and
    /// how many of them ended.
    file_count: (Option<(String, usize, usize)>, usize),
    /// When each background process was first seen: the session, the process, and how many commands the
    /// session had then.
    seen_processes: HashMap<(String, usize), usize>,
    /// What the user ran from a reply.
    runs: Runs,
    /// The Progress tab.
    progress: Progress,
    /// Where the menu of the panel is open.
    menu: Option<Point<Pixels>>,
    /// Draws again when a running command is no longer quick and gets its cursor. The pane is drawn only
    /// when it is told to, not on every frame of the window.
    cursor_timer: Option<Task<()>>,
}

/// What happened to some commands, and shows for a short time. It is kept here and not in the rows, because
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

    /// From 0 to 1. A command that it is not about is always at 1.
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
            unfolded: nothing.clone(),
            added: nothing,
            task: None,
            files: Files::default(),
            file_count: (None, 0),
            seen_processes: HashMap::new(),
            runs: Runs::default(),
            progress: Progress::default(),
            menu: None,
            cursor_timer: None,
        }
    }

    /// Opens these commands and their turn, and goes to the first one.
    fn show_commands(&mut self, commands: Range<usize>, cx: &mut Context<Self>) {
        self.tab = Tab::Terminal;
        self.update_terminal(cx);
        let app = self.app.clone();
        if let Some(session) = app.read(cx).session() {
            if commands.clone().any(|command| !self.log.is_open(command)) {
                self.opened = Moment::new(commands.clone(), motion::STANDARD, cx);
            }
            self.log.show(commands.clone(), session);
        }
        // The list would go to its end, away from the command.
        self.list.pause_following_tail();
        self.update_terminal(cx);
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
        let mut extras = self.placed_runs(&session.info.id);
        extras.extend(self.placed_processes(&session.info.id, session.commands().count(), cx));
        let is_live = extras.iter().any(|placed| placed.is_running);
        self.log.set_extras(extras);
        let known = self.log.card_count();
        if let Some(change) = self.log.update(session) {
            // Rows that only changed keep their place, so what the user reads does not move.
            let both = change.old.len().min(change.count);
            self.list.splice(change.old.start + both..change.old.end, change.count - both);
            self.list.remeasure_items(change.old.start..change.old.start + change.count);
        }
        // The output of what the user ran grows without a change of the rows.
        if is_live {
            let rows = self.log.rows.iter().enumerate();
            let outputs: Vec<usize> =
                rows.filter(|(_, row)| matches!(row, Row::ExtraOutput { .. })).map(|(at, _)| at).collect();
            for at in outputs {
                self.list.remeasure_items(at..at + 1);
            }
        }
        let count = self.log.card_count();
        if !is_other && count > known {
            self.added = Moment::new(known..count, motion::GENTLE, cx);
        }
        if is_other || is_new_task {
            self.shown.cards = 0..0;
            self.list.set_follow_mode(FollowMode::Tail);
        }
        self.wait_for_cursor(cx);
    }

    fn wait_for_cursor(&mut self, cx: &Context<Self>) {
        let Some(session) = self.app.read(cx).session() else { return };
        let quick =
            session.commands().filter(|command| command.is_quick()).filter_map(|command| command.started);
        let Some(started) = quick.min() else { return };
        if self.cursor_timer.is_some() {
            return;
        }
        let wait = NOTICE_TIME.saturating_sub(started.elapsed());
        self.cursor_timer = Some(cx.spawn(async move |pane, cx| {
            cx.background_executor().timer(wait).await;
            let _ = pane.update(cx, |pane, cx| {
                pane.cursor_timer = None;
                cx.notify();
            });
        }));
    }

    /// Opens a turn, or folds it.
    fn toggle_turn(&mut self, turn: usize, cx: &mut Context<Self>) {
        if !self.log.is_turn_open(turn) {
            // The list would go to its end, away from the turn.
            self.list.pause_following_tail();
            if let Some(cards) = self.log.turns().get(turn).map(|turn| turn.cards.clone()) {
                self.unfolded = Moment::new(cards, motion::STANDARD, cx);
            }
        }
        self.log.toggle_turn(turn);
        cx.notify();
    }

    /// Shows the output of a command, or hides it.
    fn toggle_card(&mut self, card: usize, is_open: bool, cx: &mut Context<Self>) {
        if !is_open {
            self.list.pause_following_tail();
            self.opened = Moment::new(card..card + 1, motion::STANDARD, cx);
        }
        self.log.toggle_card(card);
        cx.notify();
    }

    fn toggle_extra(&mut self, extra: Extra, cx: &mut Context<Self>) {
        self.list.pause_following_tail();
        self.log.toggle_extra(extra);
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

    fn extra_row(&self, extra: Extra, cx: &Context<Self>) -> Stateful<Div> {
        match extra {
            Extra::Run(id) => self.run_row(id, cx),
            Extra::Process(id) => self.process_row(id, cx),
        }
    }

    fn extra_output(&self, extra: Extra, cx: &Context<Self>) -> Div {
        match extra {
            Extra::Run(id) => self.run_output(id, cx),
            Extra::Process(id) => self.process_output(id, cx),
        }
    }

    /// How many files Codez wrote. Counted again only when a command came or ended.
    fn file_count(&mut self, cx: &Context<Self>) -> usize {
        let Some(session) = self.app.read(cx).session() else { return 0 };
        let ended = session.commands().filter(|command| command.result.is_some()).count();
        let key = Some((session.info.id.clone(), session.commands().count(), ended));
        if key != self.file_count.0 {
            self.file_count = (key, written_files(session).len());
        }
        self.file_count.1
    }

    fn bar(&mut self, cx: &mut Context<Self>) -> Div {
        let colors = colors(cx).clone();
        let parts = match (self.tab, self.app.read(cx).session()) {
            (Tab::Terminal, Some(session)) => ran_parts(session.commands()),
            _ => Vec::new(),
        };
        let summary = div().flex().text_size(scaled(12.0)).text_color(colors.secondary).children(
            parts.into_iter().map(|(text, is_bad)| {
                div().when(is_bad, |part| part.text_color(colors.stop_text)).child(text)
            }),
        );
        let pane = cx.entity();
        let open = move |place: Point<Pixels>, _: &mut Window, cx: &mut App| {
            pane.update(cx, |pane, cx| {
                pane.menu = Some(place);
                cx.notify();
            });
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(HEADER_HEIGHT))
            .pl(px(12.0))
            .pr(px(8.0))
            .border_b_1()
            .border_color(colors.hairline)
            .child(self.tabs(cx))
            .child(div().flex_1())
            .child(summary)
            .child(menu_button("output-menu", colors.secondary, Some(MENU_WIDTH), cx, open))
    }

    fn tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let labels = self.tab_labels(cx).into_iter().map(Into::into).collect();
        let pane = cx.entity();
        let select = move |index: usize, _: &mut Window, cx: &mut App| {
            pane.update(cx, |pane, cx| {
                pane.tab = match index {
                    0 => Tab::Terminal,
                    1 => Tab::Files,
                    _ => Tab::Progress,
                };
                cx.notify();
            });
        };
        ui::segmented("output-tabs", labels, self.tab as usize, select, cx).own_widths()
    }

    /// The tab that is shown.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The labels of the tabs, in order.
    pub fn tab_labels(&mut self, cx: &mut Context<Self>) -> Vec<String> {
        let files = match self.file_count(cx) {
            0 => "Files".to_owned(),
            count => format!("Files {count}"),
        };
        let plan = self.app.read(cx).session().and_then(|session| session.plan.as_ref());
        let mut labels = vec!["Terminal".to_owned(), files];
        labels.extend(plan.map(progress::tab_label));
        labels
    }

    /// Selects a tab, as a click on it does.
    pub fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    /// The Progress tab goes away with the plan, and the terminal shows instead.
    fn leave_progress_without_plan(&mut self, cx: &Context<Self>) {
        let session = self.app.read(cx).session();
        if self.tab == Tab::Progress && session.is_some_and(|session| session.plan.is_none()) {
            self.tab = Tab::Terminal;
        }
    }

    /// Wrap, fold, copy, and the folder of the session.
    fn menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let place = self.menu?;
        let colors = colors(cx);
        let is_folded = self.log.is_all_folded();
        let item = |label: &'static str, is_checked: bool, job: fn(&mut Self, &mut Context<Self>)| {
            let (hovered, pressed) = (colors.fill, colors.line);
            div()
                .id(label)
                .flex()
                .items_center()
                .justify_between()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(radius::ROW)
                .text_size(scaled(13.0))
                .text_color(colors.ink)
                .cursor_pointer()
                .hover(move |item| item.bg(hovered))
                .active(move |item| item.bg(pressed))
                .on_mouse_down(MouseButton::Left, take_press)
                .on_click(cx.listener(move |pane, _: &ClickEvent, _, cx| {
                    pane.menu = None;
                    job(pane, cx);
                    cx.notify();
                }))
                .child(label)
                .when(is_checked, |item| item.child(div().text_color(colors.secondary).child("✓")))
        };
        let fold: fn(&mut Self, &mut Context<Self>) = |pane, _| {
            let is_folded = pane.log.is_all_folded();
            pane.log.fold_all(!is_folded);
        };
        let card = div()
            .w(px(MENU_WIDTH))
            .p(px(6.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow(high_shadow())
            .occlude()
            .on_mouse_down_out(cx.listener(|pane, _, _, cx| {
                pane.menu = None;
                cx.notify();
            }))
            .child(item("Wrap long lines", self.wraps, |pane, _| {
                pane.wraps = !pane.wraps;
                pane.list.remeasure();
            }))
            .child(item(if is_folded { "Unfold all turns" } else { "Fold all turns" }, false, fold))
            .child(item("Copy all output", false, |pane, cx| {
                let text = pane.app.read(cx).session().map(whole_text);
                pane.copy(text.unwrap_or_default(), cx);
            }))
            .child(div().h(px(1.0)).mx(px(6.0)).my(px(4.0)).bg(colors.line))
            .child(
                item("Show the session folder", false, |pane, cx| {
                    let id = pane.app.read(cx).session().map(|session| session.info.id.clone());
                    if let Some(id) = id {
                        pane.app.update(cx, |app, cx| app.show_session_folder(&id, cx));
                    }
                })
                .text_size(scaled(12.0))
                .text_color(colors.secondary),
            );
        let place = anchored().position(place).snap_to_window_with_margin(px(8.0)).child(card);
        Some(deferred(place).with_priority(1))
    }
}

impl Render for OutputPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_terminal(cx);
        self.update_files(window.rem_size(), cx);
        self.keep_run_clock(cx);
        self.update_progress(cx);
        self.leave_progress_without_plan(cx);
        let moments = [&self.shown, &self.opened, &self.unfolded, &self.added];
        if moments.into_iter().any(|moment| moment.is_running(cx)) {
            window.request_animation_frame();
        }
        let theme = colors(cx).clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(SHEET_CORNER))
            .border_1()
            .border_color(theme.sheet_edge)
            .bg(theme.panel)
            .text_color(theme.ink)
            .font_weight(FontWeight::NORMAL)
            .overflow_hidden()
            .child(self.bar(cx))
            // While another session is read from disk, the old commands have nothing to show.
            .when(self.app.read(cx).session().is_some(), |pane| match self.tab {
                Tab::Terminal => pane.child(self.terminal(cx)),
                Tab::Files => pane.child(self.files(cx)),
                Tab::Progress => pane.child(self.progress(cx)),
            })
            .children(self.menu(cx))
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
