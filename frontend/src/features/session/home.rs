//! Home: pick a folder, and say what to build.

use std::path::{Path, PathBuf};

use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, FontWeight, ScrollHandle,
    SharedString, Stateful, Window, anchored,
    component::input::{Input, InputEvent, InputState},
    deferred, div, hsla,
    prelude::*,
    px, relative, white,
};

use super::{attach_box::drop_zone, composer::Composer, controls::chevron};
use crate::workspace::COMPACT_WIDTH;
use crate::{
    actions::{Run, UserAction, shortcut_of},
    app::{AppEvent, AppState, FolderGroup, folder_name, group_by_folder},
    features::sidebar::{clock::Clock, folders_by_age, quiet_text},
    paths::short_path,
    platform::KEY_GAP,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, ring, scaled, shadow, text_size, tile},
    },
    ui::{self, IconName, color_tile, icon, letter_tile, round_button, title},
};

const WIDTH: f32 = 760.0;
/// The other folders are in the menu.
const TABS: usize = 3;
const TAB_HEIGHT: f32 = 42.0;
const MENU_WIDTH: f32 = 440.0;
const MENU_ROW_HEIGHT: f32 = 40.0;
/// The list scrolls to the others.
const MENU_ROWS: usize = 6;
/// How many characters of a path fit beside the name.
const LONGEST_PATH: usize = 30;

pub struct Home {
    app: Entity<AppState>,
    composer: Entity<Composer>,
    is_menu_open: bool,
    /// Finds a folder in the menu.
    search: Entity<InputState>,
    /// The folders in the menu. They stay as they are while the menu closes.
    found: Vec<Folder>,
    scroll: ScrollHandle,
}

/// A folder that can be chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub path: PathBuf,
    /// `None` if it has no session yet.
    pub used_at: Option<u64>,
}

impl Home {
    pub fn new(
        app: Entity<AppState>,
        composer: Entity<Composer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a folder"));
        cx.subscribe(&search, |home, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                if let Some(folder) = home.found(cx).into_iter().next() {
                    home.use_folder(folder.path, cx);
                }
            }
            InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();
        Self { app, composer, is_menu_open: false, search, found: Vec::new(), scroll: ScrollHandle::new() }
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_menu_open = true;
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.is_menu_open {
            self.is_menu_open = false;
            self.app.update(cx, |_, cx| cx.emit(AppEvent::FocusComposer));
        }
        cx.notify();
    }

    /// Esc closes the menu. Everything else is for the app.
    fn on_shortcut(&mut self, run: &Run, _: &mut Window, cx: &mut Context<Self>) {
        match run.0 {
            UserAction::Stop if self.is_menu_open => self.close_menu(cx),
            _ => cx.propagate(),
        }
    }

