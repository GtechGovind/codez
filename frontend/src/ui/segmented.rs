use std::rc::Rc;

use gpui_kit::{App, ElementId, FontWeight, MouseButton, SharedString, Window, div, prelude::*, px};

use super::take_press;
use crate::theme::{
    colors,
    tokens::{scaled, small_shadow},
};

/// A few choices side by side, one of them selected.
pub fn segmented(
    id: impl Into<ElementId>,
    labels: Vec<SharedString>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let colors = colors(cx);
    let on_select = Rc::new(on_select);
    let parts = labels.into_iter().enumerate().map(|(index, label)| {
        let on_select = on_select.clone();
        let part = div()
            .id(index)
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .h(px(28.0))
            .px(px(14.0))
            .rounded(px(7.0))
            .text_size(scaled(13.0))
            .whitespace_nowrap()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, take_press)
            .on_click(move |_, window, cx| on_select(index, window, cx))
            .child(label);
        match index == selected {
            true => part
                .bg(colors.raised)
                .shadow(small_shadow())
                .text_color(colors.ink)
                .font_weight(FontWeight::MEDIUM),
            false => part.text_color(colors.secondary),
        }
    });
    div().id(id).flex().flex_none().p(px(2.0)).rounded(px(9.0)).bg(colors.fill).children(parts)
}
