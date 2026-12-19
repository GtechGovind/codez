//! Story F2: get started in three steps.

mod connect_model;
mod pick_folder;
pub mod state;
mod welcome;

use gpui_kit::{
    AnimationExt, App, Context, Div, Entity, FontWeight, SharedString, Stateful, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use crate::{
    app::AppState,
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui,
};
use state::{OnboardingState, Step};

pub struct Onboarding {
    app: Entity<AppState>,
    state: OnboardingState,
    key: Entity<InputState>,
    /// What the key field shows when it is empty.
    key_placeholder: &'static str,
}

impl Onboarding {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Paste your key"));
        cx.subscribe_in(&key, window, |onboarding, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => onboarding.connect(window, cx),
            InputEvent::Change => {
                onboarding.state.error = None;
                cx.notify();
            }
            _ => {}
        })
        .detach();
        let state = OnboardingState::new(app.read(cx).folder());
        Self { app, state, key, key_placeholder: "Paste your key" }
    }

    fn show(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.state.show(step);
        if step == Step::ConnectModel {
            self.key.update(cx, |key, cx| key.focus(window, cx));
        }
        cx.notify();
    }

    /// The end of steps 2 and 3: the way back on the left, the way on on the right.
    fn footer(&self, back: Step, next: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let ink = colors(cx).ink;
        let back_button = div()
            .id("back")
            .py(px(8.0))
            .text_ui()
            .text_color(colors(cx).secondary)
            .cursor_pointer()
            .hover(move |back| back.text_color(ink))
            .active(move |back| back.text_color(ink.opacity(0.6)))
            .on_click(cx.listener(move |onboarding, _, window, cx| onboarding.show(back, window, cx)))
            .child("Back");
        div().flex().items_center().justify_between().mt(px(28.0)).child(back_button).child(next)
    }
}

/// The dark button that leads to the next step. It is larger than the buttons in the app. If something is
/// missing, it is not ready and looks pale.
fn next_button(id: &'static str, label: &'static str, is_ready: bool, cx: &App) -> Stateful<Div> {
    let ink = colors(cx).ink;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(44.0))
        .px(px(26.0))
        .rounded(radius::PILL)
        .bg(ink)
        .text_color(colors(cx).on_ink)
        .text_size(scaled(15.0))
        .font_weight(FontWeight::MEDIUM)
        .map(|button| match is_ready {
            true => button
                .cursor_pointer()
                .hover(move |button| button.bg(ink.opacity(0.88)))
                .active(move |button| button.bg(ink.opacity(0.76))),
            false => button.opacity(0.45),
        })
        .child(label)
}

/// The top of steps 2 and 3.
fn heading(step: &'static str, title: &'static str, text: &'static str, cx: &App) -> Div {
    let title = div().mt(px(8.0)).child(ui::title(title, 30.0, FontWeight::BOLD, -0.015));
    div()
        .child(
            div().text_caption().font_weight(FontWeight::MEDIUM).text_color(colors(cx).secondary).child(step),
        )
        .child(title)
        .child(
            div()
                .mt(px(8.0))
                .text_reading()
                .line_height(scaled(23.25))
                .text_color(colors(cx).soft)
                .child(text),
        )
}

/// The small title above the key and above the first tasks.
fn label(text: impl Into<SharedString>) -> Div {
    div().mt(px(24.0)).mb(px(8.0)).text_ui().font_weight(FontWeight::MEDIUM).child(text.into())
}

/// Where the user is: a bar for this step, dark dots for the steps before it.
fn dots(current: Step, window: &mut Window, cx: &mut App) -> Div {
    let dots = Step::ALL.map(|step| {
        let number = step as usize;
        let color = if number <= current as usize { colors(cx).ink } else { colors(cx).off };
        let color = motion::glide_color((number, "dot-color"), color, motion::GENTLE, window, cx);
        let width = if step == current { 18.0 } else { 6.0 };
        let width = motion::glide((number, "dot"), width, motion::GENTLE, window, cx);
        div().w(px(width)).h(px(6.0)).rounded_full().bg(color)
    });
    div().flex().justify_center().gap(px(6.0)).children(dots)
}

impl Render for Onboarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let step = self.state.step;
        // A key that is saved already shows as dots, not as an empty field.
        let placeholder = match self.app.read(cx).is_connected(self.state.provider) {
            true => "••••••••••••  saved. Paste a new key to replace it",
            false => "Paste your key",
        };
        if placeholder != self.key_placeholder {
            self.key_placeholder = placeholder;
            self.key.update(cx, |key, cx| key.set_placeholder(placeholder, window, cx));
        }
        let (width, content) = match step {
            Step::Welcome => (460.0, self.welcome(cx)),
            Step::ConnectModel => (520.0, self.connect_model(cx)),
            Step::PickFolder => (520.0, self.pick_folder(cx)),
        };
        let content =
            div()
                .child(content)
                .with_animation(("step", step as usize), motion::gentle(), |content, t| content.opacity(t));
        let page = div()
            .flex()
            .flex_col()
            .gap(px(if step == Step::Welcome { 28.0 } else { 24.0 }))
            .w_full()
            .max_w(px(width))
            .child(content)
            // They stay while the steps change, so that one sees where one goes.
            .child(dots(step, window, cx));
        // A small window scrolls.
        div()
            .id("onboarding")
            .size_full()
            .overflow_y_scroll()
            .child(div().flex().items_center().justify_center().min_h_full().p(px(24.0)).child(page))
    }
}