    fn use_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.app.update(cx, |app, cx| app.new_session_in(Some(folder), cx));
    }

    fn folders(&self, cx: &App) -> Vec<Folder> {
        let app = self.app.read(cx);
        folders(&group_by_folder(&app.sessions), app.folder())
    }

    /// The folders of the menu that fit what is typed there.
    fn found(&self, cx: &App) -> Vec<Folder> {
        let wanted = self.search.read(cx).value().trim().to_lowercase();
        let others = self.folders(cx).into_iter().skip(TABS);
        others.filter(|folder| folder.path.to_string_lossy().to_lowercase().contains(&wanted)).collect()
    }

    /// The last used folders as tabs, and one button for all others.
    fn folder_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let is_open = self.is_menu_open;
        if is_open {
            self.found = self.found(cx);
        }
        let open = motion::presence("folder-menu", is_open, motion::STANDARD, window, cx);
        let folders = self.folders(cx);
        let others = folders.len().saturating_sub(TABS);
        let tabs = folders.iter().take(TABS);
        let tabs: Vec<_> = tabs.map(|folder| self.folder_tab(folder, window, cx)).collect();
        let last = match (folders.len(), others) {
            (0, _) => self.first_folder_button(cx).into_any_element(),
            (_, 0) => choose_button(cx).on_click(cx.listener(Self::choose_folder)).into_any_element(),
            (_, others) => self.more_button(others, open, cx).into_any_element(),
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .max_w_full()
            .p(px(4.0))
            .rounded(radius::PILL)
            .bg(colors(cx).ink.opacity(0.045))
            .children(tabs)
            .child(last);
        let menu = open.map(|t| {
            let place = anchored().anchor(Anchor::TopCenter).snap_to_window_with_margin(px(8.0));
            let menu = deferred(place.child(self.folder_menu(t, cx)));
            div().absolute().top(px(58.0)).left(relative(0.5)).child(menu)
        });
        div().relative().max_w_full().child(bar).children(menu)
    }

    fn folder_tab(&self, folder: &Folder, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_selected = self.app.read(cx).folder() == Some(folder.path.as_path());
        let name = folder_name(&folder.path);
        let path = SharedString::from(folder.path.display().to_string());
        let selected = if is_selected { 1.0 } else { 0.0 };
        let selected = motion::glide(path.clone(), selected, motion::STANDARD, window, cx);
        let colors = colors(cx);
        let (hovered, pressed) = (colors.on_shell, colors.ink.opacity(0.1));
        let chosen = folder.path.clone();
        div()
            .id(path.clone())
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(9.0))
            .h(px(TAB_HEIGHT))
            .pl(px(10.0))
            .pr(px(17.0))
            .rounded(radius::PILL)
            .text_size(scaled(14.5))
            .cursor_pointer()
            .when(selected > 0.0, |tab| {
                let edge = ring(hsla(0.0, 0.0, 0.0, 0.07 * selected), 1.0);
                tab.bg(colors.raised.opacity(selected)).shadow(vec![edge, shadow(0.08 * selected, 3.0, 10.0)])
            })
            .map(|tab| match is_selected {
                true => tab.font_weight(FontWeight::SEMIBOLD),
                false => tab
                    .font_weight(FontWeight::MEDIUM)
                    .hover(move |tab| tab.bg(hovered))
                    .active(move |tab| tab.bg(pressed)),
            })
            .tooltip(ui::tooltip(path.clone()))
            .on_click(cx.listener(move |home, _, _, cx| home.use_folder(chosen.clone(), cx)))
            .child(letter_tile(&name, self.order(&folder.path, cx), 24.0))
            .child(div().min_w_0().truncate().child(name))
    }

    /// The place of a folder among all folders gives its colour, the same as in the sidebar.
    fn order(&self, folder: &Path, cx: &App) -> usize {
        let folders = folders_by_age(&self.app.read(cx).sessions);
        folders.iter().position(|known| *known == folder).unwrap_or(folders.len())
    }

    /// At the first start no folder is known.
    fn first_folder_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ink = colors(cx).ink;
        wide_button("choose-first-folder", cx)
            .child(icon(IconName::Folder, 16.0, ink))
            .child("Choose a folder")
            .on_click(cx.listener(Self::choose_folder))
    }

    fn more_button(&self, others: usize, open: Option<f32>, cx: &mut Context<Self>) -> Stateful<Div> {
        let quiet = colors(cx).quiet;
        wide_button("more-folders", cx)
            .child(format!("{others} more"))
            .child(chevron(12.0, quiet, open))
            // A click on the button is also a click outside the open menu, and that closes it already.
            .when(!self.is_menu_open, |button| {
                button.on_click(cx.listener(|home, _, window, cx| home.open_menu(window, cx)))
            })
    }

    fn choose_folder(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.app.update(cx, |app, cx| app.choose_folder(cx));
    }

    /// `t` is how far it is open.
    fn folder_menu(&self, t: f32, cx: &mut Context<Self>) -> Div {
        let colors = colors(cx).clone();
        let found = &self.found;
        let search = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.0))
            .h(px(MENU_ROW_HEIGHT))
            .mb(px(4.0))
            .pl(px(12.0))
            .border_b_1()
            .border_color(colors.hairline)
            .child(icon(IconName::Search, 15.0, colors.quiet))
            .child(Input::new(&self.search).appearance(false).text_body().px_0());
        let rows: Vec<_> =
            found.iter().enumerate().map(|(index, folder)| self.menu_folder(index, folder, cx)).collect();
        let list = div()
            .id("folders")
            .flex()
            .flex_col()
            .max_h(px(MENU_ROWS as f32 * MENU_ROW_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows);
        let note = match found.len() {
            0 => Some("No folder has this name".to_owned()),
            number if number > MENU_ROWS => Some(format!("{} more, scroll to see them", number - MENU_ROWS)),
            _ => None,
        };
        let note = note.map(|note| quiet_text(note, cx).pt(px(5.0)).px(px(10.0)).pb(px(8.0)));
        let keys = shortcut_of(UserAction::OpenFolder).map(|shortcut| shortcut.keys.join(KEY_GAP));
        let plus = div().flex().justify_center().w(px(22.0)).child(icon(IconName::Plus, 16.0, colors.quiet));
        let other = menu_row("other-folder", cx)
            .child(plus)
            .child(div().flex_1().child("Choose another folder…"))
            .children(keys.map(|keys| quiet_text(keys, cx)))
            .on_click(cx.listener(Self::choose_folder));
        let menu = div()
            .flex()
            .flex_col()
            .w(px(MENU_WIDTH))
            .p(px(5.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .text_color(colors.ink)
            .text_body()
            .shadow(high_shadow())
            .occlude()
            .when(self.is_menu_open, |menu| {
                menu.on_mouse_down_out(cx.listener(|home, _, _, cx| home.close_menu(cx)))
            })
            .child(search)
            .child(list)
            .children(note)
            .child(div().h(px(1.0)).mt(px(2.0)).mb(px(4.0)).mx(px(6.0)).bg(colors.hairline))
            .child(other);
        // It hangs below its button, so it comes down instead of up.
        motion::surface(menu, self.is_menu_open, t).top(px(4.0 * (motion::moving(t) - 1.0)))
    }

    /// Enter chooses the first one, so it is highlighted.
    fn menu_folder(&self, index: usize, folder: &Folder, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let name = folder_name(&folder.path);
        let path = div().flex_1().min_w_0().truncate().text_code().text_size(scaled(12.0));
        let path = path.text_color(colors.quiet).child(short_path(&folder.path, LONGEST_PATH));
        let used = folder.used_at.map(|time| quiet_text(Clock::read().age(time), cx));
        let chosen = folder.path.clone();
        menu_row(("folder", index), cx)
            .when(index == 0, |row| row.bg(colors.fill))
            .child(letter_tile(&name, self.order(&folder.path, cx), 22.0))
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(name))
            .child(path)
            .children(used)
            .on_click(cx.listener(move |home, _, _, cx| home.use_folder(chosen.clone(), cx)))
            .into_any_element()
    }

    /// Three ways to start. The first one only if there is a session to continue.
    fn cards(&self, cx: &mut Context<Self>) -> Div {
        // A subchat is a part of another task, not a session to continue. Only the chosen folder counts, as
        // for the two other cards.
        let app = self.app.read(cx);
        let folder = app.folder();
        let last = app
            .sessions
            .iter()
            .find(|session| {
                !session.is_archived && session.parent.is_none() && Some(session.folder.as_path()) == folder
            })
            .cloned();
        let fill = |prompt: &'static str| {
            cx.listener(move |home: &mut Self, _: &ClickEvent, _, cx| {
                home.app.update(cx, |_, cx| cx.emit(AppEvent::FillComposer(prompt.into())));
            })
        };
        let explain = (tile::BLUE, IconName::Lines);
        let explain = card(explain, "Explain this codebase", "Map the parts and the main flow", cx)
            .on_click(fill("Explain this codebase: map its parts and the main flow."));
        let fix = (tile::GREEN, IconName::CircleCheck);
        let fix = card(fix, "Fix failing tests", "Run them and repair what breaks", cx)
            .on_click(fill("Run the tests and repair what breaks."));
        let resume = last.map(|last| {
            let resume = (tile::EMBER, IconName::Resume);
            card(resume, "Continue last session", last.title, cx).on_click(cx.listener(
                move |home, _, _, cx| home.app.update(cx, |app, cx| app.open_session(&last.id, cx)),
            ))
        });
        div().flex().w_full().gap(px(12.0)).children(resume).child(explain).child(fix)
    }
}

