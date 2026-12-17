//! One session in the list: its dot, title and time.

use std::time::Duration;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Hsla, MouseButton, Pixels, Point, div, prelude::*, px,
    transparent_black,
};

use super::{ROW_HEIGHT, Sidebar, clock::Clock, hairline, row_end};
use crate::{
    app::{Route, SessionPopup, Status},
    theme::{Colors, TextStyles, colors, motion, radius, tokens::scaled},
    ui::{self, IconName},
};

pub(super) const INDENT: f32 = 11.0;

/// `None` is only a ring.
pub fn dot_color(status: Status, colors: &Colors) -> Option<Hsla> {
    match status {
        Status::Working { .. } => Some(colors.working),
        Status::Done => Some(colors.done),
        Status::Failed => Some(colors.stop),
        Status::Idle => None,
    }
}

/// `0:41`
pub fn timer(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Sidebar {
    pub(super) fn session_row(&self, session: &SessionInfo, clock: Clock, cx: &Context<Self>) -> AnyElement {
        if let Some(rename) = self.rename.as_ref().filter(|rename| rename.id == session.id) {
            return self.name_field(rename, cx).into_any_element();
        }
        let app = self.app.read(cx);
        let colors = colors(cx);
        let status = app.status(&session.id);
        let is_shown = matches!(app.route, Route::Session | Route::Transcript);
        let is_selected = is_shown && app.current.as_ref() == Some(&session.id);

        let dot = match status {
            Status::Working { .. } => ui::working_dot("dot", cx).into_any_element(),
            _ => ui::dot(dot_color(status, colors), cx).into_any_element(),
        };
        let title = if session.title.is_empty() { "New session" } else { &session.title };
        let time = match status {
            Status::Working { since } => timer(since.elapsed()),
            _ => clock.age(session.updated_at),
        };
        let time = div().text_size(scaled(12.0)).text_color(colors.secondary).child(time);

        let hovered = hairline(cx);
        let id = session.id.clone();
        let menu_app = self.app.clone();
        let menu_id = id.clone();
        let open_menu = move |place: Point<Pixels>, cx: &mut App| {
            let popup = SessionPopup::Menu { id: menu_id.clone(), place };
            menu_app.update(cx, |app, cx| app.open_popup(popup, cx));
        };
        let menu_button = ui::menu_button("menu", cx, {
            let open_menu = open_menu.clone();
            move |place, _, cx| open_menu(place, cx)
        });
        let pin = session.is_pinned.then(|| ui::icon(IconName::Pin, 12.0, colors.secondary));
        let row = div()
            .id(session.id.clone())
            .group("row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(ROW_HEIGHT))
            .ml(px(INDENT))
            .pl(px(14.0))
            .pr(px(10.0))
            .rounded(radius::ROW)
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .map(|row| match is_selected {
                true => row.bg(colors.sheet).border_color(hairline(cx)),
                false => row.hover(move |row| row.bg(hovered)),
            })
            .on_click(cx.listener(move |sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.open_session(&id, cx));
            }))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| open_menu(event.position, cx))
            .child(dot)
            .child(div().flex_1().min_w_0().truncate().text_ui().child(title.to_owned()))
            .children(pin)
            .child(row_end(time, menu_button.size(px(24.0))));
        match self.is_arriving(&session.id) {
            true => slide_in(row, colors.accent),
            false => row.into_any_element(),
        }
    }
}

/// The list opens a gap, and the row arrives in it with a short blue tint.
fn slide_in(row: impl IntoElement, tint: Hsla) -> AnyElement {
    let tint = div().absolute().inset_0().left(px(INDENT)).rounded(radius::ROW).bg(tint);
    let tint = tint.with_animation("tint", motion::gentle(), |tint, t| tint.opacity(0.3 * (1.0 - t)));
    div()
        .relative()
        .flex_none()
        .overflow_hidden()
        .child(row)
        .child(tint)
        .with_animation("arriving", motion::gentle(), |slot, t| slot.h(px(ROW_HEIGHT * t)).opacity(t))
        .into_any_element()
}
