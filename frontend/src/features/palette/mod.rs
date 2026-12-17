//! Story F10: do anything from the keyboard.

pub mod state;

use gpui_kit::{
    AnimationExt, App, Context, Div, Entity, FontWeight, ScrollHandle, SharedString, Window, black,
    component::input::{Enter, Input, InputEvent, InputState, MoveDown, MoveUp},
    deferred, div,
    prelude::*,
    px,
};

use crate::{
    actions::UserAction,
    app::{AppState, Overlay},
    theme::{TextStyles, colors, motion, radius, tokens},
    ui::{self, IconName, icon},
};
use state::{Item, PaletteState};

const WIDTH: f32 = 640.0;
/// How far the card rises while it opens.
const RISE: f32 = 4.0;

pub struct Palette {
    app: Entity<AppState>,
    input: Entity<InputState>,
    state: PaletteState,
    is_open: bool,
    scroll: ScrollHandle,
}

impl Palette {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search actions, or type a folder path"));
        cx.observe_in(&app, window, Self::follow_app).detach();
        cx.subscribe(&input, |palette, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                palette.state = PaletteState::for_text(&input.read(cx).value());
                cx.notify();
            }
        })
        .detach();
        Self { app, input, state: PaletteState::for_text(""), is_open: false, scroll: ScrollHandle::new() }
    }

    /// Starts empty, with the cursor in the input, each time it opens.
    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = app.read(cx).overlay == Some(Overlay::Palette);
        if is_open && !self.is_open {
            self.state = PaletteState::for_text("");
            self.scroll = ScrollHandle::new();
            self.input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
        self.is_open = is_open;
        cx.notify();
    }

    fn move_selection(&mut self, step: fn(&mut PaletteState), cx: &mut Context<Self>) {
        step(&mut self.state);
        // The headings are the first child of the list.
        self.scroll.scroll_to_item(self.state.selected() + 1);
        cx.stop_propagation();
        cx.notify();
    }

    fn hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.state.selected() != index {
            self.state.select(index);
            cx.notify();
        }
    }

    fn run_selected(&self, cx: &mut Context<Self>) {
        let Some(item) = self.state.selected_item().cloned() else { return };
        self.app.update(cx, |app, cx| {
            app.close_overlay(cx);
            match item {
                Item::Action(shortcut) => app.run(shortcut.action, cx),
                Item::StartIn(folder) => app.new_session_in(Some(folder), cx),
            }
        });
    }

    fn card(&self, cx: &mut Context<Self>) -> Div {
        let colors = colors(cx);
        div()
            .flex()
            .flex_col()
            .w(px(WIDTH))
            .max_w_full()
            .max_h_full()
            .rounded(radius::GROUP)
            .bg(colors.sheet)
            .text_color(colors.ink)
            .shadow(tokens::high_shadow())
            .overflow_hidden()
            .occlude()
            // Captured, because the input uses these keys too.
            .capture_action(cx.listener(|palette, _: &MoveDown, _, cx| {
                palette.move_selection(PaletteState::select_next, cx);
            }))
            .capture_action(cx.listener(|palette, _: &MoveUp, _, cx| {
                palette.move_selection(PaletteState::select_previous, cx);
            }))
            .capture_action(cx.listener(|palette, _: &Enter, _, cx| {
                palette.run_selected(cx);
                cx.stop_propagation();
            }))
            .child(self.search_row(cx))
            .child(self.list(cx))
            .child(footer(cx))
    }

    fn search_row(&self, cx: &App) -> impl IntoElement {
        let colors = colors(cx);
        let text_size = tokens::scaled(tokens::text_size::HEADING);
        let input = Input::new(&self.input).appearance(false).px_0().text_size(text_size);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.0))
            .h(px(57.0))
            .px(px(18.0))
            .border_b_1()
            .border_color(colors.line)
            .child(icon(IconName::Search, 16.0, colors.secondary))
            .child(div().flex_1().min_w_0().child(input))
            .child(key_cap("Esc", cx))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> =
            self.state.items().iter().enumerate().map(|(index, item)| self.row(index, item, cx)).collect();
        let nothing = div().px(px(12.0)).py(px(10.0)).text_color(colors(cx).secondary);
        div()
            .id("palette-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(6.0))
            .pt(px(8.0))
            .pb(px(6.0))
            .child(self.headings(cx))
            .when(rows.is_empty(), |list| list.child(nothing.child("No action fits")))
            .children(rows)
    }

    fn headings(&self, cx: &App) -> impl IntoElement {
        let sessions = heading("Sessions, titles and messages", cx).child(ui::later_badge(cx));
        div()
            .flex_none()
            .when(self.state.is_searching(), |headings| {
                headings.child(ui::coming_soon("search-sessions", sessions))
            })
            .child(heading("Actions", cx))
    }

    fn row(&self, index: usize, item: &Item, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_selected = index == self.state.selected();
        let (text, quiet) = match is_selected {
            true => (colors.on_accent, colors.on_accent.opacity(0.85)),
            false => (colors.ink, colors.secondary),
        };
        let (name, label, keys) = describe(item);
        div()
            .id(index)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(40.0))
            .px(px(12.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .text_color(text)
            .when(is_selected, |row| row.bg(colors.accent))
            .child(icon(name, 16.0, text))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(div().flex_none().text_caption().text_color(quiet).child(keys))
            // Not `on_hover`: an item that opens under a resting mouse must not be selected.
            .on_mouse_move(cx.listener(move |palette, _, _, cx| palette.hover(index, cx)))
            .on_click(cx.listener(move |palette, _, _, cx| {
                palette.state.select(index);
                palette.run_selected(cx);
            }))
    }
}

