use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    App, Bounds, ElementId, FontWeight, Hsla, IntoElement, MouseButton, Pixels, SharedString, Window, canvas,
    div, fill, prelude::*, px,
};

use super::take_press;
use crate::theme::{
    colors, mix, motion,
    tokens::{scaled, small_shadow},
};

const CORNER: f32 = 7.0;

type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A few choices side by side. A raised part lies behind the selected one, and slides to the next.
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    labels: Vec<SharedString>,
    selected: usize,
    on_select: OnSelect,
    colors: SegmentColors,
    has_own_widths: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SegmentColors {
    pub track: Hsla,
    pub raised: Hsla,
    /// The label of the selected part, and of one below the mouse.
    pub text: Hsla,
    pub quiet: Hsla,
}

/// A few choices side by side, one of them selected.
pub fn segmented(
    id: impl Into<ElementId>,
    labels: Vec<SharedString>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Segmented {
    let colors = colors(cx);
    let colors = SegmentColors {
        track: colors.fill,
        raised: colors.raised,
        text: colors.ink,
        quiet: colors.secondary,
    };
    let on_select = Rc::new(on_select);
    Segmented { id: id.into(), labels, selected, on_select, colors, has_own_widths: false }
}

impl Segmented {
    /// For a place that does not have the colours of the theme.
    pub fn colors(mut self, colors: SegmentColors) -> Self {
        self.colors = colors;
        self
    }

    /// Each part is as wide as its label, instead of all the same.
    pub fn own_widths(mut self) -> Self {
        self.has_own_widths = true;
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let place = (self.id.clone(), "place");
        let place = motion::glide(place, self.selected as f32, motion::STANDARD, window, cx);
        let SegmentColors { track, raised, text, quiet } = self.colors;
        let pressed = mix(track, quiet, 0.16);
        // Where the parts are becomes known before anything is painted.
        let drawn_at = Rc::new(RefCell::new(vec![Bounds::default(); self.labels.len()]));
        let parts = self.labels.into_iter().enumerate().map(|(index, label)| {
            let (on_select, drawn_at) = (self.on_select.clone(), drawn_at.clone());
            let note = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
                drawn_at.borrow_mut()[index] = bounds;
            };
            let is_selected = index == self.selected;
            div()
                .id(index)
                .relative()
                .flex()
                .when(!self.has_own_widths, |part| part.flex_1())
                .items_center()
                .justify_center()
                .h(px(28.0))
                .px(px(14.0))
                .rounded(px(CORNER))
                .text_size(scaled(13.0))
                // The label gets its colour while the raised part comes to it.
                .text_color(mix(text, quiet, (place - index as f32).abs().min(1.0)))
                .whitespace_nowrap()
                .cursor_pointer()
                .map(|part| match is_selected {
                    true => part.font_weight(FontWeight::MEDIUM),
                    false => part
                        .hover(move |part| part.text_color(text))
                        .active(move |part| part.text_color(text).bg(pressed)),
                })
                .on_mouse_down(MouseButton::Left, take_press)
                .on_click(move |_, window, cx| on_select(index, window, cx))
                .child(canvas(note, |_, _, _, _| {}).absolute().inset_0())
                .child(label)
        });
        let parts: Vec<_> = parts.collect();
        let paint = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let Some(bounds) = place_between(&drawn_at.borrow(), place) else { return };
            window.paint_drop_shadows(bounds, px(CORNER).into(), &small_shadow());
            window.paint_quad(fill(bounds, raised).corner_radii(px(CORNER)));
        };
        div()
            .id(self.id)
            .relative()
            .flex()
            .flex_none()
            .p(px(2.0))
            .rounded(px(9.0))
            .bg(track)
            .child(canvas(|_, _, _| {}, paint).absolute().inset_0())
            .children(parts)
    }
}

/// The box at `place`: 1.5 is halfway from the second part to the third.
fn place_between(parts: &[Bounds<Pixels>], place: f32) -> Option<Bounds<Pixels>> {
    let before = parts.get(place.floor() as usize)?;
    let after = parts.get(place.ceil() as usize)?;
    let between = |before: Pixels, after: Pixels| before + (after - before) * place.fract();
    let mut bounds = *before;
    bounds.origin.x = between(before.origin.x, after.origin.x);
    bounds.size.width = between(before.size.width, after.size.width);
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, size};

    use super::*;

    #[test]
    fn the_raised_part_goes_from_one_part_to_the_next() {
        let part = |x: f32, width: f32| Bounds::new(point(px(x), px(2.0)), size(px(width), px(28.0)));
        let parts = [part(2.0, 80.0), part(82.0, 60.0)];
        assert_eq!(place_between(&parts, 0.0), Some(parts[0]));
        assert_eq!(place_between(&parts, 1.0), Some(parts[1]));
        assert_eq!(place_between(&parts, 0.5), Some(part(42.0, 70.0)));
        assert_eq!(place_between(&[], 0.0), None);
    }
}
