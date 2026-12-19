//! Story F10: do anything from the keyboard.

pub mod state;

use std::time::Duration;

use gpui_kit::{
    App, Context, Div, Entity, Focusable, FontWeight, ScrollHandle, SharedString, Task, Window, black,
    component::input::{Enter, Input, InputEvent, InputState, MoveDown, MoveUp},
    deferred, div,
    prelude::*,
    px,
};

use crate::{
    actions::UserAction,
    app::{AppState, Overlay, Route, folder_name, title_of},
    platform::KEY_GAP,
    theme::{TextStyles, colors, motion, tokens},
    ui::{IconName, icon},
};
use state::{Item, PaletteState, Session, typed_path};

const WIDTH: f32 = 640.0;
/// The messages are searched only after a short pause in typing.
const TYPING_PAUSE: Duration = Duration::from_millis(200);

pub struct Palette {
    app: Entity<AppState>,
    input: Entity<InputState>,
    state: PaletteState,
    is_open: bool,
    scroll: ScrollHandle,
    /// The search in the messages. A new one ends the one before.
    search: Task<()>,
}

impl Palette {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search actions and sessions, or type a folder path")
        });
        cx.observe_in(&app, window, Self::follow_app).detach();
        cx.subscribe(&input, |palette, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                palette.show_text(&input.read(cx).value(), cx);
            }
        })
        .detach();
        Self {
            app,
            input,
            state: PaletteState::for_text("", &[]),
            is_open: false,
            scroll: ScrollHandle::new(),
            search: Task::ready(()),
        }
    }

    fn show_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.state = PaletteState::with_folders(text, &self.app.read(cx).sessions, |_| false);
        self.scroll.scroll_to_item(0);
        cx.notify();
        if let Some(path) = typed_path(text) {
            // Off the window's thread: a network path can take seconds to answer.
            self.search = cx.spawn(async move |palette, cx| {
                let checked = path.clone();
                if cx.background_executor().spawn(async move { checked.is_dir() }).await {
                    let _ = palette.update(cx, |palette, cx| {
                        palette.state.add_folder(path);
                        cx.notify();
                    });
                }
            });
            return;
        }
        let Some(text) = self.state.search().map(str::to_owned) else {
            self.search = Task::ready(());
            return;
        };
        self.search = cx.spawn(async move |palette, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let hits = palette.update(cx, |palette, cx| palette.app.read(cx).search_sessions(&text, cx));
            let Ok(hits) = hits else { return };
            let hits = hits.await;
            let _ = palette.update(cx, |palette, cx| {
                palette.state.add_hits(&hits, &palette.app.read(cx).sessions);
                cx.notify();
            });
        });
    }

    /// Starts empty, with the cursor in the input, each time it opens.
    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = app.read(cx).overlay == Some(Overlay::Palette);
        if is_open && !self.is_open {
            self.scroll = ScrollHandle::new();
            self.show_text("", cx);
            self.input.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
        // It is still on screen while it closes, but the keyboard is no longer for it.
        if self.is_open && !is_open && self.input.read(cx).focus_handle(cx).is_focused(window) {
            window.blur(cx);
        }
        self.is_open = is_open;
        cx.notify();
    }

    fn move_selection(&mut self, step: fn(&mut PaletteState), cx: &mut Context<Self>) {
        step(&mut self.state);
        // The first item shows its heading too.
        let selected = self.state.selected();
        self.scroll.scroll_to_item(if selected == 0 { 0 } else { selected + self.headings_before(selected) });
        cx.stop_propagation();
        cx.notify();
    }

    /// The headings are children of the list too.
    fn headings_before(&self, index: usize) -> usize {
        let first_session = self.first_session();
        usize::from(first_session > 0) + usize::from(index >= first_session)
    }

    /// The sessions are the last items.
    fn first_session(&self) -> usize {
        self.state.items().len() - self.state.sessions().count()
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
                Item::ShowUsage => app.show(Route::Usage, cx),
                Item::OpenSession(session) => app.open_session(&session.id, cx),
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
            .rounded(px(18.0))
            .bg(colors.card)
            .text_color(colors.ink)
            .shadow(vec![tokens::ring(colors.line, 1.0), tokens::shadow(0.22, 24.0, 60.0)])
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
        let mut rows: Vec<_> = self
            .state
            .items()
            .iter()
            .enumerate()
            .map(|(index, item)| self.row(index, item, cx).into_any_element())
            .collect();
        let sessions = rows.split_off(self.first_session());
        let nothing = match self.state.search() {
            Some(_) => "Searching the sessions…",
            None => "Nothing fits",
        };
        let is_empty = rows.is_empty() && sessions.is_empty();
        let nothing = div().px(px(12.0)).py(px(10.0)).text_color(colors(cx).secondary).child(nothing);
        div()
            .id("palette-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(6.0))
            .py(px(6.0))
            .when(is_empty, |list| list.child(nothing))
            .when(!rows.is_empty(), |list| list.child(heading("Actions", cx)).children(rows))
            .when(!sessions.is_empty(), |list| list.child(heading("Sessions", cx)).children(sessions))
    }

    fn row(&self, index: usize, item: &Item, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let pressed = colors.line;
        let is_selected = index == self.state.selected();
        let (name, label, keys) = describe(item);
        let snippet = match item {
            Item::OpenSession(Session { snippet, .. }) if !snippet.is_empty() => Some(snippet.clone()),
            _ => None,
        };
        div()
            .id(index)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(if snippet.is_some() { 54.0 } else { 40.0 }))
            .px(px(12.0))
            .rounded(px(9.0))
            .cursor_pointer()
            .when(is_selected, |row| row.bg(colors.fill))
            .active(move |row| row.bg(pressed))
            .child(icon(name, 16.0, colors.ink))
            .child(div().flex_1().min_w_0().child(div().truncate().child(label)).children(
                snippet.map(|snippet| {
                    div().truncate().text_caption().text_color(colors.secondary).child(snippet)
                }),
            ))
            .child(div().flex_none().text_size(tokens::scaled(13.0)).text_color(colors.secondary).child(keys))
            // Not `on_hover`: an item that opens under a resting mouse must not be selected.
            .on_mouse_move(cx.listener(move |palette, _, _, cx| palette.hover(index, cx)))
            .on_click(cx.listener(move |palette, _, _, cx| {
                palette.state.select(index);
                palette.run_selected(cx);
            }))
    }
}

