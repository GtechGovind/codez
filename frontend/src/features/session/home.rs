//! Home: pick a folder, and say what to build.

use std::path::{Path, PathBuf};

use gpui_kit::{
    Anchor, AnimationExt, App, ClickEvent, Context, Div, ElementId, Entity, FontWeight, SharedString,
    Stateful, Window, anchored, component::tooltip::Tooltip, deferred, div, prelude::*, px, relative,
};

use super::composer::Composer;
use crate::{
    actions::{Run, UserAction, shortcut_of},
    app::{AppEvent, AppState, folder_name, group_by_folder},
    paths::short_path,
    theme::{TextStyles, colors, motion, radius, tokens::high_shadow},
    ui::{IconName, icon},
};

const WIDTH: f32 = 720.0;
const MENU_WIDTH: f32 = 332.0;
/// More folders would not fit below the pill in a small window.
const MOST_FOLDERS: usize = 8;
/// How many characters of a path fit, in the pill and in its menu.
const LONGEST_PATH: usize = 44;
const LONGEST_MENU_PATH: usize = 26;

pub struct Home {
    app: Entity<AppState>,
    composer: Entity<Composer>,
    is_menu_open: bool,
}

impl Home {
    pub fn new(app: Entity<AppState>, composer: Entity<Composer>, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app, composer, is_menu_open: false }
    }

    fn show_menu(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.is_menu_open = is_open;
        cx.notify();
    }

    /// Esc closes the menu. Everything else is for the app.
    fn on_shortcut(&mut self, run: &Run, _: &mut Window, cx: &mut Context<Self>) {
        match run.0 {
            UserAction::Stop if self.is_menu_open => self.show_menu(false, cx),
            _ => cx.propagate(),
        }
    }

    fn folder_pill(&self, cx: &mut Context<Self>) -> Div {
        let colors = colors(cx).clone();
        let folder = self.app.read(cx).folder();
        let name = folder.map_or_else(|| "Choose a folder".into(), folder_name);
        let path = folder.map(|folder| {
            // In a narrow window it gives way before the name.
            let path = div().flex_shrink(100.0).min_w_0().truncate().text_code().text_color(colors.secondary);
            path.child(short_path(folder, LONGEST_PATH))
        });
        let full_path = folder.map(|folder| SharedString::from(folder.display().to_string()));
        let pill = div()
            .id("folder")
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(32.0))
            .px(px(12.0))
            .rounded(radius::PILL)
            .bg(colors.fill)
            .cursor_pointer()
            .hover(move |pill| pill.bg(colors.line))
            .child(icon(IconName::Folder, 14.0, colors.ink))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
            .children(path)
            .child(icon(IconName::ChevronDown, 12.0, colors.ink))
            .when_some(full_path, |pill, path| {
                pill.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
            })
            // A click on the pill is also a click outside the open menu, and that closes it already.
            .when(!self.is_menu_open, |pill| {
                pill.on_click(cx.listener(|home, _, _, cx| home.show_menu(true, cx)))
            });
        let menu = self.is_menu_open.then(|| {
            let place = anchored().anchor(Anchor::TopCenter).snap_to_window_with_margin(px(8.0));
            let menu = deferred(place.child(self.folder_menu(cx)));
            div().absolute().top(px(38.0)).left(relative(0.5)).child(menu)
        });
        div().relative().max_w_full().child(pill).children(menu)
    }

    fn folder_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx).clone();
        let app = self.app.read(cx);
        let current = app.folder().map(Path::to_path_buf);
        let folders = recent_folders(app).into_iter().enumerate().map(|(index, folder)| {
            menu_row(
                ("folder", index),
                folder_name(&folder).into(),
                short_path(&folder, LONGEST_MENU_PATH),
                cx,
            )
            .when(Some(&folder) == current.as_ref(), |row| row.bg(colors.fill))
            .on_click(cx.listener(move |home, _, _, cx| home.use_folder(folder.clone(), cx)))
        });
        let keys = shortcut_of(UserAction::OpenFolder).map(|shortcut| shortcut.keys.join(" "));
        let other = menu_row("other-folder", "Choose another folder…".into(), keys.unwrap_or_default(), cx)
            .on_click(cx.listener(|home, _, _, cx| {
                home.show_menu(false, cx);
                home.app.update(cx, |app, cx| app.choose_folder(cx));
            }));
        div()
            .relative()
            .flex()
            .flex_col()
            .w(px(MENU_WIDTH))
            .p(px(6.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .text_color(colors.ink)
            .text_ui()
            .shadow(high_shadow())
            .occlude()
            .on_mouse_down_out(cx.listener(|home, _, _, cx| home.show_menu(false, cx)))
            .children(folders)
            .child(div().h(px(1.0)).my(px(4.0)).mx(px(6.0)).bg(colors.line))
            .child(other)
            .with_animation("folder-menu", motion::standard(), |menu, t| {
                menu.opacity(t).top(px(4.0 * (t - 1.0)))
            })
    }

    fn use_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.show_menu(false, cx);
        self.app.update(cx, |app, cx| app.new_session_in(Some(folder), cx));
    }

    fn suggestions(&self, cx: &mut Context<Self>) -> Div {
        let last = self.app.read(cx).sessions.iter().find(|session| !session.is_archived).cloned();
        let fill = |prompt: &'static str| {
            cx.listener(move |home: &mut Self, _: &ClickEvent, _, cx| {
                home.app.update(cx, |_, cx| cx.emit(AppEvent::FillComposer(prompt.into())));
            })
        };
        let explain = card("explain", "Explain this codebase", "Map the parts and the main flow", cx)
            .on_click(fill("Explain this codebase: map its parts and the main flow."));
        let fix = card("fix", "Fix failing tests", "Run the tests and repair what breaks", cx)
            .on_click(fill("Run the tests and repair what breaks."));
        let resume = last.map(|last| {
            card("continue", "Continue last session", last.title, cx).on_click(cx.listener(
                move |home, _, _, cx| home.app.update(cx, |app, cx| app.open_session(&last.id, cx)),
            ))
        });
        div().flex().w_full().gap(px(10.0)).child(explain).child(fix).children(resume)
    }
}

