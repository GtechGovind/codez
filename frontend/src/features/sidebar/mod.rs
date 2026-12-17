//! Stories F3 and F15: find and manage my sessions.

pub mod clock;
pub mod cost_card;
pub mod folders;
mod menu;
pub mod session_row;

use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, Entity, FontWeight, Hsla, SharedString, Stateful, Window,
    component::tooltip::Tooltip, div, prelude::*, px,
};

use crate::{
    actions::{UserAction, shortcut_of},
    app::{AppState, FolderGroup, Overlay, folder_name, group_by_folder},
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui::{self, IconName},
};
use clock::Clock;
use menu::SessionMenu;

const ROW_HEIGHT: f32 = 34.0;

pub struct Sidebar {
    app: Entity<AppState>,
    folded: HashSet<PathBuf>,
    menu: Option<SessionMenu>,
    /// The ids of the sessions in the list, to notice a new one.
    known: HashSet<String>,
    arrival: Option<Arrival>,
}

/// A session that was just created. Its row slides in.
struct Arrival {
    id: String,
    at: Instant,
}

impl Sidebar {
    pub fn new(app: Entity<AppState>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |sidebar, _, cx| {
            sidebar.notice_arrival(cx);
            cx.notify();
        })
        .detach();
        keep_ages_fresh(cx);
        let known = app.read(cx).sessions.iter().map(|session| session.id.clone()).collect();
        Self { app, folded: HashSet::new(), menu: None, known, arrival: None }
    }

    fn notice_arrival(&mut self, cx: &Context<Self>) {
        for session in &self.app.read(cx).sessions {
            if !self.known.contains(&session.id) {
                self.known.insert(session.id.clone());
                self.folded.remove(&session.folder);
                self.arrival = Some(Arrival { id: session.id.clone(), at: Instant::now() });
            }
        }
    }

    fn is_arriving(&self, id: &str) -> bool {
        self.arrival.as_ref().is_some_and(|arrival| arrival.id == id && arrival.at.elapsed() < motion::GENTLE)
    }

    fn header(&self, cx: &App) -> Div {
        let fold = ui::round_button("fold", IconName::PanelLeft, cx)
            .size(px(28.0))
            .tooltip(|window, cx| Tooltip::new("Hide sidebar").build(window, cx))
            .on_click(self.run(UserAction::ToggleSidebar));
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .pl(px(6.0))
            .pr(px(8.0))
            .child(ui::logo(px(28.0), cx))
            .child(div().flex_1().text_size(scaled(16.0)).font_weight(FontWeight::SEMIBOLD).child("Codez"))
            .child(fold)
    }

    fn actions(&self, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        let hovered = colors.ink.opacity(0.88);
        let new_session = div()
            .id("new-session")
            .flex()
            .flex_1()
            .items_center()
            .gap(px(9.0))
            .h(px(36.0))
            .px(px(12.0))
            .rounded(radius::ROW)
            .bg(colors.ink)
            .text_color(colors.on_ink)
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .on_click(self.run(UserAction::NewSession))
            .child(ui::icon(IconName::Plus, 14.0, colors.on_ink))
            .child(div().flex_1().text_ui().font_weight(FontWeight::MEDIUM).child("New session"))
            .child(keys_of(UserAction::NewSession).opacity(0.6));
        let search = ui::round_button("search", IconName::Search, cx)
            .size(px(36.0))
            .border_1()
            .border_color(hairline(cx))
            .bg(colors.sheet)
            .tooltip(|window, cx| Tooltip::new("Search and actions").build(window, cx))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.toggle_overlay(Overlay::Palette, cx));
            }));
        div().flex().gap(px(6.0)).child(new_session).child(search)
    }

    fn folders_title(&self, cx: &App) -> Div {
        let add = add_button("add-folder", "Open a folder", cx).on_click(self.run(UserAction::OpenFolder));
        div()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(10.0))
            .pr(px(6.0))
            .text_size(scaled(12.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors(cx).secondary)
            .child("Folders")
            .child(add)
    }

    fn folder_rows(&self, group: &FolderGroup, clock: Clock, cx: &Context<Self>) -> Vec<AnyElement> {
        let is_folded = self.folded.contains(group.path);
        let mut rows = vec![folder_row(group, is_folded, cx).into_any_element()];
        if !is_folded {
            rows.extend(group.sessions.iter().map(|session| self.session_row(session, clock, cx)));
        }
        rows
    }

    fn settings_row(&self, cx: &App) -> Stateful<Div> {
        let colors = colors(cx);
        let hovered = hairline(cx);
        div()
            .id("settings")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(ROW_HEIGHT))
            .px(px(10.0))
            .rounded(radius::ROW)
            .cursor_pointer()
            .hover(move |row| row.bg(hovered))
            .on_click(self.run(UserAction::OpenSettings))
            .child(ui::icon(IconName::SlidersHorizontal, 16.0, colors.ink))
            .child(div().flex_1().text_ui().child("Settings"))
            .child(keys_of(UserAction::OpenSettings).text_color(colors.secondary))
    }

    /// A click does the same as the shortcut of `action`.
    fn run(&self, action: UserAction) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let app = self.app.clone();
        move |_, _, cx| app.update(cx, |app, cx| app.run(action, cx))
    }
}

