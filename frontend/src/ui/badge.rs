use std::f32::consts::PI;

use gpui_kit::{Animation, AnimationExt, App, Div, ElementId, FontWeight, Hsla, div, prelude::*, px};

use crate::theme::{TextStyles, colors, motion, tokens::scaled};

/// Marks a control the backend cannot serve yet.
pub fn later_badge(cx: &App) -> Div {
    div()
        .flex_none()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(colors(cx).later_fill)
        .text_color(colors(cx).later_text)
        .text_size(scaled(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child("LATER")
}

/// A status dot. Without a colour it is only a ring.
pub fn dot(color: Option<Hsla>, cx: &App) -> Div {
    let dot = div().flex_none().size(px(8.0)).rounded_full();
    match color {
        Some(color) => dot.bg(color),
        None => dot.border_1().border_color(colors(cx).secondary.opacity(0.6)),
    }
}

/// The dot of a session at work: a soft ring around it breathes.
pub fn working_dot(id: impl Into<ElementId>, cx: &App) -> impl IntoElement {
    let color = colors(cx).working;
    let breathe = Animation::new(motion::BREATHE).repeat_synced();
    let ring = div().absolute().inset(px(-3.0)).rounded_full().bg(color);
    let ring = ring.with_animation(id, breathe, |ring, t| ring.opacity(0.1 + 0.25 * (t * PI).sin()));
    div().relative().flex_none().size(px(8.0)).child(ring).child(dot(Some(color), cx))
}

/// A small number at the end of a row.
pub fn count(number: usize, cx: &App) -> Div {
    div().flex_none().text_caption().text_color(colors(cx).secondary).child(number.to_string())
}
