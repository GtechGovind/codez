//! Story F3: find my sessions. Their menu is in `session_menu`.

pub mod clock;
pub mod folders;
mod rename;
mod selecting;
pub mod selection;
pub mod session_row;
pub mod subchats;
pub mod usage_card;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, FontWeight, Hsla,
    KeyDownEvent, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px, white,
};

use crate::{
    actions::{Run, UserAction, shortcut_of},
    app::{AppState, FolderGroup, Overlay, Route, Status, folder_name, group_by_folder},
    platform::KEY_GAP,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{self, scaled},
    },
    ui::{self, IconName},
};
use clock::Clock;
pub use folders::folders_by_age;
use folders::{archived, archived_ids};
use rename::Rename;
use session_row::{Branch, slot};
use subchats::Folded;

const FOLDER_HEIGHT: f32 = 32.0;
/// Above a folder, and above the row that shows more of them.
const FOLDER_GAP: f32 = 10.0;
/// The chats are smaller than their folders, so that they look like parts of them.
const CHAT_HEIGHT: f32 = 28.0;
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
    /// The open session when the list was drawn last, to notice that another one was opened.
    current: Option<String>,
    /// Takes the keys while chats are picked: Backspace, Delete and ⌘A.
    focus: FocusHandle,
    was_selecting: bool,
}

/// A session that was just created, or that came back from the archive. Its row slides in.
struct Arrival {
    id: String,
    at: Instant,
}

/// How far each row is there, from 0 to 1, by its key. A row that is gone is not in it.
type Shown = HashMap<SharedString, f32>;

const MORE_FOLDERS: &str = "more-folders";

fn folder_key(folder: &Path) -> SharedString {
    format!("folder {}", folder.display()).into()
}

fn show_all_key(folder: &Path) -> SharedString {
    format!("all of {}", folder.display()).into()
}

fn archive_key(session: &SessionInfo) -> SharedString {
    format!("archived {}", session.id).into()
}

