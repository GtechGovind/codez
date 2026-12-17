//! The check that draws itself, after a command and in the Done line.

use gpui_kit::{
    Animation, AnimationExt, App, Bounds, Div, ElementId, Hsla, PathBuilder, Pixels, Window, canvas, div,
    point, prelude::*, px,
};

/// The corners of Lucide's check, in its box of 24.
const START: (f32, f32) = (4.0, 12.0);
const CORNER: (f32, f32) = (9.0, 17.0);
const END: (f32, f32) = (20.0, 6.0);
/// The part of the line that is before the corner.
const FIRST_STROKE: f32 = 0.31;

pub fn drawn_check(
    id: impl Into<ElementId>,
    size: f32,
    color: Hsla,
    animation: Animation,
) -> impl IntoElement {
    div().flex_none().with_animation(id, animation, move |place, t| place.child(check_at(size, color, t)))
}

/// The check while it is drawn, from 0 to 1.
pub fn check_at(size: f32, color: Hsla, drawn: f32) -> Div {
    let paint = move |bounds, (), window: &mut Window, _: &mut App| paint_check(bounds, drawn, color, window);
    div().flex_none().size(px(size)).child(canvas(|_, _, _| {}, paint).size_full())
}

fn paint_check(bounds: Bounds<Pixels>, drawn: f32, color: Hsla, window: &mut Window) {
    let drawn = drawn.clamp(0.0, 1.0);
    if drawn == 0.0 {
        return;
    }
    let scale = bounds.size.width / 24.0;
    let at = |(x, y): (f32, f32)| bounds.origin + point(scale * x, scale * y);
    let mut path = PathBuilder::stroke(scale * 2.5);
    path.move_to(at(START));
    path.line_to(at(between(START, CORNER, (drawn / FIRST_STROKE).min(1.0))));
    if drawn > FIRST_STROKE {
        path.line_to(at(between(CORNER, END, (drawn - FIRST_STROKE) / (1.0 - FIRST_STROKE))));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn between(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}
