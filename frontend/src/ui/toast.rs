use gpui_kit::{AnimationExt, App, SharedString, div, prelude::*, px};

use super::{IconName, icon};
use crate::theme::{TextStyles, colors, motion, tokens::high_shadow};

/// A short message at the bottom of the window. It slides up and fades in.
pub fn toast(id: usize, text: SharedString, is_success: bool, cx: &App) -> impl IntoElement {
    let colors = colors(cx);
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(9.0))
        .min_h(px(40.0))
        // A long error gets more lines. With one line, this is a pill.
        .max_w(px(560.0))
        .rounded(px(20.0))
        .bg(colors.ink)
        .text_color(colors.on_ink)
        .text_ui()
        .shadow(high_shadow())
        .when(is_success, |toast| toast.child(icon(IconName::Check, 14.0, colors.done)))
        .child(div().min_w_0().child(text))
        .with_animation(("toast", id), motion::gentle(), |toast, t| {
            toast.opacity(t).top(px(16.0 * (1.0 - t)))
        })
}
