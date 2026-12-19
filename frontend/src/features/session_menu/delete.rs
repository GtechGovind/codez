//! Asks before a session is deleted, or the chats picked in the sidebar.

use codez_backend::domain::SessionInfo;
use gpui_kit::{
    App, ClickEvent, Context, Div, MouseButton, SharedString, Window, black, div, prelude::*, px,
};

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
        let title = crate::app::title_of(&session.title);
        // The folder by its name: a full path breaks the sentence over several lines.
        let subchats =
            self.app.read(cx).sessions.iter().filter(|other| other.parent.as_ref() == Some(&session.id));
        let text = format!(
            "The transcript is removed from Codez.{} The files in {} are not touched. This can't be undone.",
            subchats_line(subchats.count()),
            crate::app::folder_name(&session.folder)
        );
        let id = session.id.clone();
        let delete = cx.listener(move |menu, _: &ClickEvent, _, cx| {
            menu.app.update(cx, |app, cx| app.delete_session(&id, cx));
        });
        self.dialog(format!("Delete \"{title}\"?"), text, "Delete".into(), delete, is_open, t, cx)
    }

    /// The one question before the chats picked in the sidebar are deleted: `chats` of them, and the
    /// `subchats` that go with them.
    pub(super) fn delete_many_dialog(
        &self,
        chats: usize,
        subchats: usize,
        is_open: bool,
        t: f32,
        cx: &Context<Self>,
    ) -> Div {
        let delete = cx.listener(|menu, _: &ClickEvent, _, cx| {
            menu.app.update(cx, |app, cx| app.delete_selected(cx));
        });
        let (title, text) = many_texts(chats, subchats);
        self.dialog(title, text, format!("Delete {chats}").into(), delete, is_open, t, cx)
    }

    /// A card over a dim window, with Cancel and a red button that deletes.
    #[allow(clippy::too_many_arguments)]
    fn dialog(
        &self,
        title: String,
        text: String,
        delete_label: SharedString,
        on_delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        is_open: bool,
        t: f32,
        cx: &Context<Self>,
    ) -> Div {
        let colors = colors(cx);
        let cancel = Button::new("cancel", "Cancel", ButtonStyle::Secondary)
            .focus(&self.cancel_focus)
            .on_click(cx.listener(|menu, _, _, cx| menu.close(cx)));
        let delete = Button::new("delete", delete_label, ButtonStyle::Danger)
            .focus(&self.delete_focus)
            .on_click(on_delete);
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
            .child(div().text_heading().line_height(scaled(21.0)).line_clamp(2).child(title))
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

/// The sentence that says the subchats go too, with a space before it. Empty without subchats.
fn subchats_line(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => " Its subchat is deleted too.".into(),
        count => format!(" Its {count} subchats are deleted too."),
    }
}

/// The title and the text of the question before several chats are deleted.
pub fn many_texts(chats: usize, subchats: usize) -> (String, String) {
    let title = match chats {
        1 => "Delete 1 chat?".to_owned(),
        chats => format!("Delete {chats} chats?"),
    };
    let subchats = match subchats {
        0 => String::new(),
        1 => "Their subchat is deleted too. ".into(),
        count => format!("Their {count} subchats are deleted too. "),
    };
    (title, format!("{subchats}The transcripts are removed for good. This cannot be undone."))
}

#[cfg(test)]
mod tests {
    use super::{many_texts, subchats_line};

    #[test]
    fn the_dialog_counts_the_subchats_that_go_too() {
        assert_eq!(subchats_line(0), "");
        assert_eq!(subchats_line(1), " Its subchat is deleted too.");
        assert_eq!(subchats_line(3), " Its 3 subchats are deleted too.");
    }

    #[test]
    fn the_question_for_several_chats_counts_them() {
        let (title, text) = many_texts(2, 1);
        assert_eq!(title, "Delete 2 chats?");
        assert_eq!(
            text,
            "Their subchat is deleted too. The transcripts are removed for good. This cannot be undone."
        );
        let (title, text) = many_texts(1, 0);
        assert_eq!(title, "Delete 1 chat?");
        assert!(text.starts_with("The transcripts"));
    }
}