/// The last used folder first. The current one is always among the tabs, also if it has no session yet.
pub fn folders(groups: &[FolderGroup], current: Option<&Path>) -> Vec<Folder> {
    let used_at = |group: &FolderGroup| group.sessions.iter().map(|session| session.updated_at).max();
    let mut folders: Vec<_> =
        groups.iter().map(|group| Folder { path: group.path.into(), used_at: used_at(group) }).collect();
    if let Some(current) = current {
        let place = folders.iter().position(|folder| folder.path == current);
        let folder = match place {
            Some(place) if place < TABS => return folders,
            Some(place) => folders.remove(place),
            None => Folder { path: current.into(), used_at: None },
        };
        folders.insert(0, folder);
    }
    folders
}

/// `+`, while there are no more folders than tabs.
fn choose_button(cx: &App) -> Stateful<Div> {
    let keys = shortcut_of(UserAction::OpenFolder).map(|shortcut| shortcut.keys.join(KEY_GAP));
    let keys = keys.map(|keys| format!(" ({keys})")).unwrap_or_default();
    let about = format!("Choose another folder{keys}");
    round_button("choose-folder", IconName::Plus, cx).size(px(TAB_HEIGHT)).tooltip(ui::tooltip(about))
}

fn wide_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let ink = colors(cx).ink;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.0))
        .h(px(TAB_HEIGHT))
        .px(px(15.0))
        .rounded(radius::PILL)
        .bg(ink.opacity(0.06))
        .text_size(scaled(14.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |button| button.bg(ink.opacity(0.1)))
        .active(move |button| button.bg(ink.opacity(0.14)))
}

