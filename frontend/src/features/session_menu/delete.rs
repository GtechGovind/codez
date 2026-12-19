//! Asks before a session is deleted.

use codez_backend::domain::SessionInfo;
use gpui_kit::{Context, Div, MouseButton, black, div, prelude::*, px};

use super::SessionMenu;
use crate::{
    actions::{Run, UserAction},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
    ui::{Button, ButtonStyle},
};

impl SessionMenu {
    /// `t` is how far it is open.
    pub(super) fn delete_dialog(
        &self,
        session: &SessionInfo,
        is_open: bool,
        t: f32,
        cx: &Context<Self>,
    ) -> Div {
        let colors = colors(cx);
        let title = if session.title.is_empty() { "New session" } else { &session.title };
        // The folder by its name: a full path breaks the sentence over several lines.
        let text = format!(
            "The transcript is removed from Codez. The files in {} are not touched. This can't be undone.",
            crate::app::folder_name(&session.folder)
        );
        let cancel = Button::new("cancel", "Cancel", ButtonStyle::Secondary)
            .focus(&self.cancel_focus)
            .on_click(cx.listener(|menu, _, _, cx| menu.close(cx)));
        let id = session.id.clone();
        let delete = Button::new("delete", "Delete", ButtonStyle::Danger).focus(&self.delete_focus).on_click(
            cx.listener(move |menu, _, _, cx| {
                menu.app.update(cx, |app, cx| app.delete_session(&id, cx));
            }),
        );
        let card = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w(px(382.0))
            .max_w_full()
            .p(px(22.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .text_color(colors.ink)
            .shadow(high_shadow())
            .occlude()
            // A press on the card is not one beside it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|menu, Run(action): &Run, _, cx| {
                // Nothing else works until this is answered.
                if *action == UserAction::Stop {
                    menu.close(cx);
                }
            }))
            .child(
                div()
                    .text_heading()
                    .line_height(scaled(21.0))
                    .line_clamp(2)
                    .child(format!("Delete \"{title}\"?")),
            )
            .child(div().text_body().line_height(scaled(21.0)).text_color(colors.soft).child(text))
            .child(div().flex().justify_end().gap(px(8.0)).pt(px(8.0)).child(cancel).child(delete));
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .p(px(16.0))
            .bg(black().opacity(0.28 * t))
            .child(motion::surface(card, is_open, t))
    }
}
