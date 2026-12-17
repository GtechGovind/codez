//! Step 1: what Codez is.

use gpui_kit::{App, BoxShadow, Context, Div, FontWeight, div, point, prelude::*, px};

use super::{Onboarding, Step, next_button};
use crate::{
    theme::{TextStyles, colors, tokens::scaled},
    ui::{self, IconName},
};

const LOGO_SIZE: f32 = 72.0;
const PROMISE: &str = "Give it a task. It works in your folder, runs the commands itself, and shows you \
                       exactly what it did.";

impl Onboarding {
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> Div {
        let get_started =
            next_button("get-started", "Get started", cx).h(px(46.0)).cursor_pointer().on_click(
                cx.listener(|onboarding, _, window, cx| onboarding.show(Step::ConnectModel, window, cx)),
            );
        let name = div()
            .mt(px(26.0))
            .text_size(scaled(36.0))
            .line_height(scaled(44.0))
            .font_weight(FontWeight::BOLD)
            .child("Meet Codez");
        let promise =
            div().mt(px(8.0)).text_size(scaled(16.0)).line_height(scaled(25.0)).text_center().child(PROMISE);
        div()
            .flex()
            .flex_col()
            .child(div().flex().flex_col().items_center().child(logo(cx)).child(name).child(promise))
            .child(reasons(cx))
            .child(get_started)
    }
}

/// The logo with a glow in its own colour.
fn logo(cx: &App) -> Div {
    let glow = BoxShadow {
        color: colors(cx).ember.opacity(0.3),
        offset: point(px(0.0), px(10.0)),
        blur_radius: px(30.0),
        spread_radius: px(0.0),
        inset: false,
    };
    div().rounded(px(LOGO_SIZE * 0.28)).shadow(vec![glow]).child(ui::logo(px(LOGO_SIZE), cx))
}

fn reasons(cx: &App) -> Div {
    let reasons = [
        (
            IconName::Zap,
            "No waiting for approvals",
            "Commands run straight away. Press Esc or Stop whenever you like.",
        ),
        (
            IconName::CirclePlus,
            "Any model you like",
            "Claude, GPT, Gemini, or a free local model with Ollama.",
        ),
        (
            IconName::Activity,
            "Nothing hidden",
            "Every command, its output, the tokens used and the cost, always on screen.",
        ),
    ];
    let reasons = reasons.map(|(icon, title, text)| reason(icon, title, text, cx));
    div().flex().flex_col().gap(px(16.0)).mt(px(36.0)).mb(px(34.0)).children(reasons)
}

fn reason(icon: IconName, title: &'static str, text: &'static str, cx: &App) -> Div {
    let colors = colors(cx);
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.0))
        .rounded(px(10.0))
        .bg(colors.fill)
        .child(ui::icon(icon, 18.0, colors.ink));
    let words = div()
        .flex_1()
        .min_w_0()
        .child(div().text_size(scaled(14.5)).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_ui().line_height(scaled(21.5)).text_color(colors.secondary).child(text));
    div().flex().gap(px(14.0)).child(tile).child(words)
}