/// The icon, the label and the keys of an item.
fn describe(item: &Item) -> (IconName, SharedString, SharedString) {
    match item {
        Item::Action(shortcut) => {
            (action_icon(shortcut.action), shortcut.label.into(), shortcut.keys.join(" ").into())
        }
        Item::StartIn(folder) => {
            (IconName::Folder, format!("Start a session in {}", folder.display()).into(), "".into())
        }
    }
}

fn action_icon(action: UserAction) -> IconName {
    match action {
        UserAction::NewSession => IconName::SquarePen,
        UserAction::SwitchModel => IconName::CirclePlus,
        UserAction::OpenFolder => IconName::Folder,
        UserAction::ToggleOutputPane => IconName::PanelRight,
        UserAction::EditTranscript => IconName::PenLine,
        _ => IconName::Settings,
    }
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors(cx).secondary)
        .child(text)
}

fn key_cap(key: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(20.0))
        .min_w(px(20.0))
        .px(px(5.0))
        .rounded(px(5.0))
        .bg(colors(cx).fill)
        .text_color(colors(cx).ink)
        .text_size(tokens::scaled(11.0))
        .child(key)
}

fn footer(cx: &App) -> impl IntoElement {
    let hint = || div().flex().flex_none().items_center().gap(px(3.0));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.0))
        .h(px(41.0))
        .px(px(18.0))
        .border_t_1()
        .border_color(colors(cx).line)
        .text_caption()
        .text_color(colors(cx).secondary)
        .child(hint().child(key_cap("↑", cx)).child(key_cap("↓", cx)).child("move"))
        .child(hint().child(key_cap("Enter", cx)).child("open"))
        .child(div().flex_1())
        .child(div().min_w_0().truncate().child("Type a folder path to start there"))
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.card(cx).with_animation("palette-card", motion::standard(), |card, t| {
            card.opacity(t).top(px(RISE * (1.0 - t)))
        });
        let scrim = div()
            .id("palette-scrim")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .px(px(16.0))
            .pt(px(110.0))
            .pb(px(16.0))
            .bg(black().opacity(0.26))
            .occlude()
            .on_click(cx.listener(|palette, _, _, cx| {
                palette.app.update(cx, |app, cx| app.close_overlay(cx));
            }))
            .child(card);
        // Above the sidebar of a narrow window, which is deferred too.
        deferred(scrim).with_priority(1)
    }
}
