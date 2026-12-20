//! The card of a question that the AI asks: the choices, the recommended one first, and the way to an own
//! answer.

use codez_backend::domain::Question;
use gpui_kit::{Context, Div, FontWeight, SharedString, div, prelude::*, px};

use super::{attachments::Draft, view::SessionPage};
use crate::{
    theme::{
        TextStyles, colors, radius,
        tokens::{scaled, text_size},
    },
    ui::{Button, ButtonStyle, IconName, icon},
};

/// An answered question stays in the chat without its choices: the answer is the message after it.
pub fn question_card(question: &Question, entry: usize, is_open: bool, cx: &Context<SessionPage>) -> Div {
    let colors = colors(cx);
    let (fill, sign) = match is_open {
        true => (colors.accent.opacity(0.09), colors.accent),
        false => (colors.group, colors.secondary),
    };
    let title = if is_open { "Codez has a question" } else { "Codez asked" };
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .text_body()
        .line_height(scaled(22.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(SharedString::from(question.question.clone()))
        .when(is_open, |text| text.child(choices(question, entry, cx)));
    div()
        .flex()
        .w_full()
        .gap(px(12.0))
        .p(px(16.0))
        .rounded(radius::GROUP)
        .bg(fill)
        .child(div().pt(px(2.0)).child(icon(IconName::CircleHelp, 18.0, sign)))
        .child(text)
}

fn choices(question: &Question, entry: usize, cx: &Context<SessionPage>) -> Div {
    let rows = question.choices.iter().enumerate().map(|(place, choice)| {
        let is_best = place == 0;
        let colors = colors(cx);
        let (hovered, pressed) = (colors.fill, colors.line);
        let answer: SharedString = choice.answer.clone().into();
        let lines = [choice.detail.as_str(), if is_best { &question.why } else { "" }];
        let lines = lines.into_iter().filter(|line| !line.is_empty()).map(|line| {
            div()
                .text_size(scaled(text_size::CAPTION))
                .line_height(scaled(18.0))
                .text_color(colors.secondary)
                .child(line.to_owned())
        });
        let badge = is_best.then(|| {
            div()
                .flex_none()
                .px(px(7.0))
                .rounded(px(5.0))
                .bg(colors.accent.opacity(0.12))
                .text_caption()
                .text_color(colors.accent)
                .child("Recommended")
        });
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(div().min_w_0().font_weight(FontWeight::MEDIUM).child(answer.clone()))
            .children(badge);
        div()
            .id(("choice", entry * 8 + place))
            .debug_selector(move || format!("choice-{place}"))
            .flex()
            .flex_col()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(radius::ROW)
            .border_1()
            .border_color(if is_best { colors.accent } else { colors.line })
            .bg(colors.card)
            .cursor_pointer()
            .hover(move |row| row.bg(hovered))
            .active(move |row| row.bg(pressed))
            .child(head)
            .children(lines)
            .on_click(cx.listener(move |page: &mut SessionPage, _, _, cx| {
                let draft = Draft { text: answer.to_string(), items: Vec::new() };
                page.app.update(cx, |app, cx| app.send(draft, cx));
            }))
    });
    let own = Button::new(("own-answer", entry), "Something else…", ButtonStyle::Link).small().on_click(
        cx.listener(|page: &mut SessionPage, _, window, cx| {
            page.composer.update(cx, |composer, cx| composer.focus(window, cx));
        }),
    );
    div().flex().flex_col().items_start().gap(px(6.0)).pt(px(10.0)).children(rows).child(own)
}
