//! The line that ties the rows of a list together, and the ring on it around the row that is open.
//! The ring moves to the row that is opened next, also from the chats to the settings and back.

use std::time::Instant;

use gpui_kit::{
    App, BorderStyle, Bounds, Div, Global, Hsla, PathBuilder, Pixels, SharedString, Window, canvas, div,
    fill, point, prelude::*, px, quad, size, transparent_black,
};

use crate::theme::{colors, mix, motion};

const LINE_WIDTH: f32 = 2.0;
/// Between the line and what is on it.
const CLEAR: f32 = 3.0;
/// Of the bend where a subchat's branch leaves the line.
const BEND: f32 = 9.0;

/// What the ring has to know about the open row: its id, and the colour of the ring.
pub type Open = (SharedString, Hsla);

/// Goes into the tile that a line starts at. The tile has to be `relative`.
pub fn thread_start(open: Option<Open>) -> Div {
    place(true, open)
}

/// Goes into the dot or the tile of a row further down the line. It has to be `relative`.
pub fn thread_stop(open: Option<Open>) -> Div {
    place(false, open)
}

fn place(is_start: bool, open: Option<Open>) -> Div {
    let note = move |bounds: Bounds<Pixels>, _: &mut Window, cx: &mut App| {
        let center = bounds.center();
        let (x, y, size) = (center.x.into(), center.y.into(), bounds.size.width.into());
        cx.default_global::<Thread>().stops.push(Stop { is_start, x, y, size, open });
    };
    div().absolute().inset_0().child(canvas(note, |_, _, _, _| {}).size_full())
}

/// The first child of the list of rows, so that it lies behind all of them.
pub fn thread() -> Div {
    let paint = |_: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let now = Instant::now();
        let is_still = cx.reduce_motion();
        let line = colors(cx).thread;
        let thread = cx.default_global::<Thread>();
        // Where the rows are became known before anything is painted.
        let stops = std::mem::take(&mut thread.stops);
        let open = stops.iter().find_map(|stop| stop.ring());
        thread.travel = open.as_ref().map(|(id, ring)| {
            let mut travel = Travel::to(thread.travel.take(), id.clone(), *ring, now);
            travel.shown = if is_still { *ring } else { travel.at(now) };
            travel
        });
        if thread.travel.as_ref().is_some_and(|travel| !is_still && travel.is_moving(now)) {
            window.request_animation_frame();
        }
        let ring = open.and(thread.travel.as_ref()).map(|travel| travel.shown);

        // The lines stop short of the dots and of the ring, so that nothing has to be painted over them:
        // a box in the colour of the shell would show where the page behind is not that colour.
        let ring_half = |ring: &Ring| ring.size / 2.0 + CLEAR;
        for strand in stops.chunk_by(|_, next| !next.is_start) {
            let (first, last) = (&strand[0], &strand[strand.len() - 1]);
            // A stop to the right of the line is a subchat: a branch bends to it.
            let is_branch = |stop: &Stop| stop.x > first.x + 1.0;
            let mut gaps: Vec<Gap> = strand
                .iter()
                .filter(|stop| !is_branch(stop))
                .map(|stop| (stop.y, stop.size / 2.0 + CLEAR))
                .collect();
            if let Some(ring) = ring.filter(|ring| (ring.x - first.x).abs() <= 1.0) {
                gaps.push((ring.y, ring_half(&ring)));
            }
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Where a branch ends: short of its dot, or of the ring around it.
            let end = |stop: &Stop| {
                let on_ring =
                    ring.filter(|ring| (ring.x - stop.x).abs() <= 1.0 && (ring.y - stop.y).abs() <= 1.0);
                stop.x - on_ring.map_or(0.0, |ring| ring_half(&ring)).max(stop.size / 2.0 + CLEAR)
            };
            // Into a branch the line turns, so it stops where the bend begins: a straight end there would
            // stand out of the curve as a corner.
            let bottom = |stop: &Stop| match is_branch(stop) {
                true => stop.y - bend(first.x, end(stop)),
                false => stop.y,
            };
            paint_line(first.x, first.y, bottom(last), &gaps, line, window);
            for stop in strand.iter().filter(|stop| is_branch(stop)) {
                paint_branch(first.x, end(stop), stop.y, line, window);
            }
            // The way to the open row has the colour of the ring.
            if let Some(ring) = ring.filter(|ring| (first.y..=last.y).contains(&ring.y)) {
                let branch = strand.iter().find(|stop| stop.open.is_some() && is_branch(stop));
                let to = branch.map_or(ring.y, |stop| ring.y.min(bottom(stop)));
                paint_line(first.x, first.y, to, &gaps, ring.color, window);
                if let Some(stop) = branch {
                    paint_branch(first.x, end(stop), stop.y, ring.color, window);
                }
            }
        }
        if let Some(ring) = ring {
            let x = ring.x;
            let around = square(x, ring.y, ring.size);
            let width = px(ring.width);
            let (inside, radius) = (transparent_black(), px(ring.radius));
            window.paint_quad(quad(around, radius, inside, width, ring.color, BorderStyle::Solid));
        }
    };
    div().absolute().child(canvas(|_, _, _| {}, paint))
}

