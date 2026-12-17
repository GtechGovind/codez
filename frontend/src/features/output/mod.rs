//! Story F5: the side panel, with the terminal of a session and the files that Codez wrote.

mod cards;
mod files;
pub mod state;
pub mod text;

use std::{ops::Range, time::Instant};

use gpui_kit::{
    AnimationExt, App, ClickEvent, ClipboardItem, Context, Div, Entity, FollowMode, FontWeight, Hsla,
    ListAlignment, ListOffset, ListState, MouseButton, SharedString, Stateful, Window,
    component::tooltip::Tooltip, div, prelude::*, px,
};

use crate::{
    app::{AppEvent, AppState},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{hex, scaled, small_shadow, terminal},
    },
    title_bar::HEADER_HEIGHT,
    ui::{IconName, icon, take_press},
};
use files::Files;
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
    shown: Range<usize>,
    /// When the last task started. A new one takes the terminal back to its end.
    task: Option<Instant>,
    files: Files,
}

/// The colours of the bar: the terminal is dark in both themes, a file is a page.
struct BarColors {
    line: Hsla,
    control: Hsla,
    raised: Hsla,
    text: Hsla,
    quiet: Hsla,
    hovered: Hsla,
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
            _ => {}
        })
        .detach();
        Self {
            app,
            tab: Tab::default(),
            log: Log::default(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)).measure_all(),
            wraps: true,
            shown: 0..0,
            task: None,
            files: Files::default(),
        }
    }

    fn show_commands(&mut self, commands: Range<usize>, cx: &mut Context<Self>) {
        self.tab = Tab::Terminal;
        self.update_terminal(cx);
        self.fold(commands.clone(), false, cx);
        if let Some(item_ix) = self.log.row_of(commands.start) {
            self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.0) });
        }
        self.shown = commands;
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
        if let Some(change) = self.log.update(session) {
            // Rows that only changed keep their place, so what the user reads does not move.
            let both = change.old.len().min(change.count);
            self.list.splice(change.old.start + both..change.old.end, change.count - both);
            self.list.remeasure_items(change.old.start..change.old.start + change.count);
        }
        if is_other || is_new_task {
            self.shown = 0..0;
            self.list.set_follow_mode(FollowMode::Tail);
        }
    }

    /// Leaves only the line of these commands, or shows their output again.
    fn fold(&mut self, places: Range<usize>, is_folded: bool, cx: &mut Context<Self>) {
        if !is_folded {
            // The list would go to its end, away from the command.
            self.list.pause_following_tail();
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

    fn bar(&self, cx: &Context<Self>) -> Div {
        let colors = self.bar_colors(cx);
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

    fn bar_colors(&self, cx: &App) -> BarColors {
        if self.tab == Tab::Terminal {
            return BarColors {
                line: hex(terminal::HAIRLINE),
                control: hex(terminal::CONTROL),
                raised: hex(terminal::RAISED),
                text: hex(0xF2F2F3),
                quiet: hex(terminal::QUIET),
                hovered: hex(terminal::CONTROL),
            };
        }
        let colors = colors(cx);
        BarColors {
            line: colors.hairline,
            control: colors.fill,
            raised: colors.raised,
            text: colors.ink,
            quiet: colors.secondary,
            hovered: colors.fill,
        }
    }

    fn tabs(&self, colors: &BarColors, cx: &Context<Self>) -> Div {
        let tabs = [(Tab::Terminal, "Terminal"), (Tab::Files, "Files")].map(|(tab, label)| {
            let is_shown = tab == self.tab;
            div()
                .id(label)
                .flex()
                .items_center()
                .h(px(28.0))
                .px(px(14.0))
                .rounded(px(7.0))
                .text_size(scaled(13.0))
                .text_color(if is_shown { colors.text } else { colors.quiet })
                .cursor_pointer()
                .when(is_shown, |part| {
                    part.bg(colors.raised).shadow(small_shadow()).font_weight(FontWeight::MEDIUM)
                })
                .on_mouse_down(MouseButton::Left, take_press)
                .on_click(cx.listener(move |pane, _, _, cx| {
                    pane.tab = tab;
                    cx.notify();
                }))
                .child(label)
        });
        div().flex().flex_none().p(px(2.0)).rounded(px(9.0)).bg(colors.control).children(tabs)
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
            .hover(|button| button.bg(hex(terminal::CONTROL)))
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(cx.listener(|pane, _: &ClickEvent, _, cx| pane.app.read(cx).stop()))
            .child("Stop")
    }
}

fn bar_button(
    id: &'static str,
    name: IconName,
    label: impl Into<SharedString>,
    colors: &BarColors,
) -> Stateful<Div> {
    let (label, hovered) = (label.into(), colors.hovered);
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
        .on_mouse_down(MouseButton::Left, take_press)
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .child(icon(name, 15.0, colors.quiet))
}

impl Render for OutputPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_terminal(cx);
        self.update_files(cx);
        let is_terminal = self.tab == Tab::Terminal;
        let (background, edge) = match is_terminal {
            true => (hex(terminal::BACKGROUND), hex(terminal::EDGE)),
            false => (colors(cx).sheet, colors(cx).sheet_edge),
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .rounded(radius::GROUP)
            .border_1()
            .border_color(edge)
            .bg(background)
            .text_color(if is_terminal { hex(terminal::TEXT) } else { colors(cx).ink })
            .overflow_hidden()
            .child(self.bar(cx))
            .map(|pane| match is_terminal {
                true => pane.child(self.terminal(cx)),
                false => pane.child(self.files(cx)),
            })
            .with_animation("slide-in", motion::gentle(), |pane, t| {
                pane.left(px(32.0 * (1.0 - t))).opacity(t)
            })
    }
}
