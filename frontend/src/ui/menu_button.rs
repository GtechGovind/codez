use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    App, Bounds, Div, ElementId, Hsla, Pixels, Point, Stateful, Window, canvas, point, prelude::*, px,
};

use super::{IconName, icon, icon_button};

/// The … button. `on_open` gets the place right below it, for the menu.
pub fn menu_button(
    id: impl Into<ElementId>,
    color: Hsla,
    cx: &App,
    on_open: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let drawn_at = Rc::new(Cell::new(Bounds::default()));
    let bounds = drawn_at.clone();
    let measure = canvas(move |bounds, _, _| drawn_at.set(bounds), |_, _, _, _| {}).absolute().size_full();
    icon_button(id, icon(IconName::Ellipsis, 16.0, color), cx).relative().child(measure).on_click(
        move |_, window, cx| {
            // The button can be in a row that does something else.
            cx.stop_propagation();
            on_open(bounds.get().bottom_left() + point(px(0.0), px(4.0)), window, cx);
        },
    )
}
