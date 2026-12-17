//! Asks before a session is deleted.

use codez_backend::domain::SessionInfo;
use gpui_kit::{AnimationExt, Context, Div, MouseButton, black, div, prelude::*, px};

use super::SessionMenu;
use crate::{
    actions::{Run, UserAction},
    theme::{TextStyles, colors, motion, radius, tokens::high_shadow},
    ui::{Button, ButtonStyle},
};

impl SessionMenu {
    pub(super) fn delete_dialog(&self, session: &SessionInfo, cx: &Context<Self>) -> Div {
        let colors = colors(cx);
        let title = if session.title.is_empty() { "New session" } else { &session.title };
        let text = format!(
            "The transcript is removed from Codez. Files in {} are not touched. This can't be undone.",
            session.folder.display()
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
            .relative()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w(px(424.0))
            .max_w_full()
            .p(px(22.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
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
            .child(div().text_heading().line_clamp(2).child(format!("Delete \"{title}\"?")))
            .child(div().text_ui().child(text))
            .child(div().flex().justify_end().gap(px(8.0)).pt(px(10.0)).child(cancel).child(delete))
            .with_animation("delete-dialog", motion::standard(), |card, t| {
                card.opacity(t).top(px(4.0 * (1.0 - t)))
            });
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .p(px(16.0))
            .bg(black().opacity(0.26))
            .child(card)
    }
}
