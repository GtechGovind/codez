use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, Bounds, DragMoveEvent, EmptyView, FocusHandle, IntoElement, KeyDownEvent, MouseButton, Pixels,
    SharedString, Window, canvas, div, prelude::*, px, relative, white,
};

use crate::theme::{
    colors, motion,
    tokens::{hex, ring, shadow},
};

const KNOB: f32 = 20.0;
/// With more places than this, the dots on the track would crowd it, so there are none.
const MOST_DOTS: usize = 10;

/// The mouse holds the knob.
struct Knob;

type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnRelease = Rc<dyn Fn(&mut Window, &mut App)>;

/// A track with a few places for its knob. `step` is from 0 to `last`. A click or a drag anywhere on it
/// selects the nearest place, and the knob glides there. A window with more than one slider gives each
/// its own [`StepSlider::id`]. With [`StepSlider::focus`] the arrow keys move it too.
pub fn step_slider(
    step: usize,
    last: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    _: &App,
) -> StepSlider {
    StepSlider {
        id: "slider".into(),
        step,
        last,
        on_select: Rc::new(on_select),
        on_release: None,
        focus: None,
    }
}

#[derive(IntoElement)]
pub struct StepSlider {
    id: SharedString,
    step: usize,
    last: usize,
    on_select: OnSelect,
    on_release: Option<OnRelease>,
    focus: Option<FocusHandle>,
}

impl StepSlider {
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }

    /// Called when the mouse lets the knob go, and after a key moved it: the place to save the value.
    pub fn on_release(mut self, on_release: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_release = Some(Rc::new(on_release));
        self
    }

    /// Left and right, Home and End move the knob while it has this focus.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }
}

impl RenderOnce for StepSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, step, last, on_select, on_release, focus } = self;
        // With one place only, the knob stays at the start.
        let place = |step: usize| if last == 0 { 0.0 } else { step as f32 / last as f32 };
        let knob_id = SharedString::from(format!("{id}-knob"));
        let knob_at = relative(motion::glide(knob_id.clone(), place(step), motion::QUICK, window, cx));
        let drawn_at = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let bounds = drawn_at.clone();
        let measure =
            canvas(move |bounds, _, _| drawn_at.set(bounds), |_, _, _, _| {}).absolute().size_full();
        // The mouse went down on it, so that its release is the end of a drag.
        let is_held = window.use_keyed_state(SharedString::from(format!("{id}-held")), cx, |_, _| false);
        let colors = colors(cx).clone();
        let is_focused = focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let on_key = on_select.clone();
        let select = Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
            let bounds = bounds.get();
            let share = (x - bounds.left()) / bounds.size.width.max(px(1.0));
            let nearest = (share.clamp(0.0, 1.0) * last as f32).round() as usize;
            if nearest != step {
                on_select(nearest, window, cx);
            }
        });
        let track = || div().absolute().left_0().top(px(9.0)).h(px(4.0)).rounded(px(2.0));
        let dots = (1..=last).filter(|_| last <= MOST_DOTS).map(|step| {
            let dot = div().absolute().top(px(9.0)).left(relative(place(step))).ml(px(-2.0)).size(px(4.0));
            dot.rounded_full().bg(colors.quiet.opacity(0.55))
        });
        let low = || shadow(0.18, 2.0, 5.0);
        let held = |width: f32| vec![low(), ring(colors.ink.opacity(0.08), width)];
        let (hovered, pressed) = (held(3.0), held(6.0));
        let knob = div()
            .id(knob_id)
            .absolute()
            .top(px(1.0))
            .left(knob_at)
            .ml(px(-KNOB / 2.0))
            .size(px(KNOB))
            .rounded_full()
            .border_1()
            .border_color(hex(0x000000).opacity(0.12))
            .bg(white())
            .shadow(match is_focused {
                true => vec![low(), ring(colors.accent.opacity(0.5), 3.0)],
                false => vec![low()],
            })
            .group_hover(id.clone(), move |knob| knob.shadow(hovered))
            .group_active(id.clone(), move |knob| knob.shadow(pressed));
        let (pressed, moved) = (select.clone(), select);
        let (press, release) = (is_held.clone(), is_held);
        let released = on_release.clone();
        let let_go = move |window: &mut Window, cx: &mut App| {
            if *release.read(cx) {
                release.update(cx, |held, _| *held = false);
                if let Some(on_release) = &released {
                    on_release(window, cx);
                }
            }
        };
        let let_go = Rc::new(let_go);
        let (up, up_out) = (let_go.clone(), let_go);
        let focused = focus.clone();
        let on_key_down = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            let next = match event.keystroke.key.as_str() {
                "left" | "down" => step.saturating_sub(1),
                "right" | "up" => (step + 1).min(last),
                "home" => 0,
                "end" => last,
                _ => return,
            };
            cx.stop_propagation();
            if next != step {
                on_key(next, window, cx);
                if let Some(on_release) = &on_release {
                    on_release(window, cx);
                }
            }
        };
        div()
            .id(id.clone())
            .group(id)
            .relative()
            .flex_1()
            .h(px(22.0))
            .ml(px(8.0))
            .mr(px(10.0))
            .cursor_pointer()
            .when_some(focus, |slider, focus| slider.track_focus(&focus).on_key_down(on_key_down))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                if let Some(focus) = &focused {
                    window.focus(focus, cx);
                }
                press.update(cx, |held, _| *held = true);
                pressed(event.position.x, window, cx)
            })
            .on_mouse_up(MouseButton::Left, move |_, window, cx| up(window, cx))
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| up_out(window, cx))
            .on_drag(Knob, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_drag_move(move |drag: &DragMoveEvent<Knob>, window, cx| {
                moved(drag.event.position.x, window, cx)
            })
            .child(measure)
            .child(track().right_0().bg(colors.line))
            .children(dots)
            .child(track().w(knob_at).bg(colors.ink))
            .child(knob)
    }
}
