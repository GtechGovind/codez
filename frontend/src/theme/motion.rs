//! Motion, as on the Motion board of the canvas: four durations and two curves.
//!
//! [`presence`] is for what opens and closes, [`glide`] for a value that changes, and [`glide_color`] for
//! a colour. Call them in every render, also while nothing changes, because they remember the last value.
//!
//! How much moves is the [`Animations`] setting, and [`level`] tells it. Below Full, GPUI's own reduced
//! motion flag (`cx.reduce_motion()`) is set, so that GPUI, GPUI Kit and every `with_animation` show the
//! end of an animation at once: no code has to check it. At Minimal the helpers here still fade, in
//! [`QUICK`] at most, and nothing moves. The system's Reduce motion (macOS), Animation effects (Windows)
//! or reduced-motion portal setting (Linux), which GPUI Kit reads into the same flag, makes Full act as
//! Minimal.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use gpui_kit::{
    Animation, AnimationExt, App, ElementId, Global, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Styled, Window,
    base::{
        ReduceMotionPreference,
        motion::{Interpolate, Presence, ReducedMotion, Transition, TransitionId, transition},
        set_reduce_motion_preference,
    },
    div, px,
};

use super::mix;
pub use crate::preferences::Animations;

/// The user's choice, and GPUI's flag as it was before the app first set it: the system's choice.
struct Chosen {
    animations: Animations,
    system: bool,
}

impl Global for Chosen {}

thread_local! {
    /// [`level`], for what has no `App` at hand. Everything that draws runs on one thread.
    static LEVEL: Cell<Animations> = const { Cell::new(Animations::Full) };
}

/// Shows the user's choice from now on. Off and Minimal set GPUI's reduced motion flag; Full gives it back
/// to the system.
pub fn set_animations(animations: Animations, cx: &mut App) {
    let system = cx.try_global::<Chosen>().map_or_else(|| cx.reduce_motion(), |chosen| chosen.system);
    cx.set_global(Chosen { animations, system });
    match animations {
        Animations::Full => {
            // What the system said last wins; where it never said, the flag as it was at the start.
            cx.set_reduce_motion(system);
            set_reduce_motion_preference(ReduceMotionPreference::System, cx);
        }
        Animations::Minimal | Animations::Off => {
            set_reduce_motion_preference(ReduceMotionPreference::Reduce, cx)
        }
    }
    LEVEL.set(level(cx));
    cx.refresh_windows();
}

/// How much moves now: the user's choice, at most Minimal while the system reduces motion.
pub fn level(cx: &App) -> Animations {
    let chosen = cx.try_global::<Chosen>().map_or(Animations::Full, |chosen| chosen.animations);
    let level = if cx.reduce_motion() { chosen.min(Animations::Minimal) } else { chosen };
    LEVEL.set(level);
    level
}

/// `t` for what moves: only at Full does it go from 0 to 1, below it is at its place at once.
pub fn moving(t: f32) -> f32 {
    if LEVEL.get() == Animations::Full { t } else { 1.0 }
}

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
    if level(cx) == Animations::Minimal {
        return fading(id.into(), is_open, window, cx);
    }
    let shown = Presence::new(id, is_open).transition(Transition::new(time).ease(ease)).sample(window, cx);
    shown.should_render().then_some(shown.progress)
}

/// Where it opens and closes, at Minimal: a fade in [`QUICK`]. A new one fades in.
struct Fade {
    is_open: bool,
    from: f32,
    started: Instant,
}

fn fading(id: TransitionId, is_open: bool, window: &mut Window, cx: &mut App) -> Option<f32> {
    let now = cx.background_executor().now();
    let id = ElementId::NamedChild(ElementId::from(id).into(), "fade".into());
    let state = window.use_keyed_state(id, cx, |_, _| Fade { is_open, from: 0.0, started: now });
    let fade = state.read(cx);
    let target = |is_open: bool| if is_open { 1.0 } else { 0.0 };
    let passed = |fade: &Fade| (now - fade.started).as_secs_f32() / QUICK.as_secs_f32();
    let at = |fade: &Fade| {
        let from = fade.from;
        from + (target(fade.is_open) - from) * ease(passed(fade).min(1.0))
    };
    if fade.is_open != is_open {
        let from = at(fade);
        state.update(cx, |fade, _| *fade = Fade { is_open, from, started: now });
    }
    let fade = state.read(cx);
    let shown = at(fade);
    if passed(fade) < 1.0 {
        window.request_animation_frame();
    }
    (is_open || shown > 0.0).then_some(shown)
}

/// Fades an element in while it comes up a little. `t` goes from 0 to 1. Below Full it only fades.
pub fn rise<E: Styled>(element: E, t: f32) -> E {
    element.relative().opacity(t).top(px(4.0 * (1.0 - moving(t))))
}

/// Fades `element` in when it is first drawn, and again when `id` changes: in `time` at Full, in
/// [`QUICK`] at most at Minimal, and not at all when animations are off.
pub fn fade_in<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
    time: Duration,
) -> FadeIn<E> {
    FadeIn { element, id: id.into(), time }
}

#[derive(IntoElement)]
pub struct FadeIn<E: IntoElement + Styled + 'static> {
    element: E,
    id: ElementId,
    time: Duration,
}

impl<E: IntoElement + Styled + 'static> RenderOnce for FadeIn<E> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { element, id, time } = self;
        match level(cx) {
            Animations::Full => {
                let animation = Animation::new(time).with_easing(ease);
                element.with_animation(id, animation, |element, t| element.opacity(t)).into_any_element()
            }
            Animations::Minimal => {
                let started = cx.background_executor().now();
                let started = *window.use_keyed_state(id, cx, |_, _| started).read(cx);
                let passed = (cx.background_executor().now() - started).as_secs_f32();
                let t = passed / time.min(QUICK).as_secs_f32();
                if t < 1.0 {
                    window.request_animation_frame();
                }
                element.opacity(ease(t.min(1.0))).into_any_element()
            }
            Animations::Off => element.into_any_element(),
        }
    }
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
    let policy = match level(cx) {
        Animations::Full => Transition::new(time),
        // A colour that changes is a fade.
        Animations::Minimal => Transition::new(time.min(QUICK)).reduced_motion(ReducedMotion::Continue),
        Animations::Off => Transition::new(Duration::ZERO),
    };
    transition(id, Mixed(to), policy.ease(ease), window, cx).0
}

/// How long the theme takes from light to dark: no time when animations are off.
pub fn theme_fade(cx: &App) -> Duration {
    match level(cx) {
        Animations::Full => STANDARD,
        Animations::Minimal => QUICK,
        Animations::Off => Duration::ZERO,
    }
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
