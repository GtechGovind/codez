//! Story F15: the menu of a session, and the question before it is deleted. The sidebar and the header
//! of a session open the same menu.

mod delete;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    App, Context, Div, Entity, FocusHandle, Hsla, KeyDownEvent, Pixels, Point, SharedString, Stateful,
    Window, anchored, deferred, div, prelude::*, px,
};

use crate::{
    actions::{Run, UserAction},
    app::{AppState, SessionPopup},
    platform::{DELETE_KEY, FILE_MANAGER},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
};

/// The menu's width, so a button at the right edge can open it to the left.
pub const MENU_WIDTH: f32 = 302.0;

pub struct SessionMenu {
    app: Entity<AppState>,
    shown: Option<SessionPopup>,
    /// What the menu and the dialog are about. They still show it while they close.
    menu: Option<(SessionInfo, Point<Pixels>)>,
    dialog: Option<SessionInfo>,
    /// The picked chats and their subchats, as the question about deleting them counts them.
    many: Option<(usize, usize)>,
    /// Which of the two questions shows.
    is_many: bool,
    /// Of the menu.
    focus: FocusHandle,
    cancel_focus: FocusHandle,
    delete_focus: FocusHandle,
}

/// What an item does with the session that has this id.
type Job = fn(&mut AppState, &str, &mut Context<AppState>);

impl SessionMenu {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&app, window, Self::follow_app).detach();
        Self {
            app,
            shown: None,
            menu: None,
            dialog: None,
            many: None,
            is_many: false,
            focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            delete_focus: cx.focus_handle(),
        }
    }

    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let popup = app.read(cx).popup.clone();
        let find = |id: &str| app.read(cx).session_info(id).cloned();
        let is_gone = match &popup {
            Some(SessionPopup::Menu { id, place }) => {
                self.menu = find(id).map(|session| (session, *place));
                self.menu.is_none()
            }
            Some(SessionPopup::Delete { id }) => {
                self.dialog = find(id);
                self.dialog.is_none()
            }
            Some(SessionPopup::DeleteSelected) => {
                let app = app.read(cx);
                self.many = app.selection.as_ref().map(|selection| {
                    (selection.picked(&app.sessions).len(), selection.carried(&app.sessions).len())
                });
                self.many.is_none()
            }
            Some(SessionPopup::Rename { .. }) | None => false,
        };
        // The session was deleted meanwhile. Nothing is shown, so the popup must not stay and take the clicks.
        if is_gone {
            return self.close(cx);
        }
        if popup != self.shown {
            match &popup {
                Some(SessionPopup::Menu { .. }) => window.focus(&self.focus, cx),
                // So that Enter does not delete by accident.
                Some(SessionPopup::Delete { .. } | SessionPopup::DeleteSelected) => {
                    window.focus(&self.cancel_focus, cx)
                }
                Some(SessionPopup::Rename { .. }) | None => {}
            }
            self.shown = popup;
        }
        cx.notify();
    }

    fn close(&self, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.close_popup(cx));
    }

    fn on_shortcut(&mut self, id: &str, action: UserAction, cx: &mut Context<Self>) {
        match action {
            // Esc only closes the menu: it must not stop the agent too. The menu's own key closes it too.
            UserAction::Stop | UserAction::SessionMenu => self.close(cx),
            UserAction::RenameSession => self.app.update(cx, |app, cx| rename(app, id, cx)),
            _ => {
                self.close(cx);
                cx.propagate();
            }
        }
    }

    /// `t` is how far it is open.
    fn menu(
        &self,
        session: &SessionInfo,
        place: Point<Pixels>,
        is_open: bool,
        t: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_working = self.app.read(cx).is_working(&session.id);
        let (pin, pin_job): (_, Job) = match session.is_pinned {
            true => ("Unpin", |app, id, cx| app.pin_session(id, false, cx)),
            false => ("Pin to top", |app, id, cx| app.pin_session(id, true, cx)),
        };
        let (archive, archive_job): (_, Job) = match session.is_archived {
            true => ("Bring back from archive", AppState::bring_back_session),
            false => ("Archive", AppState::archive_session),
        };
        let show_folder = format!("Open folder in {FILE_MANAGER}");
        let item = |label: SharedString, job| self.item(label, session, job, cx);
        // The backend cannot do these while a task runs.
        let unless_working = |label: &'static str, job| match is_working {
            true => row(label, colors.ink).id(label).opacity(0.45),
            false => item(label.into(), job),
        };

        let (on_shortcut, on_key) = (session.id.clone(), session.id.clone());
        let card = div()
            .w(px(MENU_WIDTH))
            .p(px(6.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow(high_shadow())
            .occlude()
            .track_focus(&self.focus)
            .on_action(cx.listener(move |menu, Run(action): &Run, _, cx| {
                menu.on_shortcut(&on_shortcut, *action, cx);
            }))
            .on_key_down(cx.listener(move |menu, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "delete" | "backspace") {
                    menu.app.update(cx, |app, cx| app.ask_to_delete(&on_key, cx));
                }
            }))
            .child(item("Rename".into(), rename).child(key("F2", cx).text_color(colors.ink)))
            .child(item(pin.into(), pin_job))
            .child(unless_working("Duplicate", AppState::duplicate_session))
            .child(item(show_folder.into(), AppState::show_session_folder))
            .child(item("Copy transcript as Markdown".into(), AppState::copy_transcript))
            .child(div().h(px(1.0)).mx(px(6.0)).my(px(4.0)).bg(colors.line))
            .child(unless_working("Select…", AppState::start_selection))
            .child(unless_working(archive, archive_job))
            .child(
                unless_working("Delete…", AppState::ask_to_delete)
                    .text_color(colors.stop_text)
                    .child(key(DELETE_KEY, cx).text_color(colors.stop_text)),
            )
            .when(is_working, |card| card.child(why_not(cx)));
        let card = motion::surface(card, is_open, t);
        anchored().position(place).snap_to_window_with_margin(px(8.0)).child(card)
    }

    fn item(&self, label: SharedString, session: &SessionInfo, job: Job, cx: &App) -> Stateful<Div> {
        let (hovered, pressed) = (colors(cx).fill, colors(cx).line);
        let (app, id) = (self.app.clone(), session.id.clone());
        row(label.clone(), colors(cx).ink)
            .id(label)
            .cursor_pointer()
            .hover(move |item| item.bg(hovered))
            .active(move |item| item.bg(pressed))
            .on_click(move |_, _, cx| {
                app.update(cx, |app, cx| {
                    app.close_popup(cx);
                    job(app, &id, cx);
                });
            })
    }
}