fn menu_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let (hovered, pressed) = (colors(cx).fill, colors(cx).line);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(11.0))
        .h(px(MENU_ROW_HEIGHT))
        .px(px(10.0))
        .rounded(px(9.0))
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .active(move |row| row.bg(pressed))
}

fn card(
    (color, sign): (u32, IconName),
    heading: &'static str,
    detail: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let (hovered, pressed) = (colors.group, colors.fill);
    let detail = div()
        .line_clamp(2)
        .text_ellipsis()
        .text_size(scaled(13.0))
        .line_height(scaled(18.85))
        .text_color(colors.quiet)
        .child(detail.into());
    let name = div().text_body().font_weight(FontWeight::SEMIBOLD).child(heading);
    div()
        .id(heading)
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(12.0))
        .p(px(15.0))
        .rounded(px(18.0))
        .border_1()
        .border_color(colors.hairline)
        .cursor_pointer()
        .hover(move |card| card.bg(hovered))
        .active(move |card| card.bg(pressed))
        .child(color_tile(color, 34.0).child(icon(sign, 17.0, white())))
        .child(div().flex().flex_col().gap(px(3.0)).child(name).child(detail))
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = "Codez runs commands in this folder without asking. Esc stops it.";
        // The page's width: the window, less the sidebar beside it and the margins.
        let window_width = f32::from(window.viewport_size().width);
        let preferences = &self.app.read(cx).preferences;
        let has_sidebar = preferences.sidebar_open && window_width >= COMPACT_WIDTH;
        let sidebar = if has_sidebar { preferences.sidebar_width + 16.0 } else { 0.0 };
        let title_room = px((window_width - sidebar - 2.0 * 16.0 - 2.0 * 40.0).min(WIDTH));
        let column = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .max_w(px(WIDTH))
            .child(
                title("Let's build something.", text_size::DISPLAY, FontWeight::BOLD, -0.02).fit(title_room),
            )
            .child(div().mt(px(24.0)).max_w_full().child(self.folder_tabs(window, cx)))
            .child(div().mt(px(28.0)).w_full().child(self.composer.clone()))
            .child(div().mt(px(28.0)).mb(px(24.0)).w_full().child(self.cards(cx)))
            .child(quiet_text(note, cx));
        // Centered while it fits. In a small window it scrolls, and never goes under the window's buttons.
        let page = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .min_h_full()
            .w_full()
            .px(px(40.0))
            .py(px(48.0))
            .child(column);
        div()
            .relative()
            .size_full()
            .on_action(cx.listener(Self::on_shortcut))
            .child(div().id("home").size_full().overflow_y_scroll().child(page))
            .children(drop_zone(&self.composer, cx))
    }
}
