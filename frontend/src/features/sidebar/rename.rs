//! The name of a session, edited in its place in the list.

use crate::theme::tokens::scaled;
use gpui_kit::{
    AnimationExt, Context, Div, Entity, ScrollAnchor, Stateful, Subscription, Window,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use super::{
    CHAT_HEIGHT, Sidebar,
    session_row::{DOT_GAP, row_left},
};
use crate::{
    actions::{Run, UserAction},
    app::SessionPopup,
    theme::{TextStyles, colors, motion, radius},
};

/// The name field that is open.
pub(super) struct Rename {
    pub id: String,
    input: Entity<InputState>,
    /// The list scrolls here when the field opens.
    place: ScrollAnchor,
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
        let place = ScrollAnchor::for_handle(self.scroll.clone());
        place.scroll_to(window, cx);
        self.rename = Some(Rename { id: session.id, input, place, _on_input: on_input });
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

    /// `is_subchat`: the field is on the subchat's branch, as its row is.
    pub(super) fn name_field(
        &self,
        rename: &Rename,
        dot: Div,
        is_subchat: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let colors = colors(cx);
        let (accent, card) = (colors.accent, colors.card);
        // The border and the padding of the field are in the gap, so that the title stays in its place.
        let field = div()
            .flex_1()
            .min_w_0()
            .px(px(6.0))
            .rounded(radius::ROW)
            .border_2()
            .child(Input::new(&rename.input).appearance(false).text_caption().px_0())
            .with_animation("field", motion::quick(), move |field, t| {
                field.border_color(accent.opacity(t)).bg(card.opacity(t))
            });
        div()
            .id("rename")
            .anchor_scroll(Some(rename.place.clone()))
            .flex()
            .flex_none()
            .items_center()
            .h(scaled(CHAT_HEIGHT))
            .pl(px(row_left(is_subchat)))
            .gap(px(DOT_GAP - 8.0))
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
            .child(dot)
            .child(field)
    }
}