impl Sidebar {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&app, window, |sidebar, _, window, cx| {
            sidebar.notice_arrival(cx);
            sidebar.follow_current(cx);
            sidebar.follow_rename(window, cx);
            sidebar.follow_selection(window, cx);
            cx.notify();
        })
        .detach();
        keep_ages_fresh(cx);
        let known = listed(&app.read(cx).sessions).map(|session| session.id.clone()).collect();
        let current = app.read(cx).current.clone();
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
            current,
            focus: cx.focus_handle(),
            was_selecting: false,
        }
    }

    /// Picking chats, also from the menu, gives the keys to the list.
    fn follow_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        // The picked chats went another way, such as archived from their menu.
        if app.selection.as_ref().is_some_and(|selection| selection.is_empty(&app.sessions)) {
            self.app.update(cx, |app, cx| app.end_selection(cx));
        }
        let is_selecting = self.app.read(cx).selection.is_some();
        if is_selecting && !self.was_selecting {
            window.focus(&self.focus, cx);
        }
        self.was_selecting = is_selecting;
    }

    /// A session that is opened, such as from the search, unfolds its folder so that its row shows. Once it
    /// is open, folding its folder hides it too. Its subchats show, or those of its parent if it is one.
    fn follow_current(&mut self, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        if app.current == self.current {
            return;
        }
        self.current = app.current.clone();
        let current = app.current.as_deref();
        let Some(session) = app.sessions.iter().find(|session| Some(session.id.as_str()) == current) else {
            return;
        };
        self.folded.remove(&session.folder);
        // So that the open chat shows its subchats, and an open subchat its row.
        let session = session.clone();
        cx.default_global::<Folded>().open_for(&session);
    }

    /// Runs on each change of the app, such as each part of a reply: the ids are copied only when the list
    /// has changed.
    fn notice_arrival(&mut self, cx: &Context<Self>) {
        let sessions = &self.app.read(cx).sessions;
        let mut has_new = false;
        for session in listed(sessions).filter(|session| !self.known.contains(&session.id)) {
            self.folded.remove(&session.folder);
            self.arrival = Some(Arrival { id: session.id.clone(), at: Instant::now() });
            has_new = true;
        }
        if has_new || listed(sessions).count() != self.known.len() {
            self.known = listed(sessions).map(|session| session.id.clone()).collect();
        }
    }

    fn is_arriving(&self, id: &str) -> bool {
        self.arrival.as_ref().is_some_and(|arrival| arrival.id == id && arrival.at.elapsed() < motion::GENTLE)
    }

    fn header(&self, cx: &App) -> Div {
        let button = |id, icon, about: &'static str, action| {
            ui::round_button(id, icon, cx).tooltip(ui::tooltip(about)).on_click(self.run(action))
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
        let (hovered, pressed) = (colors.ink.opacity(0.09), colors.ink.opacity(0.13));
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
            .active(move |field| field.bg(pressed))
            .on_click(cx.listener(|sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.toggle_overlay(Overlay::Palette, cx));
            }))
            .child(div().flex_1().child("Search"))
            .child(keys)
    }

    /// The open chat, and the one that gets a new name.
    fn is_always_shown(&self, id: &str, cx: &App) -> bool {
        self.is_renamed(id) || self.app.read(cx).current.as_deref() == Some(id)
    }

    fn is_renamed(&self, id: &str) -> bool {
        self.rename.as_ref().is_some_and(|rename| rename.id == id)
    }

    /// Whether the row of a chat shows besides the ones in its folder's limit: the open chat does, unless
    /// its folder is folded, and the one that gets a new name always does.
    fn is_forced(&self, id: &str, is_open: bool, cx: &App) -> bool {
        self.is_renamed(id) || (is_open && self.is_always_shown(id, cx))
    }

    /// The open chat, if it is in this folder and the folder is folded: then its ring is on the folder.
    fn hidden_open(&self, group: &FolderGroup, cx: &App) -> bool {
        let app = self.app.read(cx);
        let is_chat_shown = matches!(app.route, Route::Session | Route::Transcript);
        let current = app.current.as_deref();
        is_chat_shown
            && self.folded.contains(group.path)
            && group.sessions.iter().any(|session| Some(session.id.as_str()) == current)
    }

    /// The last used folders, and those with a chat that is always shown.
    fn is_folder_shown(&self, place: usize, group: &FolderGroup, cx: &App) -> bool {
        place < FOLDERS_SHOWN || group.sessions.iter().any(|session| self.is_always_shown(&session.id, cx))
    }

    /// Every row the list can have, by its key, and whether it shows now. The open chat shows besides the
    /// folder's limit, but not in a folded folder: then its ring is on the folder.
    fn rows_to_show(&self, cx: &App) -> Vec<(SharedString, bool)> {
        let app = self.app.read(cx);
        let (sessions, current) = (&app.sessions, app.current.as_deref());
        let folded_subchats = cx.try_global::<Folded>();
        let mut rows = Vec::new();
        let mut has_hidden_folders = false;
        for (place, group) in group_by_folder(sessions).iter().enumerate() {
            let is_shown = self.is_folder_shown(place, group, cx);
            has_hidden_folders |= !is_shown;
            let is_shown = is_shown || self.are_all_folders_shown;
            let is_open = is_shown && !self.folded.contains(group.path);
            let shows_all = self.unfolded.contains(group.path);
            rows.push((folder_key(group.path), is_shown));
            let mut has_hidden_chats = false;
            // Subchats come with their parent, and do not count.
            let (mut place, mut is_parent_shown) = (0, false);
            for session in &group.sessions {
                let is_forced = self.is_forced(&session.id, is_open, cx);
                let is_shown = match group.is_subchat(session) {
                    true => {
                        is_parent_shown
                            && !folded_subchats.is_some_and(|folded| folded.hides(group, session, current))
                    }
                    false => {
                        place += 1;
                        is_parent_shown = (is_open && (shows_all || place <= CHATS_SHOWN)) || is_forced;
                        is_parent_shown
                    }
                };
                let is_shown = is_shown || is_forced;
                has_hidden_chats |= !is_shown;
                rows.push((session.id.clone().into(), is_shown));
            }
            // Once all show, the same row folds them again.
            let can_fold = shows_all && place > CHATS_SHOWN;
            rows.push((show_all_key(group.path), is_open && (has_hidden_chats || can_fold)));
        }
        rows.push((MORE_FOLDERS.into(), has_hidden_folders && !self.are_all_folders_shown));
        rows.extend(
            archived(sessions).into_iter().map(|session| (archive_key(session), self.is_archive_open)),
        );
        rows
    }

    /// Moves every row a bit further to where it should be.
    fn shown_rows(&self, window: &mut Window, cx: &mut App) -> Shown {
        let mut shown = Shown::new();
        for (key, is_shown) in self.rows_to_show(cx) {
            let open = if is_shown { 1.0 } else { 0.0 };
            let open = motion::glide(key.clone(), open, motion::STANDARD, window, cx);
            if is_shown || open > 0.0 {
                shown.insert(key, open);
            }
        }
        if let Some(arrival) = &self.arrival
            && let Some(open) = shown.get_mut(arrival.id.as_str())
        {
            *open = motion::ease(motion::passed(arrival.at, motion::GENTLE, window, cx));
        }
        shown
    }

    /// A folder and its chats.
    fn folder_rows(
        &self,
        group: &FolderGroup,
        order: usize,
        shown: &Shown,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(open) = shown.get(&folder_key(group.path)) else { return Vec::new() };
        let is_folded = self.folded.contains(group.path);
        let app = self.app.read(cx);
        let row_of = |session: &SessionInfo| shown.get(session.id.as_str()).copied();
        let is_working = |session: &SessionInfo| matches!(app.status_of(session), Status::Working { .. });
        let is_working_unseen =
            group.sessions.iter().any(|session| row_of(session).is_none() && is_working(session));
        let is_asking = |session: &SessionInfo| app.status_of(session) == Status::Asks;
        let is_asking_unseen =
            group.sessions.iter().any(|session| row_of(session).is_none() && is_asking(session));
        // Counted here once, as each row would go through the whole list.
        let mut branches: HashMap<&str, Branch> = HashMap::new();
        for session in group.sessions.iter().filter(|session| group.is_subchat(session)) {
            branches.entry(&session.id).or_default().is_subchat = true;
            let parent = branches.entry(session.parent.as_deref().unwrap_or_default()).or_default();
            parent.count += 1;
            parent.is_working |= is_working(session);
        }
        let ring = self.hidden_open(group, cx).then(|| (folder_key(group.path), ui::folder_color(order)));
        let folder = folder_row(group, order, is_folded, (is_working_unseen, is_asking_unseen), ring, cx);
        let mut rows = vec![slot(folder, FOLDER_GAP + FOLDER_HEIGHT, *open)];
        rows.extend(group.sessions.iter().filter_map(|session| {
            let branch = branches.get(session.id.as_str()).copied().unwrap_or_default();
            Some(self.session_row(session, ui::folder_color(order), row_of(session)?, branch, cx))
        }));
        let key = show_all_key(group.path);
        if let Some(open) = shown.get(&key) {
            let folder = group.path.to_path_buf();
            let shows_all = self.unfolded.contains(group.path);
            let show = cx.listener(move |sidebar, _: &ClickEvent, _, cx| {
                if !sidebar.unfolded.remove(&folder) {
                    sidebar.unfolded.insert(folder.clone());
                }
                cx.notify();
            });
            let (sign, label) = match shows_all {
                true => (IconName::ChevronUp, "Show fewer".to_owned()),
                false => (IconName::ChevronDown, format!("Show all {}", group.chats())),
            };
            let row = more_row(key, sign, label, cx).on_click(show);
            rows.push(slot(row, CHAT_HEIGHT, *open));
        }
        rows
    }

    /// The folders that were not used for the longest time are behind one row.
    fn more_folders(&self, number: usize, open: f32, cx: &Context<Self>) -> AnyElement {
        let label = format!("{number} more folder{}", if number == 1 { "" } else { "s" });
        let row = more_row(MORE_FOLDERS, IconName::ChevronRight, label, cx).mt(px(FOLDER_GAP)).on_click(
            cx.listener(|sidebar, _, _, cx| {
                sidebar.are_all_folders_shown = true;
                cx.notify();
            }),
        );
        slot(row, FOLDER_GAP + CHAT_HEIGHT, open)
    }

    /// At the end of the list, and only if there is something in it.
    fn archive_rows(&self, shown: &Shown, cx: &Context<Self>) -> Vec<AnyElement> {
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
        let archive = fold_row("archived", tile, "Archived".into(), count, !self.is_archive_open, None, cx);
        let mut rows = vec![archive.on_click(toggle).into_any_element()];
        let color = tokens::hex(tokens::tile::GREY);
        // Subchats fold with their parent in the folders only.
        let ids = archived_ids(&sessions);
        rows.extend(sessions.iter().filter_map(|session| {
            let open = shown.get(&archive_key(session))?;
            let is_subchat = session.parent.as_deref().is_some_and(|parent| ids.contains(parent));
            let branch = Branch { is_subchat, ..Branch::default() };
            Some(self.session_row(session, color, *open, branch, cx))
        }));
        rows
    }

    /// Settings, and what today used.
    fn bottom(&self, clock: Clock, cx: &Context<Self>) -> Div {
        let settings = ui::round_button("settings", IconName::Tune, cx)
            .tooltip(ui::tooltip("Settings"))
            .on_click(self.run(UserAction::OpenSettings));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pt(px(16.0))
            .pb(px(2.0))
            .child(settings)
            .child(self.usage_card(clock, cx))
    }

    /// A click does the same as the shortcut of `action`.
    /// As the shortcut would, so that the window can take it first, such as Hide in a narrow window.
    fn run(&self, action: UserAction) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        move |_, window, cx| window.dispatch_action(Box::new(Run(action)), cx)
    }
}

