use std::f32::consts::PI;

use gpui_kit::{Animation, AnimationExt, App, Div, ElementId, Hsla, div, prelude::*, px};

use crate::theme::{colors, motion};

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
