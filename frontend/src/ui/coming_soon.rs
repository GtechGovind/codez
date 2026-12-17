use gpui_kit::{Div, ElementId, Stateful, component::tooltip::Tooltip, div, prelude::*};

/// Wraps a control the backend cannot serve yet: dimmed, not clickable, with a tooltip. When the
/// backend can, remove the wrapper.
pub fn coming_soon(id: impl Into<ElementId>, control: impl IntoElement) -> Stateful<Div> {
    // In front of the control, so that the mouse never reaches it.
    let cover = div()
        .id("cover")
        .absolute()
        .inset_0()
        .block_mouse_except_scroll()
        .cursor_not_allowed()
        .tooltip(|window, cx| Tooltip::new("Coming soon").build(window, cx));
    div().id(id).relative().child(div().opacity(0.55).child(control)).child(cover)
}
