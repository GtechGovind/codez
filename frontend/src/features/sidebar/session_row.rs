//! One session in the list: its dot, title and time.

use std::time::Duration;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnyElement, App, Context, Div, FontWeight, Hsla, IntoElement, MouseButton, Pixels, Point, Stateful,
    Window, div, prelude::*, px,
};

use super::{CHAT_HEIGHT, Sidebar, clock::Clock, pressed, quiet_text};
use crate::theme::tokens::scaled;
use crate::{
    app::{Route, SessionPopup, Status},
    theme::{Colors, TextStyles, colors, motion, radius},
    ui::{self, IconName},
};

/// The dot is below the middle of the tile of the folder, and the title below the name.
pub(super) const DOT_LEFT: f32 = 14.0;
pub(super) const DOT_GAP: f32 = 15.0;
/// A subchat's title is in a bit from its parent's.
const SUBCHAT_INDENT: f32 = 12.0;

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
    /// `color` is that of its folder. `shown` goes from 0 to 1 while the row comes.
    pub(super) fn session_row(
        &self,
        session: &SessionInfo,
        color: Hsla,
        shown: f32,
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
            return slot(self.name_field(rename, dot, cx), CHAT_HEIGHT, shown);
        }
        let title = if session.title.is_empty() { "New session" } else { &session.title };
        let time = match status {
            Status::Working { since } => {
                quiet_text(timer(since.elapsed()), cx).text_color(colors.working_text)
            }
            _ => quiet_text(clock.age(session.updated_at), cx),
        };

        let (hovered, faint) = (colors.ink, colors.on_shell.opacity(0.6));
        let pressed = pressed(colors.on_shell);
        let id = session.id.clone();
        let menu_app = self.app.clone();
        let menu_id = id.clone();
        let open_menu = move |place: Point<Pixels>, cx: &mut App| {
            let popup = SessionPopup::Menu { id: menu_id.clone(), place };
            menu_app.update(cx, |app, cx| app.open_popup(popup, cx));
        };
        let menu_button = ui::menu_button("menu", colors.ink, None, cx, {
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
            .h(scaled(CHAT_HEIGHT))
            .pl(px(DOT_LEFT))
            .pr(px(10.0))
            .text_caption()
            .cursor_pointer()
            .map(|row| match is_selected {
                true => row.font_weight(FontWeight::SEMIBOLD),
                false => row
                    .text_color(colors.quiet)
                    .rounded(radius::ROW)
                    .hover(move |row| row.text_color(hovered).bg(faint))
                    .active(move |row| row.bg(pressed)),
            })
            .on_click(cx.listener(move |sidebar, _, _, cx| {
                sidebar.app.update(cx, |app, cx| app.open_session(&id, cx));
            }))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| open_menu(event.position, cx))
            .child(dot)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(session.parent.is_some(), |title| title.pl(px(SUBCHAT_INDENT)))
                    .child(title.to_owned()),
            )
            .children(pin)
            .child(row_end(time, menu_button.size(px(22.0))));
        // A new session arrives with a short blue tint.
        let tint = self.is_arriving(&session.id).then(|| {
            let tint = colors.accent.opacity(0.3 * (1.0 - shown));
            div().absolute().inset_0().rounded(radius::ROW).bg(tint)
        });
        slot(div().relative().flex_none().child(row).children(tint), CHAT_HEIGHT, shown)
    }
}

/// What the session does, as a dot on the line of its folder. `open`: there is a ring around it.
fn line_dot(status: Status, open: Option<ui::Open>, cx: &App) -> Div {
    let color = dot_color(status, colors(cx));
    let size = match (color.is_some(), open.is_some()) {
        // The ring is hollow, or filled with the colour.
        (false, true) => 0.0,
        (true, true) | (false, false) => 6.0,
        (true, false) => 8.0,
    };
    let breathes = open.is_none() && matches!(status, Status::Working { .. });
    let place = div().relative().flex().flex_none().items_center().justify_center().size(px(8.0));
    place.child(ui::thread_stop(open)).child(StatusDot {
        color: color.unwrap_or(colors(cx).idle),
        size,
        breathes,
    })
}

/// Goes to its new colour and size when the status changes.
#[derive(IntoElement)]
struct StatusDot {
    color: Hsla,
    size: f32,
    breathes: bool,
}

impl RenderOnce for StatusDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = motion::glide_color("dot-color", self.color, motion::STANDARD, window, cx);
        let size = motion::glide("dot-size", self.size, motion::STANDARD, window, cx);
        match self.breathes {
            true => ui::working_dot("dot", cx).into_any_element(),
            false => ui::dot(Some(color), cx).size(px(size)).into_any_element(),
        }
    }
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

/// The place of a row that comes or goes: the list opens a gap of `height`, and the row fades in it. The
/// row stays in the middle of the gap, so that the line through the dots gets shorter with it.
pub(super) fn slot(row: impl IntoElement, height: f32, shown: f32) -> AnyElement {
    if shown >= 1.0 {
        return row.into_any_element();
    }
    // In the design's pixels, which grow with the text size, like the rows.
    let row = div().relative().flex_none().top(scaled(-height * (1.0 - shown) / 2.0)).child(row);
    let slot = div().flex().flex_col().flex_none().overflow_hidden();
    slot.h(scaled(height * shown)).opacity(shown).child(row).into_any_element()
}
