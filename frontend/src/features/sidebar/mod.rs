//! Story F3: find my sessions. Their menu is in `session_menu`.

pub mod clock;
pub mod cost_card;
pub mod folders;
mod rename;
pub mod session_row;

use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, Instant},
};

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, FontWeight, ScrollHandle, SharedString,
    Stateful, Window, component::tooltip::Tooltip, div, prelude::*, px, white,
};

use crate::{
    actions::{UserAction, shortcut_of},
    app::{AppState, FolderGroup, Overlay, folder_name, group_by_folder},
    platform::KEY_GAP,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, scaled},
    },
    ui::{self, IconName},
    workspace::GAP,
};
use clock::Clock;
use folders::archived;
pub use folders::folders_by_age;
use rename::Rename;

const FOLDER_HEIGHT: f32 = 32.0;
/// The chats are smaller than their folders, so that they look like parts of them.
const CHAT_HEIGHT: f32 = 27.0;
/// From the right end of a row to the page.
const REACH: f32 = 2.0 * GAP;
/// Of more folders, the last used are shown.
pub const FOLDERS_SHOWN: usize = 6;
/// Of more chats in a folder, the last used are shown.
pub const CHATS_SHOWN: usize = 5;

pub struct Sidebar {
    app: Entity<AppState>,
    folded: HashSet<PathBuf>,
    /// Folders that show all their chats.
    unfolded: HashSet<PathBuf>,
    are_all_folders_shown: bool,
    is_archive_open: bool,
    rename: Option<Rename>,
    scroll: ScrollHandle,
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
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&app, window, |sidebar, _, window, cx| {
            sidebar.notice_arrival(cx);
            sidebar.follow_rename(window, cx);
            cx.notify();
        })
        .detach();
        keep_ages_fresh(cx);
        let known = app.read(cx).sessions.iter().map(|session| session.id.clone()).collect();
        Self {
            app,
            folded: HashSet::new(),
            unfolded: HashSet::new(),
            are_all_folders_shown: false,
            is_archive_open: false,
            rename: None,
            scroll: ScrollHandle::new(),
            known,
            arrival: None,
        }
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
        let button = |id, icon, about: &'static str, action| {
            ui::round_button(id, icon, cx)
                .tooltip(move |window, cx| Tooltip::new(about).build(window, cx))
                .on_click(self.run(action))
        };
        let new_session = button("new-session", IconName::SquarePen, "New session", UserAction::NewSession);
        let fold = button("fold", IconName::PanelLeft, "Hide sidebar", UserAction::ToggleSidebar);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .px(px(6.0))
            .pb(px(14.0))
            .child(ui::logo(px(28.0), cx))
            .child(div().flex_1().child(ui::title("Codez", 17.0, FontWeight::SEMIBOLD, -0.01)))
            .child(new_session)
            .child(fold)
    }

    fn search(&self, cx: &Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let hovered = colors.ink.opacity(0.09);
        let keys = div()
            .flex_none()
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(5.0))
            .bg(colors.on_shell)
            .text_size(scaled(11.5))
            .children(shortcut_of(UserAction::OpenPalette).map(|shortcut| shortcut.keys.join(KEY_GAP)));
        search_box(cx)
            .id("search")
            .cursor_pointer()
            .hover(move |field| field.bg(hovered))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.toggle_overlay(Overlay::Palette, cx));
            }))
            .child(div().flex_1().child("Search"))
            .child(keys)
    }

    /// The open chat, and the one that gets a new name.
    fn is_always_shown(&self, id: &str, cx: &App) -> bool {
        let is_renamed = self.rename.as_ref().is_some_and(|rename| rename.id == id);
        is_renamed || self.app.read(cx).current.as_deref() == Some(id)
    }

    /// A folder and its chats. The open chat is always shown, also if the folder is folded.
    fn folder_rows(
        &self,
        group: &FolderGroup,
        order: usize,
        clock: Clock,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let is_folded = self.folded.contains(group.path);
        let shows_all = self.unfolded.contains(group.path);
        let app = self.app.read(cx);
        let (shown, hidden): (Vec<_>, Vec<_>) =
            group.sessions.iter().enumerate().partition(|(place, session)| {
                self.is_always_shown(&session.id, cx) || !is_folded && (shows_all || *place < CHATS_SHOWN)
            });
        let is_working_unseen = hidden.iter().any(|(_, session)| app.is_working(&session.id));
        let mut rows = vec![folder_row(group, order, is_folded, is_working_unseen, cx).into_any_element()];
        rows.extend(shown.into_iter().map(|(_, session)| self.session_row(session, clock, cx)));
        if !is_folded && !hidden.is_empty() {
            let folder = group.path.to_path_buf();
            let show = cx.listener(move |sidebar, _: &ClickEvent, _, cx| {
                sidebar.unfolded.insert(folder.clone());
                cx.notify();
            });
            let label = format!("Show all {}", group.sessions.len());
            let id = SharedString::from(format!("all of {}", group.path.display()));
            rows.push(more_row(id, IconName::ChevronDown, label, cx).on_click(show).into_any_element());
        }
        rows
    }

    /// The folders that were not used for the longest time are behind one row.
    fn more_folders(&self, number: usize, cx: &Context<Self>) -> AnyElement {
        let label = format!("{number} more folder{}", if number == 1 { "" } else { "s" });
        more_row("more-folders", IconName::ChevronRight, label, cx)
            .mt(px(10.0))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.are_all_folders_shown = true;
                cx.notify();
            }))
            .into_any_element()
    }

    /// At the end of the list, and only if there is something in it.
    fn archive_rows(&self, clock: Clock, cx: &Context<Self>) -> Vec<AnyElement> {
        let sessions = archived(&self.app.read(cx).sessions);
        if sessions.is_empty() {
            return Vec::new();
        }
        let toggle = cx.listener(|sidebar, _: &ClickEvent, _, cx| {
            sidebar.is_archive_open ^= true;
            cx.notify();
        });
        let tile = ui::color_tile(tokens::tile::GREY, 20.0).child(ui::icon(IconName::Archive, 12.0, white()));
        let count = quiet_text(sessions.len().to_string(), cx);
        let archive = fold_row("archived", tile, "Archived".into(), count, !self.is_archive_open, cx);
        let mut rows = vec![archive.on_click(toggle).into_any_element()];
        if self.is_archive_open {
            rows.extend(sessions.iter().map(|session| self.session_row(session, clock, cx)));
        }
        rows
    }

    /// Settings, and what today cost.
    fn bottom(&self, clock: Clock, cx: &Context<Self>) -> Div {
        let settings = ui::round_button("settings", IconName::Tune, cx)
            .tooltip(|window, cx| Tooltip::new("Settings").build(window, cx))
            .on_click(self.run(UserAction::OpenSettings));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pt(px(16.0))
            .pb(px(2.0))
            .child(settings)
            .child(self.costs(clock, cx))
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
fn folder_row(
    group: &FolderGroup,
    order: usize,
    is_folded: bool,
    is_working_unseen: bool,
    cx: &Context<Sidebar>,
) -> Stateful<Div> {
    let folder = group.path.to_path_buf();
    let name = folder_name(group.path);
    let add = add_button(cx).on_click(cx.listener({
        let folder = folder.clone();
        move |sidebar, _, _, cx| {
            // The row below would fold.
            cx.stop_propagation();
            sidebar.app.update(cx, |app, cx| app.new_session_in(Some(folder.clone()), cx));
        }
    }));
    let id = SharedString::from(folder.display().to_string());
    let tile = ui::letter_tile(&name, order, 20.0);
    let end = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.0))
        .when(is_working_unseen, |end| end.child(ui::working_dot("hidden-work", cx)))
        .child(add)
        .when(is_folded, |end| end.child(quiet_text(group.sessions.len().to_string(), cx)));
    fold_row(id, tile, name, end, is_folded, cx).on_click(cx.listener(move |sidebar, _, _, cx| {
        if !sidebar.folded.remove(&folder) {
            sidebar.folded.insert(folder.clone());
        }
        cx.notify();
    }))
}

