//! Step 2: an API key, or Ollama.

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, Context, Div, FontWeight, Stateful, Window, component::input::Input, div, prelude::*, px,
};

use super::{
    Onboarding, Step, heading, label, next_button,
    state::{first_model, key_to_save},
};
use crate::{
    app::AppState,
    models::{self, ANTHROPIC, GEMINI, OLLAMA, OPENAI, Provider},
    platform::KEY_STORE,
    theme::{
        TextStyles, colors, mix, radius,
        tokens::{CODE_FONT, scaled},
    },
    ui::{self, IconName},
};

fn ollama_field(cx: &App) -> Div {
    let field = div()
        .flex()
        .items_center()
        .h(px(42.0))
        .px(px(14.0))
        .rounded(px(10.0))
        .bg(colors(cx).group)
        .text_ui()
        .text_color(colors(cx).secondary)
        .child("Runs on this computer, so it needs no key.");
    div().child(label("Ollama")).child(field)
}

impl Onboarding {
    pub(super) fn connect_model(&self, cx: &mut Context<Self>) -> Div {
        let provider = self.state.provider;
        let next = next_button("connect", "Continue", true, cx)
            .on_click(cx.listener(|onboarding, _, window, cx| onboarding.connect(window, cx)));
        let rows = [[ANTHROPIC, OPENAI], [GEMINI, OLLAMA]].map(|providers| {
            let cards = providers.map(|provider| self.provider_card(provider, cx));
            div().flex().gap(px(10.0)).children(cards)
        });
        let text = "Pick one to start. You can add more later and switch any time.";
        div()
            .child(heading("Step 2 of 3", "Connect a model", text, cx))
            .child(div().flex().flex_col().gap(px(10.0)).mt(px(24.0)).children(rows))
            // Ollama takes the key field's place, so the page keeps its height and nothing jumps under the mouse.
            .map(|step| match provider == OLLAMA {
                true => step.child(ollama_field(cx)),
                false => step.child(self.key_field(cx)),
            })
            .children(self.result_line(cx))
            .when_some(key_page(provider), |step, page| step.child(key_note(page, cx)))
            .child(self.footer(Step::Welcome, next, cx))
    }

