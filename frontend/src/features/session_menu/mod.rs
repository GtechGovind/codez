//! Story F15: the menu of a session, and the question before it is deleted. The sidebar and the header
//! of a session open the same menu.

mod delete;

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    AnimationExt, App, Context, Div, Entity, FocusHandle, Hsla, KeyDownEvent, Pixels, Point, SharedString,
    Stateful, Window, anchored, deferred, div, prelude::*, px,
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

pub struct SessionMenu {
    app: Entity<AppState>,
    shown: Option<SessionPopup>,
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
            focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            delete_focus: cx.focus_handle(),
        }
    }

    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let popup = app.read(cx).popup.clone();
        if popup != self.shown {
            match &popup {
                Some(SessionPopup::Menu { .. }) => window.focus(&self.focus, cx),
                // So that Enter does not delete by accident.
                Some(SessionPopup::Delete { .. }) => window.focus(&self.cancel_focus, cx),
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
            // Esc only closes the menu. It must not stop the agent too.
            UserAction::Stop => self.close(cx),
            UserAction::RenameSession => self.app.update(cx, |app, cx| rename(app, id, cx)),
            _ => {
                self.close(cx);
                cx.propagate();
            }
        }
    }

    fn menu(&self, session: &SessionInfo, place: Point<Pixels>, cx: &Context<Self>) -> impl IntoElement {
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
            .relative()
            .w(px(302.0))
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
            .child(unless_working(archive, archive_job))
            .child(
                unless_working("Delete…", AppState::ask_to_delete)
                    .text_color(colors.stop_text)
                    .child(key(DELETE_KEY, cx).text_color(colors.stop_text)),
            )
            .when(is_working, |card| card.child(why_not(cx)))
            .with_animation("session-menu", motion::standard(), |card, t| {
                card.opacity(t).top(px(4.0 * (1.0 - t)))
            });
        anchored().position(place).snap_to_window_with_margin(px(8.0)).child(card)
    }

    fn item(&self, label: SharedString, session: &SessionInfo, job: Job, cx: &App) -> Stateful<Div> {
        let hovered = colors(cx).fill;
        let (app, id) = (self.app.clone(), session.id.clone());
        row(label.clone(), colors(cx).ink)
            .id(label)
            .cursor_pointer()
            .hover(move |item| item.bg(hovered))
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let find = |id: &String| self.app.read(cx).session_info(id).cloned();
        let content = match &self.shown {
            Some(SessionPopup::Menu { id, place }) => {
                find(id).map(|session| self.menu(&session, *place, cx).into_any_element())
            }
            Some(SessionPopup::Delete { id }) => {
                find(id).map(|session| self.delete_dialog(&session, cx).into_any_element())
            }
            Some(SessionPopup::Rename { .. }) | None => None,
        };
        // Below what is open, so that a click beside it only closes it.
        let screen = content.map(|content| {
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_any_mouse_down(cx.listener(|menu, _, _, cx| menu.close(cx)))
                .child(content)
        });
        // Above the sidebar of a narrow window, which is deferred too.
        div().absolute().inset_0().children(screen.map(|screen| deferred(screen).with_priority(1)))
    }
}