/// The current folder is always in the list, also if it has no session yet.
fn recent_folders(app: &AppState) -> Vec<PathBuf> {
    let groups = group_by_folder(&app.sessions);
    let mut folders: Vec<PathBuf> = groups.iter().take(MOST_FOLDERS).map(|group| group.path.into()).collect();
    if let Some(current) = app.folder()
        && !folders.iter().any(|folder| folder == current)
    {
        folders.insert(0, current.into());
    }
    folders
}

fn menu_row(id: impl Into<ElementId>, name: SharedString, detail: String, cx: &App) -> Stateful<Div> {
    let hovered = colors(cx).fill;
    let detail = div().min_w_0().truncate().text_code().text_color(colors(cx).secondary).child(detail);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .h(px(34.0))
        .px(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .child(div().flex_none().child(name))
        .child(detail)
}

fn card(id: &'static str, title: &'static str, detail: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.group;
    let detail = div().line_clamp(2).text_caption().text_color(colors.secondary).child(detail.into());
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(3.0))
        .min_h(px(80.0))
        .px(px(16.0))
        .py(px(13.0))
        .rounded(radius::GROUP)
        .border_1()
        .border_color(colors.line)
        .cursor_pointer()
        .hover(move |card| card.bg(hovered))
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(detail)
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .px(px(24.0))
            .on_action(cx.listener(Self::on_shortcut))
            .child(div().text_display().text_center().child("What should we build?"))
            .child(div().mt(px(12.0)).max_w_full().child(self.folder_pill(cx)))
            .child(div().mt(px(27.0)).w_full().max_w(px(WIDTH)).child(self.composer.clone()))
            .child(div().mt(px(27.0)).w_full().max_w(px(WIDTH)).child(self.suggestions(cx)))
    }
}
