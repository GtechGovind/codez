use gpui_kit::{AnimationExt, AnyElement, App, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};

use super::{IconName, icon};
use crate::theme::{TextStyles, colors, motion, radius, tokens::shadow};

/// A short message at the bottom of the window, with at most one button. It slides up and fades in.
pub fn toast(
    id: usize,
    text: SharedString,
    is_success: bool,
    button: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    let colors = colors(cx);
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(16.0))
        .py(px(6.0))
        .min_h(px(40.0))
        // A long error gets more lines. With one line, this is a pill.
        .max_w(px(560.0))
        .rounded(px(20.0))
        .bg(colors.ink)
        .text_color(colors.on_ink)
        .text_ui()
        .shadow(vec![shadow(0.2, 8.0, 24.0)])
        .when(is_success, |toast| toast.child(icon(IconName::Check, 14.0, colors.done)))
        .child(div().min_w_0().child(text))
        .children(button)
        .with_animation(("toast", id), motion::gentle(), |toast, t| {
            toast.opacity(t).top(px(16.0 * (1.0 - t)))
        })
}

/// The button of a toast.
pub fn toast_button(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    let text = colors(cx).on_ink;
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .h(px(28.0))
        .px(px(12.0))
        .mr(px(-8.0))
        .rounded(radius::PILL)
        .bg(text.opacity(0.16))
        .text_caption()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |button| button.bg(text.opacity(0.26)))
        .child(label)
}
