//! One session in the list: its dot, its title, and how long it works while it does.

use std::time::Duration;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, FontWeight, Hsla, IntoElement, MouseButton, Pixels,
    Point, Stateful, Window, canvas, div, prelude::*, px,
};

use super::{
    CHAT_HEIGHT, Sidebar, pressed, quiet_text,
    selecting::{check, check_size, picked_fill},
    selection::Mark,
    subchats::Folded,
};
use crate::theme::tokens::scaled;
use crate::{
    app::{Pick, Route, SessionPopup, Status, title_of},
    theme::{Colors, TextStyles, colors, motion, radius},
    ui::{self, IconName},
};

/// The dot is below the middle of the tile of the folder, and the title below the name.
const DOT_LEFT: f32 = 14.0;
pub(super) const DOT_GAP: f32 = 15.0;
/// A subchat's dot is on a branch to the right of the line, and its title moves with it.
const SUBCHAT_INDENT: f32 = 16.0;

/// Where the dot of a row starts. The name field uses it too, so that nothing moves while it is open.
pub(super) fn row_left(is_subchat: bool) -> f32 {
    DOT_LEFT + if is_subchat { SUBCHAT_INDENT } else { 0.0 }
}

/// `None` is a small grey dot: nothing runs.
pub fn dot_color(status: Status, colors: &Colors) -> Option<Hsla> {
    match status {
        Status::Working { .. } => Some(colors.working),
        Status::Asks => Some(colors.accent),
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
        branch: Branch,
        cx: &Context<Self>,
    ) -> AnyElement {
        let app = self.app.read(cx);
        let colors = colors(cx);
        let status = app.status_of(session);
        let is_shown = matches!(app.route, Route::Session | Route::Transcript);
        let is_selected = is_shown && app.current.as_ref() == Some(&session.id);

        // The ring has the colour of the dot in it, and that of the folder while nothing runs.
        let ring = dot_color(status, colors).unwrap_or(color);
        let is_subchat = branch.is_subchat;
        // While chats of its list are picked, the dot is a check.
        let selection =
            app.selection.as_ref().filter(|selection| selection.in_archive == session.is_archived);
        let mark = selection.map(|selection| selection.mark(session));
        let open = is_selected.then(|| (session.id.clone().into(), ring));
        let dot = match mark {
            Some(mark) => check_dot(mark, is_subchat, open, cx),
            None => line_dot(status, is_subchat, open, cx),
        };
        let fill = mark.and_then(|mark| picked_fill(mark, cx));
        let is_selecting = app.selection.is_some();
        // The row whose menu is open stays marked while the menu shows, as in Finder: a right click would
        // otherwise leave no sign of which chat the menu acts on.
        let has_menu = matches!(&app.popup, Some(SessionPopup::Menu { id, .. }) if *id == session.id);
        if let Some(rename) = self.rename.as_ref().filter(|rename| rename.id == session.id) {
            return slot(self.name_field(rename, dot, is_subchat, cx), CHAT_HEIGHT, shown);
        }
        let title = title_of(&session.title);
        // Only a chat at work shows a time: how long it has worked. One that asks says so. The age of the
        // others said little, and the same on most rows.
        let time = match status {
            Status::Working { since } => {
                Some(quiet_text(timer(since.elapsed()), cx).text_color(colors.working_text).flex_none())
            }
            Status::Asks => Some(
                quiet_text("Question", cx)
                    .text_color(colors.accent)
                    .font_weight(FontWeight::MEDIUM)
                    .flex_none(),
            ),
            _ => None,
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
        // The menu opens below the open session's row from the keyboard, while the row is in sight.
        let noted = is_selected.then(|| {
            let (places, id) = (app.menu_places.row.clone(), id.clone());
            let note = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                if window.content_mask().bounds.contains(&bounds.center()) {
                    places.replace(Some((id.clone(), bounds)));
                }
            };
            canvas(note, |_, _, _, _| {}).absolute().inset_0()
        });
        let pin = session.is_pinned.then(|| ui::icon(IconName::Pin, 12.0, colors.secondary));
        let fold = (!is_subchat && branch.count > 0).then(|| self.fold_button(session, branch, cx));
        let row = div()
            .id(session.id.clone())
            .group("row")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(DOT_GAP))
            .h(scaled(CHAT_HEIGHT))
            .pl(px(row_left(is_subchat)))
            .pr(px(10.0))
            .text_caption()
            .cursor_pointer()
            .when_some(fill, |row, fill| row.rounded(radius::ROW).bg(fill).text_color(colors.ink))
            .map(|row| match is_selected {
                true => row
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(fill.is_none(), |row| row.rounded(radius::ROW).bg(colors.selected_row)),
                false if fill.is_some() => row,
                false if has_menu => row.text_color(colors.ink).rounded(radius::ROW).bg(faint),
                false => row
                    .text_color(colors.quiet)
                    .rounded(radius::ROW)
                    .hover(move |row| row.text_color(hovered).bg(faint))
                    .active(move |row| row.bg(pressed)),
            })
            .on_click(cx.listener(move |sidebar, event: &ClickEvent, window, cx| {
                let modifiers = event.modifiers();
                let pick = match () {
                    _ if modifiers.shift => Some(Pick::Range),
                    _ if modifiers.secondary(cx) || is_selecting => Some(Pick::Toggle),
                    _ => None,
                };
                match pick {
                    Some(pick) => {
                        window.focus(&sidebar.focus, cx);
                        sidebar.app.update(cx, |app, cx| app.select_session(&id, pick, cx));
                    }
                    None => sidebar.app.update(cx, |app, cx| app.open_session(&id, cx)),
                }
            }))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| open_menu(event.position, cx))
            .children(noted)
            .child(dot)
            .child(div().flex_1().min_w_0().truncate().child(title.to_owned()))
            .children(pin)
            .children(time)
            // The menu opens with a right click, so the end of the row holds the subchats' count and chevron.
            .children(fold);
        // A new session arrives with a short blue tint.
        let tint = self.is_arriving(&session.id).then(|| {
            let tint = colors.accent.opacity(0.3 * (1.0 - shown));
            div().absolute().inset_0().rounded(radius::ROW).bg(tint)
        });
        let menu_ring = has_menu.then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(radius::ROW)
                .border_1()
                .border_color(colors.accent.opacity(0.8))
        });
        slot(div().relative().flex_none().child(row).children(tint).children(menu_ring), CHAT_HEIGHT, shown)
    }
}

