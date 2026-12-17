use gpui_kit::{
    AnimationExt, AnyView, App, Context, SharedString, Window, component::tooltip::Tooltip, div, prelude::*,
};

use crate::theme::motion;

/// A small text beside the mouse that fades in, for `.tooltip(ui::tooltip("Copy"))`.
pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        let card = Tooltip::new(text.clone()).build(window, cx);
        cx.new(|_| FadeIn(card)).into()
    }
}

struct FadeIn(AnyView);

impl Render for FadeIn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.0.clone()).with_animation("fade-in", motion::quick(), |card, t| card.opacity(t))
    }
}