/// The icon, the label, and what stands at the end of the row: the keys, or the folder.
fn describe(item: &Item) -> (IconName, SharedString, SharedString) {
    match item {
        Item::Action(shortcut) => {
            (action_icon(shortcut.action), shortcut.label.into(), shortcut.keys.join(KEY_GAP).into())
        }
        Item::StartIn(folder) => {
            (IconName::Folder, format!("Start a session in {}", folder.display()).into(), "".into())
        }
        Item::ShowUsage => (IconName::Dollar, state::USAGE.into(), "".into()),
        Item::OpenSession(session) => {
            let title = title_of(&session.title);
            (IconName::Chat, title.to_owned().into(), folder_name(&session.folder).into())
        }
    }
}

fn action_icon(action: UserAction) -> IconName {
    match action {
        UserAction::NewSession => IconName::SquarePen,
        UserAction::SwitchModel => IconName::Sparkle,
        UserAction::OpenFolder => IconName::Folder,
        UserAction::ToggleOutputPane => IconName::PanelRight,
        UserAction::EditTranscript => IconName::Edit,
        UserAction::FindInSession => IconName::Search,
        UserAction::RenameSession => IconName::Pen,
        UserAction::ToggleSidebar => IconName::PanelLeft,
        UserAction::PreviousSession => IconName::ArrowUp,
        UserAction::NextSession => IconName::ArrowDown,
        UserAction::Stop => IconName::Stop,
        _ => IconName::Gear,
    }
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .pt(px(12.0))
        .pb(px(8.0))
        .text_size(tokens::scaled(13.0))
        .line_height(tokens::scaled(16.0))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_open = self.is_open;
        let open = motion::presence("palette", is_open, motion::STANDARD, window, cx);
        let scrim = open.map(|t| {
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
                .bg(black().opacity(0.28 * t))
                .when(is_open, |scrim| {
                    scrim.occlude().on_click(cx.listener(|palette, _, _, cx| {
                        palette.app.update(cx, |app, cx| app.close_overlay(cx));
                    }))
                })
                .child(motion::surface(self.card(cx), is_open, t));
            // Above the sidebar of a narrow window, which is deferred too.
            deferred(scrim).with_priority(1)
        });
        div().absolute().inset_0().children(scrim)
    }
}
