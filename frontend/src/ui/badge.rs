use std::f32::consts::PI;

use gpui_kit::{Animation, AnimationExt, App, Div, ElementId, Hsla, SharedString, div, prelude::*, px};

use crate::theme::{TextStyles, colors, motion};

/// A status dot, always in a place of 8 pixels. Without a colour it is small and grey: nothing runs.
pub fn dot(color: Option<Hsla>, cx: &App) -> Div {
    let dot = div().flex_none().rounded_full();
    match color {
        Some(color) => dot.size(px(8.0)).bg(color),
        None => dot.size(px(6.0)).mx(px(1.0)).bg(colors(cx).idle),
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

/// Beside a model that costs nothing.
pub fn free_badge(cx: &App) -> Div {
    let colors = colors(cx);
    div()
        .flex_none()
        .px(px(7.0))
        .rounded(px(5.0))
        .bg(colors.done_fill)
        .text_caption()
        .text_color(colors.done_text)
        .child("Free")
}

/// The name of a model without its ending `(free)`, which the badge says already.
pub fn without_free(name: &str, is_free: bool) -> SharedString {
    let short = name.strip_suffix(" (free)").filter(|_| is_free);
    short.unwrap_or(name).to_owned().into()
}
