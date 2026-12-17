//! One session in the list: its dot, title and time.

use std::time::Duration;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, FontWeight, Hsla, MouseButton, Pixels, Point, Stateful, div,
    prelude::*, px,
};

use super::{CHAT_HEIGHT, Sidebar, clock::Clock, quiet_text};
use crate::{
    app::{Route, SessionPopup, Status},
    theme::{Colors, TextStyles, colors, motion, radius},
    ui::{self, IconName},
};

/// The dot is below the middle of the tile of the folder, and the title below the name.
pub(super) const DOT_LEFT: f32 = 14.0;
pub(super) const DOT_GAP: f32 = 15.0;

/// `None` is a small grey dot: nothing runs.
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
    /// `color` is that of its folder.
    pub(super) fn session_row(
        &self,
        session: &SessionInfo,
        color: Hsla,
        clock: Clock,
        cx: &Context<Self>,
    ) -> AnyElement {
        let app = self.app.read(cx);
        let colors = colors(cx);
        let status = app.status(&session.id);
        let is_shown = matches!(app.route, Route::Session | Route::Transcript);
        let is_selected = is_shown && app.current.as_ref() == Some(&session.id);

        let dot = line_dot(status, is_selected.then(|| (session.id.clone().into(), color)), cx);
        if let Some(rename) = self.rename.as_ref().filter(|rename| rename.id == session.id) {
            return self.name_field(rename, dot, cx).into_any_element();
        }
        let title = if session.title.is_empty() { "New session" } else { &session.title };
        let time = match status {
            Status::Working { since } => {
                quiet_text(timer(since.elapsed()), cx).text_color(colors.working_text)
            }
            _ => quiet_text(clock.age(session.updated_at), cx),
        };

        let hovered = colors.ink;
        let id = session.id.clone();
        let menu_app = self.app.clone();
        let menu_id = id.clone();
        let open_menu = move |place: Point<Pixels>, cx: &mut App| {
            let popup = SessionPopup::Menu { id: menu_id.clone(), place };
            menu_app.update(cx, |app, cx| app.open_popup(popup, cx));
        };
        let menu_button = ui::menu_button("menu", colors.ink, cx, {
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
            .gap(px(DOT_GAP))
            .h(px(CHAT_HEIGHT))
            .pl(px(DOT_LEFT))
            .pr(px(10.0))
            .text_caption()
            .cursor_pointer()
            .map(|row| match is_selected {
                true => row.font_weight(FontWeight::SEMIBOLD),
                false => row.text_color(colors.quiet).hover(move |row| row.text_color(hovered)),
            })
            .on_click(cx.listener(move |sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.open_session(&id, cx));
            }))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| open_menu(event.position, cx))
            .child(dot)
            .child(div().flex_1().min_w_0().truncate().child(title.to_owned()))
            .children(pin)
            .child(row_end(time, menu_button.size(px(22.0))));
        match self.is_arriving(&session.id) {
            true => slide_in(row, colors.accent),
            false => row.into_any_element(),
        }
    }
}

/// What the session does, as a dot on the line of its folder. `open`: there is a ring around it.
fn line_dot(status: Status, open: Option<ui::Open>, cx: &App) -> Div {
    let color = dot_color(status, colors(cx));
    let dot = match (status, color) {
        // The ring is hollow, or filled with the colour.
        _ if open.is_some() => color.map(|color| ui::dot(Some(color), cx).size(px(6.0)).into_any_element()),
        (Status::Working { .. }, _) => Some(ui::working_dot("dot", cx).into_any_element()),
        _ => Some(ui::dot(color, cx).into_any_element()),
    };
    let place = div().relative().flex().flex_none().items_center().justify_center().size(px(8.0));
    place.child(ui::thread_stop(open)).children(dot)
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

/// The list opens a gap, and the row arrives in it with a short blue tint.
fn slide_in(row: impl IntoElement, tint: Hsla) -> AnyElement {
    let tint = div().absolute().inset_0().rounded(radius::ROW).bg(tint);
    let tint = tint.with_animation("tint", motion::gentle(), |tint, t| tint.opacity(0.3 * (1.0 - t)));
    div()
        .relative()
        .flex_none()
        .child(row)
        .child(tint)
        .with_animation("arriving", motion::gentle(), |slot, t| slot.h(px(CHAT_HEIGHT * t)).opacity(t))
        .into_any_element()
}
