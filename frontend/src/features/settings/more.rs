//! The short pages: keyboard shortcuts, data and storage, about.

use gpui_kit::{App, Context, Div, FontWeight, div, prelude::*, px};

use super::{
    SettingsView, detail,
    state::{Page, SESSIONS_FOLDER, VERSION, count},
};
use crate::{
    actions::SHORTCUTS,
    platform::FILE_MANAGER,
    theme::{TextStyles, colors},
    ui::{self, Button, ButtonStyle},
};

impl SettingsView {
    pub(super) fn shortcuts(&self, cx: &Context<Self>) -> Div {
        let rows = Page::Shortcuts.rows().into_iter().zip(SHORTCUTS).map(|(row, shortcut)| {
            let keys = shortcut.keys.iter().map(|key| key_cap(key, cx));
            let keys = div().flex().flex_none().gap(px(6.0)).children(keys);
            self.row(row, None, keys).into_any_element()
        });
        div().child(ui::group(rows.collect(), cx))
    }

    pub(super) fn data(&self, cx: &Context<Self>) -> Div {
        let folder = self.app.read(cx).home().join("sessions");
        let mut place = folder.display().to_string();
        if let Some(storage) = self.storage {
            place += &format!(" · {} · {}", count(storage.files, "file"), storage.size());
        }
        let place = div()
            .min_w_0()
            .truncate()
            .text_ellipsis_start()
            .text_code()
            .text_color(colors(cx).secondary)
            .child(place);
        let show = cx.listener(|view, _, _, cx| {
            let home = view.app.read(cx).home();
            let sessions = home.join("sessions");
            // It is created with the first session.
            cx.open_with_system(if sessions.is_dir() { &sessions } else { home });
        });
        let show =
            Button::new("show-sessions", format!("Show in {FILE_MANAGER}"), ButtonStyle::Link).on_click(show);
        // A link has room around its words; this lines its last letter up with the other controls.
        let show = div().mr(px(-4.0)).child(show);
        div().child(ui::group(vec![self.row(SESSIONS_FOLDER, Some(place), show).into_any_element()], cx))
    }

    pub(super) fn about(&self, cx: &Context<Self>) -> Div {
        let what = detail("A coding agent for your desktop", cx);
        div().child(ui::group(vec![self.row(VERSION, Some(what), div()).into_any_element()], cx))
    }
}

fn key_cap(key: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        // One sign is always as wide as a letter, so the keys line up from row to row.
        .when(key.chars().count() == 1, |cap| cap.w(px(26.0)))
        .min_w(px(26.0))
        .h(px(26.0))
        .px(px(7.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).card)
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .child(key)
}
