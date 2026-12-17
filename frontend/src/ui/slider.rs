use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, Bounds, DragMoveEvent, EmptyView, MouseButton, Pixels, Window, canvas, div, prelude::*, px,
    relative, white,
};

use crate::theme::{
    colors,
    tokens::{hex, shadow},
};

const KNOB: f32 = 20.0;

/// The mouse holds the knob.
struct Knob;

/// A track with a few places for its knob. `step` is from 0 to `last`. A click or a drag anywhere on it
/// selects the nearest place.
pub fn step_slider(
    step: usize,
    last: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let colors = colors(cx);
    let place = |step: usize| relative(step as f32 / last as f32);
    let drawn_at = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let bounds = drawn_at.clone();
    let measure = canvas(move |bounds, _, _| drawn_at.set(bounds), |_, _, _, _| {}).absolute().size_full();
    let select = Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
        let bounds = bounds.get();
        let share = (x - bounds.left()) / bounds.size.width.max(px(1.0));
        let nearest = (share.clamp(0.0, 1.0) * last as f32).round() as usize;
        if nearest != step {
            on_select(nearest, window, cx);
        }
    });
    let track = || div().absolute().left_0().top(px(9.0)).h(px(4.0)).rounded(px(2.0));
    let dots = (1..=last).map(|step| {
        let dot = div().absolute().top(px(9.0)).left(place(step)).ml(px(-2.0)).size(px(4.0));
        dot.rounded_full().bg(colors.quiet.opacity(0.55))
    });
    let knob = div()
        .absolute()
        .top(px(1.0))
        .left(place(step))
        .ml(px(-KNOB / 2.0))
        .size(px(KNOB))
        .rounded_full()
        .border_1()
        .border_color(hex(0x000000).opacity(0.12))
        .bg(white())
        .shadow(vec![shadow(0.18, 2.0, 5.0)]);
    let (pressed, moved) = (select.clone(), select);
    div()
        .id("slider")
        .relative()
        .flex_1()
        .h(px(22.0))
        .ml(px(8.0))
        .mr(px(10.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| pressed(event.position.x, window, cx))
        .on_drag(Knob, |_, _, _, cx| cx.new(|_| EmptyView))
        .on_drag_move(move |drag: &DragMoveEvent<Knob>, window, cx| moved(drag.event.position.x, window, cx))
        .child(measure)
        .child(track().right_0().bg(colors.line))
        .children(dots)
        .child(track().w(place(step)).bg(colors.ink))
        .child(knob)
}
