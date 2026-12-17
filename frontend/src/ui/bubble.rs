//! The background of the selected row in a sidebar: a bubble that grows out of the page at its right.
//! It moves to the row that is selected next, also from the chats to the settings and back.

use std::time::Instant;

use gpui_kit::{
    App, Bounds, Div, Global, PathBuilder, Pixels, SharedString, Window, canvas, div, point, prelude::*, px,
};

use crate::theme::{Colors, colors, motion};

const RADIUS: f32 = 14.0;
/// The curves above and below that lead into the page.
const CURVE_WIDTH: f32 = 23.5;
const CURVE_HEIGHT: f32 = 19.5;
/// So wide is the bubble when it starts to grow out of the page.
const LEAST_WIDTH: f32 = CURVE_WIDTH + 2.0 * RADIUS;

/// Goes into the selected row, which has to be `relative`, and tells the bubble where it is.
/// `reach` is how far the page is from the right end of the row.
pub fn bubble_place(id: impl Into<SharedString>, reach: f32) -> Div {
    let id = id.into();
    let note = move |bounds: Bounds<Pixels>, _: &mut Window, cx: &mut App| {
        cx.default_global::<Bubble>().selected = Some((id, bounds));
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        // One pixel over the border of the page, so that there is no line between them.
        .right(px(-reach - 1.0))
        .child(canvas(note, |_, _, _, _| {}).size_full())
}

/// The first child of the list of rows, so that it lies behind all of them.
pub fn bubble() -> Div {
    let paint = |_: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let now = Instant::now();
        let is_still = cx.reduce_motion();
        let bubble = cx.default_global::<Bubble>();
        // Where the row is became known before anything is painted.
        let selected = bubble.selected.take();
        let Some((id, mut bounds)) = selected else {
            bubble.travel = None;
            return;
        };
        let travel = Travel::to(bubble.travel.take(), id, bounds.top().into(), now);
        let (moved, grown) = if is_still { (0.0, 1.0) } else { travel.at(now) };
        bubble.travel = Some(Travel { shown_at: travel.row + moved, ..travel });
        let width = px(LEAST_WIDTH) + (bounds.size.width - px(LEAST_WIDTH)) * grown;
        bounds.origin.x = bounds.right() - width;
        bounds.origin.y += px(moved);
        bounds.size.width = width;
        paint_bubble(bounds, &colors(cx).clone(), window);
        if moved != 0.0 || grown < 1.0 {
            window.request_animation_frame();
        }
    };
    div().absolute().child(canvas(|_, _, _| {}, paint))
}

/// The same for all lists, because only one of them is on screen.
#[derive(Default)]
struct Bubble {
    /// The selected row and its place in the window, until the bubble is painted.
    selected: Option<(SharedString, Bounds<Pixels>)>,
    travel: Option<Travel>,
}

impl Global for Bubble {}

/// The way of the bubble to the selected row.
#[derive(Debug, Clone)]
struct Travel {
    to: SharedString,
    /// Where the row is now. It moves when the list scrolls, and the bubble moves with it.
    row: f32,
    /// How far from the row the bubble started. `None`: it grows out of the page at the row.
    distance: Option<f32>,
    started: Instant,
    /// Where the bubble was painted last.
    shown_at: f32,
}

impl Travel {
    /// Goes on with the way to the same row, or starts the way to another one from where the bubble is.
    fn to(last: Option<Self>, id: SharedString, row: f32, now: Instant) -> Self {
        match last {
            Some(last) if last.to == id => Self { row, ..last },
            Some(last) => {
                let distance = Some(last.shown_at - row);
                Self { to: id, row, distance, started: now, shown_at: last.shown_at }
            }
            None => Self { to: id, row, distance: None, started: now, shown_at: row },
        }
    }

    /// How far the bubble still is from the row, and how much of its width is out of the page.
    fn at(&self, now: Instant) -> (f32, f32) {
        let time = (now - self.started).as_secs_f32() / motion::GENTLE.as_secs_f32();
        let done = motion::ease(time.min(1.0));
        match self.distance {
            Some(distance) => (distance * (1.0 - done), 1.0),
            None => (0.0, done),
        }
    }
}

/// One line from the page above the bubble, around it, and back into the page below.
fn paint_bubble(bounds: Bounds<Pixels>, colors: &Colors, window: &mut Window) {
    let half = px(0.5);
    let edge = |mut path: PathBuilder, right: Pixels| {
        let left = bounds.left() + half;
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
    // Up to the end, so that nothing is left of the border of the page where the bubble joins it.
    let mut inside = edge(PathBuilder::fill(), bounds.right());
    inside.close();
    if let Ok(inside) = inside.build() {
        window.paint_path(inside, colors.sheet);
    }
    if let Ok(line) = edge(PathBuilder::stroke(px(1.0)), bounds.right() - half).build() {
        window.paint_path(line, colors.bubble_edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubble_slides_from_where_it_is() {
        let start = Instant::now();
        let end = start + motion::GENTLE;
        let first = Travel::to(None, "a".into(), 100.0, start);
        assert_eq!(first.at(start), (0.0, 0.0), "it grows at its row");
        assert_eq!(first.at(end), (0.0, 1.0));

        let next = Travel::to(Some(first), "b".into(), 300.0, end);
        assert_eq!(next.at(end), (-200.0, 1.0), "it starts at the row before");
        let halfway = end + motion::GENTLE / 2;
        let (moved, _) = next.at(halfway);
        assert!((-200.0..0.0).contains(&moved));
        assert_eq!(next.at(end + motion::GENTLE), (0.0, 1.0));

        // The list scrolls, and then another row is selected before the bubble arrived.
        let scrolled = Travel::to(Some(next), "b".into(), 280.0, halfway);
        assert_eq!(scrolled.at(halfway).0, moved, "it moves with the list");
        let shown_at = 280.0 + moved;
        let back = Travel::to(Some(Travel { shown_at, ..scrolled }), "a".into(), 80.0, halfway);
        assert_eq!(back.at(halfway).0, shown_at - 80.0, "it does not jump");
    }
}
