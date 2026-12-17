//! Story F5: the side panel, with the terminal of a session and the files that Codez wrote.

mod files;
pub mod state;
pub mod text;

use std::{ops::Range, rc::Rc, time::Instant};

use gpui_kit::{
    AnimationExt, App, Bounds, ClickEvent, ClipboardItem, ContentMask, Context, CursorStyle, Div, Entity,
    FontWeight, HighlightStyle, Hitbox, HitboxBehavior, Hsla, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, SharedString, Stateful, TextRun, Window, canvas, component::tooltip::Tooltip, div, fill, font,
    point, prelude::*, px, size, white,
};

use crate::{
    app::{AppEvent, AppState},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, hex, scaled, small_shadow, terminal, text_size},
    },
    title_bar::HEADER_HEIGHT,
    ui::{IconName, icon, paint_icon, take_press},
};
use files::Files;
use state::{Block, Log, Mark, Tab, result_text};
use text::OutputText;

pub struct OutputPane {
    app: Entity<AppState>,
    tab: Tab,
    pub log: Log,
    pub terminal: OutputText,
    /// The commands that the user clicked in the chat.
    shown: Range<usize>,
    /// The command on which the mouse button went down.
    pressed: Option<usize>,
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
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&app, window, |pane, _, event, window, cx| match event {
            AppEvent::ShowCommands(commands) => pane.show_commands(commands.clone(), window, cx),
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
            terminal: OutputText::new(window, cx),
            shown: 0..0,
            pressed: None,
            task: None,
            files: Files::new(window, cx),
        }
    }

    fn show_commands(&mut self, commands: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = Tab::Terminal;
        self.update_terminal(window, cx);
        self.fold(commands.clone(), false, window, cx);
        self.shown = commands;
        if let Some(block) = self.log.blocks.get(self.shown.start) {
            // One line of what is before stays in sight. The place is right only after the text is laid out.
            let row = block.rows.start - 1;
            self.terminal.scroll_to_row(row, cx);
            cx.on_next_frame(window, move |pane, _, cx| pane.terminal.scroll_to_row(row, cx));
        }
        cx.notify();
    }

    /// Puts what is new in the terminal.
    fn update_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.clone();
        let Some(session) = app.read(cx).session() else { return };
        let is_other = !self.log.is_of(&session.info.id);
        let task = session.task.as_ref().map(|task| task.started);
        let is_new_task = task.is_some() && task != self.task;
        self.task = task.or(self.task);
        let is_new = self.log.update(session);
        if is_other || is_new_task {
            self.shown = 0..0;
        }
        if is_other {
            self.terminal.show(self.log.text.clone(), true, window, cx);
        } else if is_new {
            self.terminal.follow(self.log.text.clone(), window, cx);
        }
        if is_new_task {
            self.terminal.scroll_to_end(cx);
        }
        if is_new {
            self.color_terminal(cx);
        }
    }

    fn color_terminal(&self, cx: &mut Context<Self>) {
        let marks = self.log.marks().map(|(range, mark)| (range.clone(), mark_style(*mark)));
        self.terminal.color(marks.collect(), cx);
    }

    /// Leaves one line of these commands, or shows all of them again.
    fn fold(&mut self, places: Range<usize>, is_folded: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.log.fold(places, is_folded);
        let app = self.app.clone();
        let is_new = app.read(cx).session().is_some_and(|session| self.log.update(session));
        if is_new {
            self.terminal.refold(self.log.text.clone(), window, cx);
            self.color_terminal(cx);
            cx.notify();
        }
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
                    let text = pane.app.read(cx).session().map(Log::whole_text);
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
        let label = if self.terminal.wraps { "Do not wrap long lines" } else { "Wrap long lines" };
        let toggle = cx.listener(|pane, _: &ClickEvent, window, cx| {
            pane.terminal.toggle_wrap(window, cx);
            cx.notify();
        });
        bar_button("wrap", IconName::Wrap, label, colors).on_click(toggle)
    }

    /// Folds all commands, or unfolds them if they are folded.
    fn fold_button(&self, colors: &BarColors, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let count = self.log.blocks.len();
        let is_folded = self.log.is_all_folded();
        let (name, label) = match is_folded {
            true => (IconName::Unfold, "Unfold all commands"),
            false => (IconName::Fold, "Fold all commands"),
        };
        let toggle = cx.listener(move |pane, _: &ClickEvent, window, cx| {
            pane.fold(0..count, !is_folded, window, cx);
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

    fn terminal(&self, cx: &Context<Self>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .pt(px(6.0))
            .pb(px(8.0))
            .pl(px(TEXT_INSET))
            .pr(px(4.0))
            .child(self.terminal.element(hex(terminal::QUIET)))
            .child(self.overlay(cx))
    }

    /// What lies over the text: the commands that the user clicked, how long each one took, the sign that
    /// it can be folded, and the cursor of a running command.
    fn overlay(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let pane = cx.entity();
        let heads = {
            let pane = pane.downgrade();
            move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let heads = pane.upgrade().map(|pane| pane.read(cx).heads(bounds, cx)).unwrap_or_default();
                let mut hitbox = |bounds| window.insert_hitbox(bounds, HitboxBehavior::Normal);
                heads.into_iter().map(|(place, bounds)| (place, hitbox(bounds))).collect::<Vec<_>>()
            }
        };
        let pane = pane.downgrade();
        let paint = move |bounds: Bounds<Pixels>, heads, window: &mut Window, cx: &mut App| {
            let Some(pane) = pane.upgrade() else { return };
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                pane.update(cx, |pane, cx| {
                    pane.paint_overlay(bounds, window, cx);
                    pane.listen_to_heads(heads, window, cx);
                });
            });
        };
        canvas(heads, paint).absolute().inset_0()
    }

    /// The places of the commands on screen, each without its output.
    fn heads(&self, bounds: Bounds<Pixels>, cx: &App) -> Vec<(usize, Bounds<Pixels>)> {
        let area = self.terminal.area.read(cx);
        let Some(visible) = area.visible_row_range() else { return Vec::new() };
        let head = |(place, block): (usize, &Block)| {
            let rows = block.rows.start.max(visible.start)..(block.rows.start + block.head).min(visible.end);
            let first = rows.clone().next().and_then(|row| area.row_bounds(row))?;
            let last = rows.last().and_then(|row| area.row_bounds(row))?;
            let head =
                Bounds::from_corners(point(bounds.left(), first.top()), point(bounds.right(), last.bottom()));
            Some((place, head.intersect(&bounds)))
        };
        self.log.blocks.iter().enumerate().filter_map(head).collect()
    }

    /// A click on a command folds it. The text below can still be selected with the mouse.
    fn listen_to_heads(&self, heads: Vec<(usize, Hitbox)>, window: &mut Window, cx: &mut Context<Self>) {
        for (_, head) in &heads {
            window.set_cursor_style(CursorStyle::PointingHand, head);
        }
        let heads = Rc::new(heads);
        let at_mouse = move |window: &Window| {
            heads.iter().find(|(_, head)| head.is_hovered(window)).map(|(place, _)| *place)
        };
        let (pane, hovered) = (cx.entity().downgrade(), at_mouse.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left {
                let _ = pane.update(cx, |pane, _| pane.pressed = hovered(window));
            }
        });
        let pane = cx.entity().downgrade();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() || event.button != MouseButton::Left {
                return;
            }
            let place = at_mouse(window);
            let _ = pane.update(cx, |pane, cx| {
                let pressed = pane.pressed.take();
                let is_selecting = !pane.terminal.area.read(cx).selected_range().is_empty();
                let Some(place) = place.filter(|_| pressed == place && !is_selecting) else { return };
                let is_folded = pane.log.blocks.get(place).is_some_and(Block::is_folded);
                pane.fold(place..place + 1, !is_folded, window, cx);
            });
        });
    }

    fn paint_overlay(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.terminal.area.read(cx);
        let session = self.app.read(cx).session();
        let (Some(session), Some(visible)) = (session, area.visible_row_range()) else { return };
        let mut texts = Vec::new();
        for (place, (block, command)) in self.log.blocks.iter().zip(session.commands()).enumerate() {
            if block.rows.end <= visible.start || block.rows.start >= visible.end {
                continue;
            }
            let shown = block.rows.start.max(visible.start)..block.rows.end.min(visible.end);
            let first = area.row_bounds(shown.start);
            let last = area.row_bounds(shown.end - 1);
            let is_shown = self.shown.contains(&place);
            if let (true, Some(first), Some(last)) = (is_shown, first, last) {
                let top_left = point(bounds.left() + px(10.0), first.top() - px(4.0));
                let bottom_right = point(bounds.right() - px(10.0), last.bottom() + px(4.0));
                let place = Bounds::from_corners(top_left, bottom_right);
                window.paint_quad(fill(place, white().opacity(0.07)).corner_radii(px(7.0)));
            }
            if let Some(line) = area.row_bounds(block.rows.start) {
                texts.push((line.top(), result_text(command), is_shown, block.is_folded()));
            }
            let cursor = area
                .row_bounds(block.rows.end - 1)
                .filter(|_| command.result.is_none() && !block.is_folded());
            if let Some(line) = cursor {
                let at = point(line.left(), line.top() + px(2.0));
                window.paint_quad(fill(Bounds::new(at, size(px(8.0), px(16.0))), hex(terminal::TEXT)));
            }
        }
        let font_size = scaled(text_size::CODE).to_pixels(window.rem_size());
        let line_height = scaled(20.0).to_pixels(window.rem_size());
        for (top, text, is_shown, is_folded) in texts {
            let run = TextRun {
                len: text.len(),
                font: font(tokens::CODE_FONT),
                color: hex(terminal::QUIET),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(text.into(), font_size, &[run], None);
            let sign = px(12.0);
            let right = bounds.right() - px(16.0) - sign;
            let at = point(right - px(6.0) - line.width, top);
            // A long command goes below it.
            let start = at.x - px(9.0);
            let room = Bounds::from_corners(point(start, top), point(right + sign, top + line_height));
            let behind = if is_shown { terminal::SHOWN } else { terminal::BACKGROUND };
            window.paint_quad(fill(room, hex(behind)));
            let _ = line.paint(at, line_height, gpui_kit::TextAlign::Left, None, window, cx);
            let name = if is_folded { IconName::ChevronRight } else { IconName::ChevronDown };
            let place = Bounds::new(point(right, top + (line_height - sign) / 2.0), size(sign, sign));
            paint_icon(name, place, hex(terminal::QUIET), window, cx);
        }
    }
}

/// From the edge of the panel to the text. The text area itself adds a little.
const TEXT_INSET: f32 = 7.0;

fn mark_style(mark: Mark) -> HighlightStyle {
    let color = match mark {
        Mark::Prompt | Mark::Good => terminal::PROMPT,
        Mark::Command => terminal::COMMAND,
        Mark::Path => terminal::PATH,
        Mark::Bad => terminal::ERROR,
    };
    HighlightStyle { color: Some(hex(color)), ..HighlightStyle::default() }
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_terminal(window, cx);
        self.update_files(window, cx);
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