/// A row that folds the rows below it. Its arrow is seen only if the row is folded, or while the mouse
/// is on it.
fn fold_row(
    id: impl Into<ElementId>,
    tile: Div,
    name: String,
    end: Div,
    is_folded: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.on_shell;
    let chevron = if is_folded { IconName::ChevronRight } else { IconName::ChevronDown };
    let chevron = div()
        .flex_none()
        .when(!is_folded, |chevron| chevron.invisible().group_hover("row", |chevron| chevron.visible()))
        .child(ui::icon(chevron, 12.0, colors.quiet));
    div()
        .id(id)
        .group("row")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.0))
        .h(px(FOLDER_HEIGHT))
        .mt(px(10.0))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |row| row.bg(hovered))
        .child(tile)
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(end)
        .child(chevron)
}

/// A row that shows more rows.
fn more_row(id: impl Into<ElementId>, chevron: IconName, label: String, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.on_shell;
    let chevron =
        div().flex().flex_none().justify_center().w(px(20.0)).child(ui::icon(chevron, 12.0, colors.quiet));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.0))
        .h(px(CHAT_HEIGHT))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .text_caption()
        .text_color(colors.quiet)
        .child(chevron)
        .child(label)
}

/// A count, a time or a small fact at the end of a row.
pub fn quiet_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(scaled(11.5))
        .font_weight(FontWeight::NORMAL)
        .text_color(colors(cx).quiet)
        .child(text.into())
}