    fn provider_card(&self, provider: Provider, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_found = provider == OLLAMA && self.app.read(cx).is_connected(OLLAMA);
        let choose = cx.listener(move |onboarding, _, window, cx| onboarding.choose(provider, window, cx));
        let text = match provider {
            ANTHROPIC => "Claude Opus and Sonnet",
            OPENAI => "GPT models",
            GEMINI => "Google models",
            _ if is_found => "Found on this computer · free, no key",
            _ => "Free local models · not found yet",
        };
        let colors = colors(cx);
        let (background, border, text_color) = match is_found {
            true => (colors.done_fill, colors.done.opacity(0.35), colors.done_text),
            false => (colors.card, colors.line, colors.secondary),
        };
        let (hovered, pressed) = (mix(background, colors.ink, 0.03), mix(background, colors.ink, 0.07));
        let card = div()
            .id(provider.id)
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .justify_center()
            .gap(px(4.0))
            .rounded(radius::GROUP)
            .bg(background)
            .cursor_pointer()
            .hover(move |card| card.bg(hovered))
            .active(move |card| card.bg(pressed))
            .on_click(choose)
            .child(
                div()
                    .text_body()
                    .line_height(scaled(17.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(provider.name),
            )
            .child(div().text_caption().line_height(scaled(15.0)).text_color(text_color).child(text));
        // The wider border takes its pixel from the padding, so that the text stays in its place.
        match provider == self.state.provider {
            true => card.border_2().p(px(13.0)).border_color(colors.ink),
            false => card.border_1().p(px(14.0)).border_color(border),
        }
    }

    fn choose(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        // A key for one provider must not be saved for another.
        if provider != self.state.provider {
            self.key.update(cx, |key, cx| key.set_value("", window, cx));
        }
        self.state.choose_provider(provider);
        self.key.update(cx, |key, cx| key.focus(window, cx));
        if provider == OLLAMA && !self.app.read(cx).is_connected(OLLAMA) {
            // Perhaps it was started a moment ago.
            self.app.update(cx, |app, cx| app.check_providers(cx));
        }
        cx.notify();
    }

    fn key_field(&self, cx: &mut Context<Self>) -> Div {
        let provider = self.state.provider;
        let colors = colors(cx);
        let border = match self.state.error {
            Some(_) => colors.stop,
            None if self.app.read(cx).is_connected(provider) => colors.done,
            None => colors.line,
        };
        let field = div()
            .flex()
            .items_center()
            .h(px(42.0))
            .px(px(4.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(border)
            .font_family(CODE_FONT)
            .child(Input::new(&self.key).appearance(false).text_size(scaled(13.0)));
        div().child(label(format!("{} API key", provider.name))).child(field)
    }

    /// What is wrong, or which model comes with Continue.
    fn result_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        let provider = self.state.provider;
        let app = self.app.read(cx);
        let colors = colors(cx);
        let line = div().flex().items_center().gap(px(8.0)).mt(px(8.0)).text_ui();
        if let Some(error) = &self.state.error {
            return Some(line.text_color(colors.stop_text).child(error.clone()));
        }
        if !app.is_connected(provider) {
            let hint = line.text_color(colors.secondary).child("Start Ollama, then choose it again.");
            return (provider == OLLAMA).then_some(hint);
        }
        let model = first_model(provider, app.ollama_models.as_deref())?;
        let found = if provider == OLLAMA { "" } else { "Key found · " };
        let text = format!("{found}{} will be your default", models::label(&model));
        let check = ui::icon(IconName::Check, 15.0, colors.done_text);
        Some(line.text_color(colors.done_text).child(check).child(text))
    }

    pub(super) fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (provider, typed) = (self.state.provider, self.key.read(cx).value());
        match self.app.update(cx, |app, cx| connect(app, provider, &typed, cx)) {
            Ok(()) => {
                self.key.update(cx, |key, cx| key.set_value("", window, cx));
                self.show(Step::PickFolder, window, cx);
            }
            Err(error) => self.state.error = Some(format!("{error:#}")),
        }
        cx.notify();
    }
}

/// Saves the key, if there is a new one, and uses the first model of the provider.
fn connect(app: &mut AppState, provider: Provider, typed: &str, cx: &mut Context<AppState>) -> Result<()> {
    let key = key_to_save(provider, typed, app.is_connected(provider))?;
    let model = first_model(provider, app.ollama_models.as_deref())
        .context("Ollama has no models yet. Get one first, for example: ollama pull qwen3-coder:30b")?;
    if let Some(key) = key {
        app.save_key(provider, key, cx)?;
    }
    app.use_model(&model, cx);
    Ok(())
}

/// Where the provider gives out its keys.
fn key_page(provider: Provider) -> Option<&'static str> {
    match provider {
        ANTHROPIC => Some("https://platform.claude.com/settings/keys"),
        OPENAI => Some("https://platform.openai.com/api-keys"),
        GEMINI => Some("https://aistudio.google.com/apikey"),
        _ => None,
    }
}

fn key_note(key_page: &'static str, cx: &mut Context<Onboarding>) -> Div {
    let accent = colors(cx).accent;
    let link = div()
        .id("key-page")
        .text_color(accent)
        .cursor_pointer()
        .hover(move |link| link.text_color(accent.opacity(0.8)))
        .active(move |link| link.text_color(accent.opacity(0.6)))
        .on_click(move |_, _, cx| cx.open_url(key_page))
        .child("Where do I get a key?");
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(4.0))
        .mt(px(8.0))
        .text_caption()
        .text_color(colors(cx).secondary)
        .child(format!("Saved in {KEY_STORE}, never in a file."))
        .child(link)
}
