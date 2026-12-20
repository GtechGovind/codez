//! The Animations setting: Full moves, Minimal only fades, Off shows every change at once.

use std::{cell::Cell, rc::Rc};

use codez_app::{
    preferences::{Animations, Preferences, ThemeChoice},
    theme::{self, Colors, colors, motion},
};
use gpui_kit::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, div};

/// Something that opens, as a menu does.
struct Probe {
    is_open: bool,
    shown: Rc<Cell<Option<f32>>>,
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shown.set(motion::presence("probe", self.is_open, motion::GENTLE, window, cx));
        div()
    }
}

fn with(
    animations: Animations,
    cx: &mut TestAppContext,
) -> (gpui_kit::Entity<Probe>, Rc<Cell<Option<f32>>>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| theme::apply(&Preferences { animations, ..Preferences::default() }, cx));
    let shown = Rc::new(Cell::new(None));
    let probe = shown.clone();
    let (view, cx) = cx.add_window_view(move |_, _| Probe { is_open: false, shown: probe });
    cx.run_until_parked();
    (view, shown, cx)
}

fn open(view: &gpui_kit::Entity<Probe>, is_open: bool, cx: &mut VisualTestContext) {
    view.update(cx, |probe, cx| {
        probe.is_open = is_open;
        cx.notify();
    });
    cx.run_until_parked();
}

fn wait(time: std::time::Duration, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(time);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn full_is_as_designed(cx: &mut TestAppContext) {
    let (view, shown, cx) = with(Animations::Full, cx);
    assert_eq!(cx.update(|_, cx| (motion::level(cx), cx.reduce_motion())), (Animations::Full, false));
    open(&view, true, cx);
    wait(motion::QUICK, cx);
    assert!(shown.get().is_some_and(|t| t > 0.0 && t < 1.0), "still opening after a quick time");
    wait(motion::GENTLE, cx);
    assert_eq!(shown.get(), Some(1.0));
    assert_eq!(motion::moving(0.3), 0.3);
}

#[gpui_kit::test]
fn off_shows_every_change_at_once(cx: &mut TestAppContext) {
    let (view, shown, cx) = with(Animations::Off, cx);
    assert_eq!(cx.update(|_, cx| (motion::level(cx), cx.reduce_motion())), (Animations::Off, true));
    assert_eq!(cx.update(|_, cx| motion::theme_fade(cx)), std::time::Duration::ZERO);
    open(&view, true, cx);
    assert_eq!(shown.get(), Some(1.0));
    open(&view, false, cx);
    assert_eq!(shown.get(), None);
    assert_eq!(motion::moving(0.3), 1.0, "nothing moves");

    cx.update(|_, cx| {
        let dark = Preferences {
            animations: Animations::Off,
            theme: ThemeChoice::Dark,
            glass: false,
            ..Default::default()
        };
        theme::apply(&dark, cx);
        assert_eq!(*colors(cx), Colors::dark(), "no fade from light to dark");
    });
}

#[gpui_kit::test]
fn minimal_only_fades_and_quickly(cx: &mut TestAppContext) {
    let (view, shown, cx) = with(Animations::Minimal, cx);
    assert_eq!(cx.update(|_, cx| (motion::level(cx), cx.reduce_motion())), (Animations::Minimal, true));
    assert_eq!(cx.update(|_, cx| motion::theme_fade(cx)), motion::QUICK);
    assert_eq!(motion::moving(0.3), 1.0, "nothing moves, it only fades");
    open(&view, true, cx);
    wait(motion::QUICK / 2, cx);
    assert!(shown.get().is_some_and(|t| t > 0.0 && t < 1.0), "it fades in");
    wait(motion::QUICK, cx);
    assert_eq!(shown.get(), Some(1.0), "within the quick time, not the gentle one");
    open(&view, false, cx);
    wait(motion::QUICK / 2, cx);
    assert!(shown.get().is_some_and(|t| t > 0.0 && t < 1.0), "it fades out");
    wait(motion::QUICK, cx);
    assert_eq!(shown.get(), None);
}

#[gpui_kit::test]
fn the_system_reduce_motion_makes_full_minimal(cx: &mut TestAppContext) {
    let (_, _, cx) = with(Animations::Full, cx);
    cx.update(|_, cx| {
        cx.set_reduce_motion(true);
        assert_eq!(motion::level(cx), Animations::Minimal);
        theme::apply(&Preferences { animations: Animations::Off, ..Default::default() }, cx);
        assert_eq!(motion::level(cx), Animations::Off, "less than the system asks stays");
        theme::apply(&Preferences { animations: Animations::Full, ..Default::default() }, cx);
        assert_eq!(motion::level(cx), Animations::Full, "Full again follows the system");
    });
}
