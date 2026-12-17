use std::f32::consts::{PI, TAU};

use gpui_kit::{
    App, Bounds, ElementId, Hsla, IntoElement, PathBuilder, Pixels, Window, canvas, div, point, prelude::*,
    px, relative,
};

use crate::theme::motion;

/// One coloured part of the bar. The shares of all parts add up to at most 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub share: f32,
    pub color: Hsla,
}

/// How full the context is: a circle, filled from the top as far as it is used. `share` is from 0 to 1.
pub fn context_meter(share: f32, fill: Hsla, edge: Hsla) -> impl IntoElement {
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut gpui_kit::App| {
        paint_slice(bounds, share.clamp(0.0, 1.0), fill, window);
    };
    div()
        .flex_none()
        .size(px(18.0))
        .p(px(1.0))
        .rounded_full()
        .border(px(1.5))
        .border_color(edge)
        .child(canvas(|_, _, _| {}, paint).size_full())
}

/// A slice of a circle, clockwise from the top.
fn paint_slice(bounds: Bounds<Pixels>, share: f32, color: Hsla, window: &mut Window) {
    const STEPS: usize = 48;
    if share <= 0.0 {
        return;
    }
    let radius = bounds.size.width / 2.0;
    let at = |step: usize| {
        let angle = TAU * share * step as f32 / STEPS as f32 - PI / 2.0;
        bounds.center() + point(radius * angle.cos(), radius * angle.sin())
    };
    let mut path = PathBuilder::fill();
    path.move_to(bounds.center());
    (0..=STEPS).for_each(|step| path.line_to(at(step)));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// The same as a bar, split by kind. The parts grow and shrink to their new shares.
pub fn context_bar(parts: &[Part], track: Hsla, height: Pixels) -> impl IntoElement + use<> {
    ContextBar { parts: parts.to_vec(), track, height }
}

#[derive(IntoElement)]
struct ContextBar {
    parts: Vec<Part>,
    track: Hsla,
    height: Pixels,
}

impl RenderOnce for ContextBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let parts = self.parts.into_iter().enumerate().map(|(index, part)| {
            let id = ElementId::from(("context-part", index));
            let share = motion::glide(id, part.share, motion::GENTLE, window, cx);
            let part = div().h_full().w(relative(share)).bg(part.color);
            // The bar does not clip to its round ends, so the first part has one itself.
            part.when(index == 0, |part| part.rounded_l_full())
        });
        let parts: Vec<_> = parts.collect();
        div().flex().h(self.height).rounded_full().overflow_hidden().bg(self.track).children(parts)
    }
}
