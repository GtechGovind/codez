//! Story F2: get started in three steps.

mod connect_model;
mod pick_folder;
pub mod state;
mod welcome;

use gpui_kit::{
    App, Context, Div, Entity, FontWeight, SharedString, Stateful, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use crate::{
    app::AppState,
    features::settings::provider_sheet::{Closed, ProviderSheet, above_page},
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui,
};
use state::{OnboardingState, Step};

pub struct Onboarding {
    app: Entity<AppState>,
    state: OnboardingState,
    key: Entity<InputState>,
    /// Adds a custom provider.
    sheet: Entity<ProviderSheet>,
    /// How many custom providers there were before the sheet opened.
    custom_before: usize,
    /// What the key field shows when it is empty.
    key_placeholder: &'static str,
}

impl Onboarding {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&app, window, |onboarding, _, window, cx| onboarding.follow_app(window, cx)).detach();
        let sheet = cx.new(|cx| ProviderSheet::new(app.clone(), window, cx));
        cx.observe(&sheet, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&sheet, window, |onboarding, _, _: &Closed, window, cx| {
            onboarding.use_custom(window, cx);
        })
        .detach();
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
        Self { app, state, key, sheet, custom_before: 0, key_placeholder: "Paste your key" }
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

    /// Beside the button that leads on.
    fn skip(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let ink = colors(cx).ink;
        div()
            .id("skip")
            .py(px(8.0))
            .text_ui()
            .text_color(colors(cx).secondary)
            .cursor_pointer()
            .hover(move |skip| skip.text_color(ink))
            .active(move |skip| skip.text_color(ink.opacity(0.6)))
            .on_click(cx.listener(|onboarding, _, window, cx| match onboarding.state.step {
                Step::PickFolder => onboarding.leave(cx),
                _ => onboarding.skip_model(window, cx),
            }))
            .child("Skip for now")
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
        let content = motion::fade_in(div().child(content), ("step", step as usize), motion::GENTLE);
        let page = div()
            .flex()
            .flex_col()
            .gap(px(if step == Step::Welcome { 28.0 } else { 24.0 }))
            .w_full()
            .max_w(px(width))
            .child(content)
            // They stay while the steps change, so that one sees where one goes.
            .child(dots(step, window, cx));
        let is_open = self.sheet.read(cx).is_open;
        let shown = motion::presence("custom-provider", is_open, motion::GENTLE, window, cx);
        let sheet = shown.map(|t| above_page(&self.sheet, t, cx));
        // A small window scrolls.
        let page = div()
            .id("onboarding")
            .size_full()
            .overflow_y_scroll()
            .child(div().flex().items_center().justify_center().min_h_full().p(px(24.0)).child(page));
        div().relative().size_full().child(page).children(sheet)
    }
}

#[cfg(test)]
mod tests {
    use codez_backend::{Backend, keys::Keys};
    use gpui_kit::{TestAppContext, VisualTestContext, size};
    use tempfile::{TempDir, tempdir};
    use tokio::runtime::Runtime;

    use super::*;
    use crate::{app::Route, bridge::Bridge, models, preferences::Preferences, theme};

    fn open<'a>(
        home: &TempDir,
        tokio: &Runtime,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Onboarding>, &'a mut VisualTestContext) {
        let backend = Backend::new(home.path(), Keys::new("codez-test-onboarding-view"));
        let bridge = Bridge::new(backend, tokio.handle().clone());
        cx.update(gpui_kit::init);
        cx.update(|cx| theme::apply(&Preferences::default(), cx));
        let app = cx.new(|_| AppState::new(home.path().into(), bridge));
        let (view, cx) = cx.add_window_view(|window, cx| Onboarding::new(app, window, cx));
        cx.simulate_resize(size(px(1000.0), px(800.0)));
        cx.run_until_parked();
        (view, cx)
    }

    #[gpui_kit::test]
    fn the_model_and_the_folder_can_be_skipped(cx: &mut TestAppContext) {
        let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
        let (view, cx) = open(&home, &tokio, cx);
        let app = view.read_with(cx, |view, _| view.app.clone());
        let model = app.read_with(cx, |app, _| app.settings.model.clone());

        cx.update(|window, cx| view.update(cx, |view, cx| view.show(Step::ConnectModel, window, cx)));
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.key.update(cx, |key, cx| key.set_value("half a key", window, cx));
                view.skip_model(window, cx);
            });
        });
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.state.step), Step::PickFolder);
        assert!(view.read_with(cx, |view, cx| view.key.read(cx).value().is_empty()));
        app.read_with(cx, |app, _| {
            assert!(
                models::known_providers().all(|provider| !app.is_connected(provider)),
                "nothing is saved"
            );
            assert_eq!(app.settings.model, model);
        });

        view.update(cx, |view, cx| view.leave(cx));
        app.read_with(cx, |app, _| {
            assert_eq!(app.route, Route::Session);
            assert!(app.preferences.onboarded);
        });
    }

    #[gpui_kit::test]
    fn a_cancelled_custom_provider_stays_at_the_step(cx: &mut TestAppContext) {
        let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
        let (view, cx) = open(&home, &tokio, cx);
        cx.update(|window, cx| view.update(cx, |view, cx| view.show(Step::ConnectModel, window, cx)));
        let sheet = view.read_with(cx, |view, _| view.sheet.clone());
        cx.update(|window, cx| sheet.update(cx, |sheet, cx| sheet.add_custom(window, cx)));
        cx.run_until_parked();
        assert!(sheet.read_with(cx, |sheet, _| sheet.is_open));
        cx.update(|window, cx| sheet.update(cx, |sheet, cx| sheet.close(window, cx)));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |view, _| view.state.step), Step::ConnectModel);
    }
}
