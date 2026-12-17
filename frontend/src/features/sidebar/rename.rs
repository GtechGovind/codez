//! The name of a session, edited in its place in the list.

use gpui_kit::{
    Context, Div, Entity, Subscription, Window,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use super::{ROW_HEIGHT, Sidebar, folders::archived};
use crate::{
    actions::{Run, UserAction},
    app::{SessionPopup, group_by_folder},
    theme::{TextStyles, colors, radius},
};

/// The name field that is open.
pub(super) struct Rename {
    pub id: String,
    input: Entity<InputState>,
    _on_input: Subscription,
}

impl Sidebar {
    /// Opens the field when the app asks for it.
    pub(super) fn follow_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.app.read(cx);
        let wanted = match &app.popup {
            Some(SessionPopup::Rename { id }) => app.session_info(id).cloned(),
            _ => None,
        };
        let open = self.rename.as_ref().map(|rename| rename.id.as_str());
        if open == wanted.as_ref().map(|session| session.id.as_str()) {
            return;
        }
        // Something else was opened, such as the menu of another session.
        self.save_name(cx);
        let Some(session) = wanted else { return };

        match session.is_archived {
            true => self.is_archive_open = true,
            false => drop(self.folded.remove(&session.folder)),
        }
        let input = cx.new(|cx| InputState::new(window, cx).default_value(session.title.clone()));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let on_input = cx.subscribe(&input, |sidebar, _, event, cx| match event {
            InputEvent::PressEnter { .. } => {
                sidebar.save_name(cx);
                sidebar.app.update(cx, |app, cx| app.close_popup(cx));
            }
            InputEvent::Blur => sidebar.leave_name(cx),
            _ => {}
        });
        if let Some(row) = self.row_of(&session.id, cx) {
            self.scroll.scroll_to_item(row);
        }
        self.rename = Some(Rename { id: session.id, input, _on_input: on_input });
    }

    /// The place of a session among all rows of the list, with the rows of the folders.
    fn row_of(&self, id: &str, cx: &Context<Self>) -> Option<usize> {
        let sessions = &self.app.read(cx).sessions;
        let mut rows = Vec::new();
        for group in group_by_folder(sessions) {
            rows.push(None);
            if !self.folded.contains(group.path) {
                rows.extend(group.sessions.iter().map(|session| Some(session.id.as_str())));
            }
        }
        rows.push(None);
        rows.extend(archived(sessions).iter().map(|session| Some(session.id.as_str())));
        rows.iter().position(|row| *row == Some(id))
    }

    fn save_name(&mut self, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take() else { return };
        let title = rename.input.read(cx).value();
        self.app.update(cx, |app, cx| app.rename_session(&rename.id, &title, cx));
    }

    /// The user clicked elsewhere. The keyboard is there now, so the composer must not take it.
    fn leave_name(&mut self, cx: &mut Context<Self>) {
        if self.rename.is_some() {
            self.save_name(cx);
            self.app.update(cx, |app, cx| {
                app.popup = None;
                cx.notify();
            });
        }
    }

    pub(super) fn name_field(&self, rename: &Rename, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW_HEIGHT))
            .ml(px(super::session_row::INDENT))
            .pl(px(21.0))
            .rounded(radius::ROW)
            .border_2()
            .border_color(colors.accent)
            .bg(colors.sheet)
            .on_mouse_down_out(cx.listener(|sidebar, _, _, cx| sidebar.leave_name(cx)))
            .on_action(cx.listener(|sidebar, Run(action): &Run, _, cx| match action {
                // Esc only closes the field. It must not stop the agent too.
                UserAction::Stop => {
                    sidebar.rename = None;
                    sidebar.app.update(cx, |app, cx| app.close_popup(cx));
                }
                UserAction::RenameSession => {}
                _ => cx.propagate(),
            }))
            .child(Input::new(&rename.input).appearance(false).text_ui())
    }
}