/// The field of a search on the shell, with its icon. The settings have the same one.
pub fn search_box(cx: &App) -> Div {
    let colors = colors(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(9.0))
        .bg(colors.on_shell)
        .text_color(colors.secondary)
        .child(ui::icon(IconName::Search, 15.0, colors.secondary))
}

/// Shown while the mouse is on the row of a folder.
fn add_button(cx: &App) -> Stateful<Div> {
    ui::round_button("add-session", IconName::Plus, cx)
        .size(px(22.0))
        .mr(px(-4.0))
        .invisible()
        .group_hover("row", |button| button.visible())
        .tooltip(|window, cx| Tooltip::new("New session here").build(window, cx))
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = Clock::read();
        let sessions = &self.app.read(cx).sessions;
        let groups = group_by_folder(sessions);
        let colors_of = folders_by_age(sessions);
        let (shown, hidden): (Vec<_>, Vec<_>) = groups.iter().enumerate().partition(|(place, group)| {
            let has_shown = |session: &&SessionInfo| self.is_always_shown(&session.id, cx);
            self.are_all_folders_shown || *place < FOLDERS_SHOWN || group.sessions.iter().any(has_shown)
        });
        let rows = shown.into_iter().flat_map(|(_, group)| {
            let order = colors_of.iter().position(|folder| *folder == group.path).unwrap_or_default();
            self.folder_rows(group, order, clock, cx)
        });
        let list = div()
            .id("sessions")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            // The list goes up to the page, so that the bubble of the open chat can reach it.
            .mr(px(-REACH - 1.0))
            .pr(px(REACH + 1.0))
            .pt(px(6.0))
            .pb(px(20.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(ui::bubble())
            .children(rows)
            .when(!hidden.is_empty(), |list| list.child(self.more_folders(hidden.len(), cx)))
            .children(self.archive_rows(clock, cx));
        div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(8.0))
            .child(self.header(cx))
            .child(self.search(cx))
            .child(list)
            .child(self.bottom(clock, cx))
    }
}
