use gpui_kit::{
    Animation, AnimationExt, App, ElementId, Pixels, div, linear_color_stop, linear_gradient, prelude::*, px,
    relative,
};

use crate::theme::{colors, motion};

/// A grey line in the place of a text that is still loading. A light sweeps over it.
pub fn skeleton_line(id: impl Into<ElementId>, width: Pixels, cx: &App) -> impl IntoElement {
    let sweep = Animation::new(motion::SKELETON).repeat_synced();
    let bright = colors(cx).sheet.opacity(0.7);
    let clear = colors(cx).sheet.opacity(0.0);
    let half = |from, to| {
        let gradient = linear_gradient(90.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0));
        div().flex_1().bg(gradient)
    };
    let light = div()
        .absolute()
        .top_0()
        .bottom_0()
        .flex()
        .w(relative(0.6))
        .child(half(clear, bright))
        .child(half(bright, clear))
        .with_animation(id, sweep, |light, t| light.left(relative(1.6 * t - 0.6)));
    div()
        .relative()
        .h(px(12.0))
        .w(width)
        .max_w_full()
        .rounded_full()
        .overflow_hidden()
        .bg(colors(cx).line)
        .child(light)
}