impl Sidebar {
    /// The arrow that folds the subchats of a chat, or opens them again, without opening the chat. It is
    /// seen while the mouse is on the row, and while they are folded, with how many there are.
    fn fold_button(&self, session: &SessionInfo, subchats: Branch, cx: &Context<Self>) -> Stateful<Div> {
        let colors = colors(cx);
        let is_folded = cx.try_global::<Folded>().is_some_and(|folded| folded.is_folded(&session.id));
        let is_working_unseen = is_folded && subchats.is_working;
        let about = if is_folded { "Show subchats" } else { "Hide subchats" };
        let id = session.id.clone();
        div()
            .id("subchats")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(3.0))
            // As tall as its count, which grows with the text size.
            .h(scaled(18.0))
            .rounded(px(5.0))
            .hover(|button| button.bg(colors.on_shell))
            .when(!is_folded, |button| button.invisible().group_hover("row", |button| button.visible()))
            .tooltip(ui::tooltip(about))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                // The row below would open the chat.
                cx.stop_propagation();
                cx.default_global::<Folded>().toggle(&id);
                cx.notify();
            }))
            .when(is_working_unseen, |button| button.child(ui::working_dot("hidden-work", cx)))
            .when(is_folded, |button| button.child(quiet_text(subchats.count.to_string(), cx)))
            .child(ui::Chevron::new("chevron", is_folded, 12.0, colors.quiet))
    }
}

/// Where a row is in its list: on the branch of a subchat, or above subchats of its own. Found once for
/// the whole list, as each row would go through all of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Branch {
    /// Its parent is in the same list, and its row is above this one.
    pub is_subchat: bool,
    /// How many subchats it has in the list.
    pub count: usize,
    /// One of them works, which the folded row shows.
    pub is_working: bool,
}

/// What the session does, as a dot on the line of its folder, or on a subchat's branch. `open`: there is
/// a ring around it, and the dot takes the colour of the ring.
fn line_dot(status: Status, is_subchat: bool, open: Option<ui::Open>, cx: &App) -> Div {
    let color = dot_color(status, colors(cx));
    let size = match (&open, color.is_some(), is_subchat) {
        (Some(_), _, _) => 7.0,
        (None, true, false) => 8.0,
        (None, true, true) | (None, false, false) => 6.0,
        (None, false, true) => 5.0,
    };
    let breathes = open.is_none() && matches!(status, Status::Working { .. });
    let color = match &open {
        Some((_, ring)) => *ring,
        None => color.unwrap_or(colors(cx).idle),
    };
    let place = div().relative().flex().flex_none().items_center().justify_center().size(px(8.0));
    place.child(ui::thread_stop(open)).child(StatusDot { color, size, breathes })
}

/// The check that takes the place of the dot while chats are picked. Its place is as big as the check,
/// so that the line keeps clear of it, and the row does not move.
fn check_dot(mark: Mark, is_subchat: bool, open: Option<ui::Open>, cx: &App) -> Div {
    let size = check_size(is_subchat);
    let place = div().relative().flex().flex_none().items_center().justify_center().size(px(size));
    place.mx(px((8.0 - size) / 2.0)).child(ui::thread_stop(open)).child(check(mark, is_subchat, cx))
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