fn rename(app: &mut AppState, id: &str, cx: &mut Context<AppState>) {
    app.open_popup(SessionPopup::Rename { id: id.into() }, cx);
}

fn row(label: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(7.0))
        .text_ui()
        .text_color(color)
        .child(div().flex_1().child(label.into()))
}

fn key(key: &'static str, cx: &App) -> Div {
    div().ml(px(18.0)).text_size(scaled(12.0)).text_color(colors(cx).secondary).child(key)
}

fn why_not(cx: &App) -> Div {
    div()
        .px(px(10.0))
        .pt(px(4.0))
        .pb(px(8.0))
        .text_caption()
        .line_height(scaled(18.75))
        .text_color(colors(cx).secondary)
        .child("Codez is working here. Stop it to duplicate, archive or delete the session.")
}

impl Render for SessionMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_menu = matches!(self.shown, Some(SessionPopup::Menu { .. }));
        let is_one = matches!(self.shown, Some(SessionPopup::Delete { .. }));
        let is_many = self.shown == Some(SessionPopup::DeleteSelected);
        let is_dialog = is_one || is_many;
        // While it closes, the last one shown stays.
        if is_dialog {
            self.is_many = is_many;
        }
        let menu_open = motion::presence("menu", is_menu, motion::STANDARD, window, cx);
        let dialog_open = motion::presence("dialog", is_dialog, motion::STANDARD, window, cx);
        let menu = menu_open.zip(self.menu.as_ref()).map(|(t, (session, place))| {
            screen(is_menu, cx).child(self.menu(session, *place, is_menu, t, cx))
        });
        let dialog = dialog_open.and_then(|t| {
            let dialog = match self.is_many {
                true => self
                    .many
                    .map(|(chats, subchats)| self.delete_many_dialog(chats, subchats, is_dialog, t, cx)),
                false => self.dialog.as_ref().map(|session| self.delete_dialog(session, is_dialog, t, cx)),
            };
            dialog.map(|dialog| screen(is_dialog, cx).child(dialog))
        });
        // Above the sidebar of a narrow window, which is deferred too.
        let screens = [menu, dialog].into_iter().flatten().map(|screen| deferred(screen).with_priority(1));
        div().absolute().inset_0().children(screens)
    }
}

/// Below what is open, so that a click beside it only closes it.
fn screen(is_open: bool, cx: &Context<SessionMenu>) -> Div {
    div().absolute().inset_0().when(is_open, |screen| {
        screen.occlude().on_any_mouse_down(cx.listener(|menu, _, _, cx| menu.close(cx)))
    })
}
