use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, Bounds, DragMoveEvent, EmptyView, IntoElement, MouseButton, Pixels, SharedString, Window, canvas,
    div, prelude::*, px, relative, white,
};

use crate::theme::{
    colors, motion,
    tokens::{hex, ring, shadow},
};

const KNOB: f32 = 20.0;

/// The mouse holds the knob.
struct Knob;

type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A track with a few places for its knob. `step` is from 0 to `last`. A click or a drag anywhere on it
/// selects the nearest place, and the knob glides there. A window with more than one slider gives each
/// its own [`StepSlider::id`].
pub fn step_slider(
    step: usize,
    last: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    _: &App,
) -> StepSlider {
    StepSlider { id: "slider".into(), step, last, on_select: Rc::new(on_select) }
}

#[derive(IntoElement)]
pub struct StepSlider {
    id: SharedString,
    step: usize,
    last: usize,
    on_select: OnSelect,
}

impl StepSlider {
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }
}

impl RenderOnce for StepSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, step, last, on_select } = self;
        // With one place only, the knob stays at the start.
        let place = |step: usize| if last == 0 { 0.0 } else { step as f32 / last as f32 };
        let knob_id = SharedString::from(format!("{id}-knob"));
        let knob_at = relative(motion::glide(knob_id.clone(), place(step), motion::QUICK, window, cx));
        let colors = colors(cx);
        let drawn_at = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let bounds = drawn_at.clone();
        let measure =
            canvas(move |bounds, _, _| drawn_at.set(bounds), |_, _, _, _| {}).absolute().size_full();
        let select = Rc::new(move |x: Pixels, window: &mut Window, cx: &mut App| {
            let bounds = bounds.get();
            let share = (x - bounds.left()) / bounds.size.width.max(px(1.0));
            let nearest = (share.clamp(0.0, 1.0) * last as f32).round() as usize;
            if nearest != step {
                on_select(nearest, window, cx);
            }
        });
        let track = || div().absolute().left_0().top(px(9.0)).h(px(4.0)).rounded(px(2.0));
        let dots = (1..=last).map(|step| {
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
            .shadow(vec![low()])
            .group_hover(id.clone(), move |knob| knob.shadow(hovered))
            .group_active(id.clone(), move |knob| knob.shadow(pressed));
        let (pressed, moved) = (select.clone(), select);
        div()
            .id(id.clone())
            .group(id)
            .relative()
            .flex_1()
            .h(px(22.0))
            .ml(px(8.0))
            .mr(px(10.0))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |event, window, cx| pressed(event.position.x, window, cx))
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
