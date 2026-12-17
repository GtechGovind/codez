use gpui_kit::{App, Bounds, Div, PathBuilder, Pixels, Window, canvas, div, point, prelude::*, px};

use crate::theme::{Colors, colors};

const RADIUS: f32 = 14.0;
/// The curves above and below that lead into the page.
const CURVE_WIDTH: f32 = 23.5;
const CURVE_HEIGHT: f32 = 19.5;

/// The background of the selected row in a sidebar: a bubble that grows out of the page at its right.
/// `reach` is how far the page is from the right end of the row. The row has to be `relative`, and what
/// it shows comes after the bubble.
pub fn bubble(reach: f32, cx: &App) -> Div {
    let colors = colors(cx).clone();
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        paint_bubble(bounds, &colors, window);
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        // One pixel over the border of the page, so that there is no line between them.
        .right(px(-reach - 1.0))
        .child(canvas(|_, _, _| {}, paint).size_full())
}

/// One line from the page above the bubble, around it, and back into the page below.
fn paint_bubble(bounds: Bounds<Pixels>, colors: &Colors, window: &mut Window) {
    let edge = |mut path: PathBuilder| {
        let half = px(0.5);
        let (left, right) = (bounds.left() + half, bounds.right() - half);
        let (top, bottom) = (bounds.top() + half, bounds.bottom() - half);
        let (radius, width, height) = (px(RADIUS), px(CURVE_WIDTH), px(CURVE_HEIGHT));
        let start = right - width;
        path.move_to(point(right, top - height));
        path.cubic_bezier_to(
            point(start, top),
            point(right, top - height * 0.28),
            point(start + width * 0.6, top),
        );
        path.line_to(point(left + radius, top));
        // The two ends on the left are half circles if the row is low.
        let radius = radius.min((bottom - top) / 2.0);
        path.arc_to(point(radius, radius), px(0.0), false, false, point(left, top + radius));
        path.line_to(point(left, bottom - radius));
        path.arc_to(point(radius, radius), px(0.0), false, false, point(left + radius, bottom));
        path.line_to(point(start, bottom));
        path.cubic_bezier_to(
            point(right, bottom + height),
            point(start + width * 0.6, bottom),
            point(right, bottom + height * 0.28),
        );
        path
    };
    let mut inside = edge(PathBuilder::fill());
    inside.close();
    if let Ok(inside) = inside.build() {
        window.paint_path(inside, colors.sheet);
    }
    if let Ok(line) = edge(PathBuilder::stroke(px(1.0))).build() {
        window.paint_path(line, colors.bubble_edge);
    }
}