/// The sessions that are not in the archive.
fn listed(sessions: &[SessionInfo]) -> impl Iterator<Item = &SessionInfo> {
    sessions.iter().filter(|session| !session.is_archived)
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
    // Whether a chat that is not shown works, and whether one asks.
    (is_working_unseen, is_asking_unseen): (bool, bool),
    ring: Option<ui::Open>,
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
        .when(is_asking_unseen, |end| end.child(ui::dot(Some(colors(cx).accent), cx)))
        .when(is_working_unseen, |end| end.child(ui::working_dot("hidden-work", cx)))
        .child(add)
        .when(is_folded, |end| end.child(quiet_text(group.chats().to_string(), cx)));
    fold_row(id, tile, name, end, is_folded, ring, cx).on_click(cx.listener(move |sidebar, _, _, cx| {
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
    ring: Option<ui::Open>,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let (hovered, pressed) = (colors.on_shell, pressed(colors.on_shell));
    let chevron = div().flex_none().child(ui::Chevron::new("chevron", is_folded, 12.0, colors.quiet));
    div()
        .id(id)
        .group("row")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.0))
        .h(scaled(FOLDER_HEIGHT))
        .mt(px(FOLDER_GAP))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |row| row.bg(hovered))
        .active(move |row| row.bg(pressed))
        .child(tile.relative().child(ui::thread_start(ring)))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(end)
        .child(chevron)
}