/// The ages in the list, such as `42m`, change without any event.
fn keep_ages_fresh(cx: &Context<Sidebar>) {
    cx.spawn(async move |sidebar, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(60)).await;
            if sidebar.update(cx, |_, cx| cx.notify()).is_err() {
                return;
            }
        }
    })
    .detach();
}

/// A click folds the folder, or opens it again.
fn folder_row(group: &FolderGroup, is_folded: bool, cx: &Context<Sidebar>) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = hairline(cx);
    let chevron = if is_folded { IconName::ChevronRight } else { IconName::ChevronDown };
    let count =
        div().text_size(scaled(12.0)).text_color(colors.secondary).child(group.sessions.len().to_string());
    let folder = group.path.to_path_buf();
    let add = add_button("add-session", "New session here", cx).on_click(cx.listener({
        let folder = folder.clone();
        move |sidebar, _, _, cx| {
            // The row below would fold.
            cx.stop_propagation();
            sidebar.app.update(cx, |app, cx| app.new_session_in(Some(folder.clone()), cx));
        }
    }));
    div()
        .id(SharedString::from(folder.display().to_string()))
        .group("row")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(ROW_HEIGHT))
        .pl(px(8.0))
        .pr(px(11.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .on_click(cx.listener(move |sidebar, _, _, cx| {
            if !sidebar.folded.remove(&folder) {
                sidebar.folded.insert(folder.clone());
            }
            cx.notify();
        }))
        .child(ui::icon(chevron, 12.0, colors.secondary))
        .child(ui::icon(IconName::Folder, 16.0, colors.ink))
        .child(div().flex_1().min_w_0().truncate().text_ui().child(folder_name(group.path)))
        .child(row_end(count, add))
}

/// The end of a row: a text, and a button in its place while the mouse is on the row.
fn row_end(text: Div, button: Stateful<Div>) -> Div {
    let button = div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(px(-5.0))
        .flex()
        .items_center()
        .invisible()
        .group_hover("row", |button| button.visible())
        .child(button);
    let text = text.group_hover("row", |text| text.invisible());
    div().relative().flex_none().child(text).child(button)
}

fn add_button(id: &'static str, tooltip: &'static str, cx: &App) -> Stateful<Div> {
    ui::round_button(id, IconName::Plus, cx)
        .size(px(24.0))
        .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
}

/// The shortcut as the design writes it: `Ctrl N`.
fn keys_of(action: UserAction) -> Div {
    let keys = shortcut_of(action).map(|shortcut| shortcut.keys.join(" "));
    div().flex_none().text_size(scaled(12.0)).children(keys)
}

/// On the shell: the border of a card, and the background of a hovered row.
fn hairline(cx: &App) -> Hsla {
    colors(cx).ink.opacity(0.06)
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = Clock::read();
        let groups = group_by_folder(&self.app.read(cx).sessions);
        let rows = groups.iter().flat_map(|group| self.folder_rows(group, clock, cx));
        let list =
            div().id("sessions").flex().flex_col().flex_1().min_h_0().overflow_y_scroll().children(rows);
        div()
            .flex()
            .flex_col()
            .size_full()
            .pl(px(8.0))
            .pr(px(6.0))
            .pb(px(2.0))
            .child(self.header(cx))
            .child(self.actions(cx).mt(px(16.0)))
            .child(self.folders_title(cx).mt(px(10.0)))
            .child(list)
            .child(div().flex_none().mt(px(8.0)).mb(px(6.0)).child(self.cost_card(clock, cx)))
            .child(self.settings_row(cx))
            .children(self.menu.as_ref().map(|menu| self.session_menu(menu, cx)))
    }
}
