//! The short pages: notifications, keyboard shortcuts, data and storage, about.

use gpui_kit::{
    App, Context, Div, FontWeight, Stateful,
    component::{Sizable, switch::Switch},
    div,
    prelude::*,
    px,
};

use super::{
    SettingsView,
    state::{
        AUTO_DELETE, EXPORT, LOGS, Page, SESSIONS_FOLDER, SOUND, TASK_FAILED, TASK_FINISHED, TASKBAR_BADGE,
        VERSION, count,
    },
};
use crate::{
    actions::SHORTCUTS,
    platform::FILE_MANAGER,
    theme::{TextStyles, colors},
    ui::{self, Button, ButtonStyle, coming_soon},
};

impl SettingsView {
    pub(super) fn notifications(&self, cx: &Context<Self>) -> Div {
        let only_when = div()
            .text_caption()
            .text_color(colors(cx).secondary)
            .child("Only while Codez is in the background");
        let rows = [
            self.row(TASK_FINISHED, Some(only_when), soon_switch("task-finished", false, cx), cx),
            self.row(TASK_FAILED, None, soon_switch("task-failed", false, cx), cx),
            self.row(SOUND, None, soon_switch("sound", false, cx), cx),
            self.row(TASKBAR_BADGE, None, soon_switch("taskbar-badge", false, cx), cx),
        ];
        div().child(ui::group(rows.map(Div::into_any_element).into(), cx))
    }

    pub(super) fn shortcuts(&self, cx: &Context<Self>) -> Div {
        let rows = Page::Shortcuts.rows().into_iter().zip(SHORTCUTS).map(|(row, shortcut)| {
            let keys = shortcut.keys.iter().map(|key| key_cap(key, cx));
            let keys = div().flex().flex_none().gap(px(10.0)).children(keys);
            self.row(row, None, keys, cx).into_any_element()
        });
        div().child(ui::group(rows.collect(), cx))
    }

    pub(super) fn data(&self, cx: &Context<Self>) -> Div {
        let folder = self.app.read(cx).home().join("sessions");
        let mut place = folder.display().to_string();
        if let Some(storage) = self.storage {
            place += &format!(" · {} · {}", count(storage.files, "file"), storage.size());
        }
        let place = div().text_code().text_color(colors(cx).secondary).child(place);
        let show = cx.listener(|view, _, _, cx| {
            let home = view.app.read(cx).home();
            let sessions = home.join("sessions");
            // It is created with the first session.
            cx.open_with_system(if sessions.is_dir() { &sessions } else { home });
        });
        let show =
            Button::new("show-sessions", format!("Show in {FILE_MANAGER}"), ButtonStyle::Link).on_click(show);
        let rows = [
            self.row(SESSIONS_FOLDER, Some(place), show, cx),
            self.row(EXPORT, None, soon_link("export", "Export…"), cx),
            self.row(AUTO_DELETE, None, soon_switch("auto-delete", false, cx), cx),
        ];
        div().child(ui::group(rows.map(Div::into_any_element).into(), cx))
    }

    pub(super) fn about(&self, cx: &Context<Self>) -> Div {
        let check = Button::new("check", "Check now", ButtonStyle::Secondary).small();
        let rows = [
            self.row(VERSION, None, coming_soon("check-updates", check).flex_none(), cx),
            self.row(LOGS, None, soon_link("logs", "Open"), cx),
        ];
        div().child(ui::group(rows.map(Div::into_any_element).into(), cx))
    }
}

/// A switch for something the backend cannot do yet.
pub(super) fn soon_switch(id: &'static str, is_on: bool, cx: &App) -> Stateful<Div> {
    coming_soon(id, Switch::new("switch").checked(is_on).large().color(colors(cx).done)).flex_none()
}

pub(super) fn soon_link(id: &'static str, label: &'static str) -> Stateful<Div> {
    coming_soon(id, Button::new("link", label, ButtonStyle::Link)).flex_none()
}

fn key_cap(key: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(26.0))
        .h(px(26.0))
        .px(px(7.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).sheet)
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .child(key)
}