/// A row that shows more rows.
fn more_row(id: impl Into<ElementId>, chevron: IconName, label: String, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let (hovered, pressed) = (colors.on_shell, pressed(colors.on_shell));
    let chevron =
        div().flex().flex_none().justify_center().w(px(20.0)).child(ui::icon(chevron, 12.0, colors.quiet));
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.0))
        .h(scaled(CHAT_HEIGHT))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .active(move |row| row.bg(pressed))
        .text_caption()
        .text_color(colors.quiet)
        .child(chevron)
        .child(label)
}

/// A row of the shell while the mouse is down on it. `hovered` is its colour before that.
fn pressed(hovered: Hsla) -> Hsla {
    Hsla { a: hovered.a * 1.8, ..hovered }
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
        .tooltip(ui::tooltip("New session here"))
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = Clock::read();
        let shown = self.shown_rows(window, cx);
        let sessions = &self.app.read(cx).sessions;
        let groups = group_by_folder(sessions);
        let colors_of = folders_by_age(sessions);
        let is_more = |(place, group): &(usize, &FolderGroup)| !self.is_folder_shown(*place, group, cx);
        let more = groups.iter().enumerate().filter(is_more).count();
        let rows = groups.iter().flat_map(|group| {
            let order = colors_of.iter().position(|folder| *folder == group.path).unwrap_or_default();
            self.folder_rows(group, order, &shown, cx)
        });
        let list = div()
            .id("sessions")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .pt(px(6.0))
            .pb(px(20.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(ui::thread())
            .children(rows)
            .children(shown.get(MORE_FOLDERS).map(|open| self.more_folders(more, *open, cx)))
            .children(self.archive_rows(&shown, cx));
        let is_selecting = self.app.read(cx).selection.is_some();
        div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(8.0))
            // Only then, so that a click in the list does not take the keys from the message box.
            .when(is_selecting, |sidebar| {
                sidebar.track_focus(&self.focus).on_key_down(
                    cx.listener(|sidebar, event: &KeyDownEvent, _, cx| sidebar.on_selection_key(event, cx)),
                )
            })
            .child(self.header(cx))
            .child(self.search(cx))
            .child(list)
            .child(match is_selecting {
                true => self.selection_bar(cx),
                false => self.bottom(clock, cx),
            })
    }
}
