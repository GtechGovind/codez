//! Motion, as on the Motion board (design/03-Motion.png): four durations and two curves.
//!
//! [`presence`] is for what opens and closes, [`glide`] for a value that changes, and [`glide_color`] for
//! a colour. Call them in every render, also while nothing changes, because they remember the last value.
//!
//! When animations are off in Windows or motion is reduced in macOS, GPUI shows the end of every
//! animation at once, so no code has to check it.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, App, Hsla, InteractiveElement, ParentElement, Styled, Window,
    base::motion::{Interpolate, Presence, Transition, TransitionId, transition},
    div, px,
};

use super::mix;

/// Hover, press, switches. Also menus that close.
pub const QUICK: Duration = Duration::from_millis(120);
/// Menus, popovers, Send turning into Stop, and the check after a command.
pub const STANDARD: Duration = Duration::from_millis(200);
/// Output pane, sheets, toasts, new rows, context ring, the ring in the sidebar.
pub const GENTLE: Duration = Duration::from_millis(320);
/// Only the Done pill and its check.
pub const PAYOFF: Duration = Duration::from_millis(360);

// Loops, for things you wait for.
pub const SHIMMER: Duration = Duration::from_millis(1600);
pub const BREATHE: Duration = Duration::from_millis(1800);
pub const SKELETON: Duration = Duration::from_millis(1400);
pub const SPIN: Duration = Duration::from_millis(900);

/// The curve of everything but the payoff.
pub const EASE: [f32; 4] = [0.2, 0.0, 0.0, 1.0];
/// Goes a little too far, then settles.
pub const SPRING: [f32; 4] = [0.34, 1.56, 0.64, 1.0];

pub fn ease(t: f32) -> f32 {
    cubic_bezier(EASE, t)
}

pub fn spring(t: f32) -> f32 {
    cubic_bezier(SPRING, t)
}

pub fn quick() -> Animation {
    Animation::new(QUICK).with_easing(ease)
}

pub fn standard() -> Animation {
    Animation::new(STANDARD).with_easing(ease)
}

pub fn gentle() -> Animation {
    Animation::new(GENTLE).with_easing(ease)
}

pub fn payoff() -> Animation {
    Animation::new(PAYOFF).with_easing(spring)
}

/// How far something is open, from 0 to 1. `None` when it is closed and may be left out.
/// It opens in `time`, and closes faster, because then the user is done with it.
pub fn presence(
    id: impl Into<TransitionId>,
    is_open: bool,
    time: Duration,
    window: &mut Window,
    cx: &mut App,
) -> Option<f32> {
    let time = if is_open { time } else { QUICK.max(time / 2) };
    let shown = Presence::new(id, is_open).transition(Transition::new(time).ease(ease)).sample(window, cx);
    shown.should_render().then_some(shown.progress)
}

/// Fades an element in while it comes up a little. `t` goes from 0 to 1.
pub fn rise<E: Styled>(element: E, t: f32) -> E {
    element.relative().opacity(t).top(px(4.0 * (1.0 - t)))
}

/// The card of a menu or a dialog: it rises while it opens and fades while it closes. While it closes,
/// nothing in it can be clicked.
pub fn surface<E: Styled + ParentElement>(card: E, is_open: bool, t: f32) -> E {
    let card = rise(card, t);
    if is_open { card } else { card.child(div().absolute().inset_0().occlude()) }
}

/// Moves a value to where it should be now. The first value is taken at once.
pub fn glide(id: impl Into<TransitionId>, to: f32, time: Duration, window: &mut Window, cx: &mut App) -> f32 {
    transition(id, to, Transition::new(time).ease(ease), window, cx)
}

/// How much of `time` has passed since `start`, from 0 to 1, for a row of a virtual list: it forgets what
/// the helpers above remember when it scrolls away, so it keeps the `Instant` itself. Give it to [`ease`].
pub fn passed(start: Instant, time: Duration, window: &Window, cx: &App) -> f32 {
    let passed = start.elapsed().as_secs_f32() / time.as_secs_f32();
    if passed >= 1.0 || cx.reduce_motion() {
        return 1.0;
    }
    window.request_animation_frame();
    passed
}

/// [`glide`] for a colour.
pub fn glide_color(
    id: impl Into<TransitionId>,
    to: Hsla,
    time: Duration,
    window: &mut Window,
    cx: &mut App,
) -> Hsla {
    transition(id, Mixed(to), Transition::new(time).ease(ease), window, cx).0
}

#[derive(Clone, PartialEq)]
struct Mixed(Hsla);

impl Interpolate for Mixed {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        Self(mix(self.0, target.0, progress))
    }
}

/// CSS `cubic-bezier(x1, y1, x2, y2)`: the height of the curve at time `t`.
fn cubic_bezier([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    let point = |a: f32, b: f32, s: f32| {
        let rest = 1.0 - s;
        3.0 * rest * rest * s * a + 3.0 * rest * s * s * b + s * s * s
    };
    // x only grows, so halving finds the place where x is t.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if point(x1, x2, middle) < t { low = middle } else { high = middle }
    }
    if t >= 1.0 { 1.0 } else { point(y1, y2, low) }
}