/// What the line leaves out: the middle of a dot or of the ring, and half its height.
type Gap = (f32, f32);

/// The line from `top` down to `bottom`, broken where the `gaps`, from the top down, lie on it.
fn paint_line(x: f32, top: f32, bottom: f32, gaps: &[Gap], color: Hsla, window: &mut Window) {
    let mut from = top;
    for &(y, half) in gaps {
        if y - half > from {
            paint_segment(x, from, (y - half).min(bottom), color, window);
        }
        from = from.max(y + half);
        if from >= bottom {
            return;
        }
    }
    paint_segment(x, from, bottom, color, window);
}

fn paint_segment(x: f32, top: f32, bottom: f32, color: Hsla, window: &mut Window) {
    if bottom > top {
        let corner = point(px(x - LINE_WIDTH / 2.0), px(top));
        window.paint_quad(fill(Bounds::new(corner, size(px(LINE_WIDTH), px(bottom - top))), color));
    }
}

/// From the line at `x` down and around a bend to the right, to the stop at `to`. A stroked path with a quarter
/// circle, so the bend is as smooth as the dots: the corner of a bordered box drew it with steps.
fn paint_branch(x: f32, to: f32, y: f32, color: Hsla, window: &mut Window) {
    // A dot too close to the line to reach: nothing to draw, and a path back to the left would cross it.
    if to <= x {
        return;
    }
    let bend = bend(x, to);
    // How far the handles of a cubic curve reach for a quarter circle.
    const KAPPA: f32 = 0.552_284_8;
    let mut path = PathBuilder::stroke(px(LINE_WIDTH));
    path.move_to(point(px(x), px(y - bend)));
    path.cubic_bezier_to(
        point(px(x + bend), px(y)),
        point(px(x), px(y - bend + KAPPA * bend)),
        point(px(x + bend - KAPPA * bend), px(y)),
    );
    path.line_to(point(px(to), px(y)));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// How far above its stop a branch starts to bend away from the line at `x`.
fn bend(x: f32, to: f32) -> f32 {
    BEND.min(to - x).max(0.0)
}

fn square(x: f32, y: f32, side: f32) -> Bounds<Pixels> {
    Bounds::centered_at(point(px(x), px(y)), size(px(side), px(side)))
}

/// The same for all lists, because only one of them is on screen.
#[derive(Default)]
struct Thread {
    /// The places on the lines in the window, from the top down, until they are painted.
    stops: Vec<Stop>,
    travel: Option<Travel>,
}

impl Global for Thread {}

/// A tile or a dot on a line.
struct Stop {
    is_start: bool,
    x: f32,
    y: f32,
    size: f32,
    open: Option<Open>,
}

impl Stop {
    /// The ring around the open row: a thin circle around a dot of the same colour, and a rounded square
    /// around a tile.
    fn ring(&self) -> Option<(SharedString, Ring)> {
        let (id, color) = self.open.clone()?;
        let is_dot = self.size < 10.0;
        let (size, radius, width) = if is_dot { (13.0, 6.5, 1.5) } else { (self.size + 6.0, 9.0, 2.0) };
        Some((id, Ring { x: self.x, y: self.y, size, radius, width, color }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ring {
    x: f32,
    y: f32,
    size: f32,
    radius: f32,
    width: f32,
    color: Hsla,
}

impl Ring {
    /// From this ring at 0 to `end` at 1.
    fn mix(self, end: Self, t: f32) -> Self {
        let between = |start: f32, end: f32| start + (end - start) * t;
        Self {
            x: between(self.x, end.x),
            y: between(self.y, end.y),
            size: between(self.size, end.size),
            radius: between(self.radius, end.radius),
            width: between(self.width, end.width),
            color: mix(self.color, end.color, t),
        }
    }
}

/// The way of the ring to the open row.
#[derive(Debug, Clone)]
struct Travel {
    to: SharedString,
    /// How the ring was when it left. Its `y` is counted from the open row, so that the ring moves with
    /// the list when it scrolls.
    from: Ring,
    started: Instant,
    /// The ring at the open row.
    end: Ring,
    /// The ring as it was painted last.
    shown: Ring,
}

impl Travel {
    /// Goes on with the way to the same row, or starts the way to another one from where the ring is.
    /// The first ring grows at its row.
    fn to(last: Option<Self>, id: SharedString, end: Ring, now: Instant) -> Self {
        match last {
            Some(last) if last.to == id => Self { end, ..last },
            Some(last) => {
                let from = Ring { y: last.shown.y - end.y, ..last.shown };
                Self { to: id, from, started: now, end, shown: last.shown }
            }
            None => {
                let from = Ring { y: 0.0, size: 0.0, radius: 0.0, width: 0.0, ..end };
                Self { to: id, from, started: now, end, shown: end }
            }
        }
    }

    fn at(&self, now: Instant) -> Ring {
        if !self.is_moving(now) {
            return self.end;
        }
        let t = motion::ease((now - self.started).as_secs_f32() / motion::GENTLE.as_secs_f32());
        let from = Ring { y: self.end.y + self.from.y, ..self.from };
        from.mix(self.end, t)
    }

    fn is_moving(&self, now: Instant) -> bool {
        now - self.started < motion::GENTLE
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::black;

    use super::*;

    #[test]
    fn the_ring_slides_from_where_it_is() {
        let ring = |y| Ring { x: 0.0, y, size: 13.0, radius: 6.5, width: 1.5, color: black() };
        let start = Instant::now();
        let end = start + motion::GENTLE;
        let first = Travel::to(None, "a".into(), ring(100.0), start);
        assert_eq!((first.at(start).y, first.at(start).size), (100.0, 0.0), "it grows at its row");
        assert_eq!(first.at(end), ring(100.0));

        let next = Travel::to(Some(first), "b".into(), ring(300.0), end);
        assert_eq!(next.at(end).y, 100.0, "it starts at the row before");
        let halfway = end + motion::GENTLE / 2;
        let shown = next.at(halfway);
        assert!((100.0..300.0).contains(&shown.y));
        assert_eq!(next.at(end + motion::GENTLE), ring(300.0));

        // The list scrolls, and then another row is opened before the ring arrived.
        let scrolled = Travel::to(Some(next), "b".into(), ring(280.0), halfway);
        let moved = scrolled.at(halfway);
        assert!((moved.y - (shown.y - 20.0)).abs() < 0.01, "it moves with the list");
        let back = Travel::to(Some(Travel { shown: moved, ..scrolled }), "a".into(), ring(80.0), halfway);
        assert!((back.at(halfway).y - moved.y).abs() < 0.01, "it does not jump");
    }

    #[test]
    fn a_tile_gets_a_rounded_square() {
        let stop = |size| Stop { is_start: false, x: 0.0, y: 0.0, size, open: Some(("a".into(), black())) };
        let ring = |size| stop(size).ring().expect("it is open").1;
        assert_eq!((ring(8.0).size, ring(8.0).radius), (13.0, 6.5));
        assert_eq!((ring(20.0).size, ring(20.0).radius), (26.0, 9.0));
    }
}
