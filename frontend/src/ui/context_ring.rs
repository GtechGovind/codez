use std::f32::consts::{PI, TAU};

use gpui_kit::{Bounds, Hsla, PathBuilder, Pixels, Window, canvas, div, point, prelude::*, px, relative};

/// One coloured part of the bar. The shares of all parts add up to at most 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub share: f32,
    pub color: Hsla,
}

/// How full the context is, as a ring. `share` is from 0 to 1.
pub fn context_ring(share: f32, color: Hsla, track: Hsla) -> impl IntoElement {
    let paint = move |bounds, (), window: &mut Window, _: &mut gpui_kit::App| {
        paint_arc(bounds, 1.0, track, window);
        paint_arc(bounds, share.clamp(0.0, 1.0), color, window);
    };
    canvas(|_, _, _| {}, paint).flex_none().size(px(16.0))
}

/// An arc from the top, clockwise.
fn paint_arc(bounds: Bounds<Pixels>, share: f32, color: Hsla, window: &mut Window) {
    const STEPS: usize = 48;
    if share <= 0.0 {
        return;
    }
    let width = px(2.0);
    let radius = bounds.size.width / 2.0 - width;
    let at = |step: usize| {
        let angle = TAU * share * step as f32 / STEPS as f32 - PI / 2.0;
        bounds.center() + point(radius * angle.cos(), radius * angle.sin())
    };
    let mut path = PathBuilder::stroke(width);
    path.move_to(at(0));
    (1..=STEPS).for_each(|step| path.line_to(at(step)));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The same as a bar, split by kind.
pub fn context_bar(parts: &[Part], track: Hsla, height: Pixels) -> impl IntoElement {
    let parts = parts.iter().enumerate().map(|(index, part)| {
        let part = div().h_full().w(relative(part.share)).bg(part.color);
        // The bar does not clip to its round ends, so the first part has one itself.
        part.when(index == 0, |part| part.rounded_l_full())
    });
    div().flex().h(height).rounded_full().overflow_hidden().bg(track).children(parts)
}
