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
    models::{self, MAIN_PROVIDERS, OLLAMA, OTHER_PROVIDERS, Provider},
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

/// One provider to choose. It is green if it can be used already.
fn card(
    id: &'static str,
    name: &'static str,
    text: &'static str,
    is_found: bool,
    is_chosen: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let (background, border, text_color) = match is_found {
        true => (colors.done_fill, colors.done.opacity(0.35), colors.done_text),
        false => (colors.card, colors.line, colors.secondary),
    };
    let (hovered, pressed) = (mix(background, colors.ink, 0.03), mix(background, colors.ink, 0.07));
    let card = div()
        .id(id)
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
        .child(div().text_body().line_height(scaled(17.0)).font_weight(FontWeight::SEMIBOLD).child(name))
        .child(div().text_caption().line_height(scaled(15.0)).text_color(text_color).truncate().child(text));
    // The wider border takes its pixel from the padding, so that the text stays in its place.
    match is_chosen {
        true => card.border_2().p(px(13.0)).border_color(colors.ink),
        false => card.border_1().p(px(14.0)).border_color(border),
    }
}

impl Onboarding {
    pub(super) fn connect_model(&self, cx: &mut Context<Self>) -> Div {
        let provider = self.state.provider;
        let is_loading = self.state.connecting.is_some();
        let label = if is_loading { "Loading models…" } else { "Continue" };
        let next = next_button("connect", label, !is_loading, cx)
            .on_click(cx.listener(|onboarding, _, window, cx| onboarding.connect(window, cx)));
        let next = div().flex().items_center().gap(px(20.0)).child(self.skip(cx)).child(next);
        // The own server of the user takes the last place.
        let providers = MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS).chain([OLLAMA]);
        let mut cards: Vec<_> = providers.map(|provider| self.provider_card(provider, cx)).collect();
        cards.push(self.custom_card(cx));
        let grid = div().grid().grid_cols(3).gap(px(10.0)).mt(px(24.0)).children(cards);
        let text = "Pick one to start. You can add more later and switch any time.";
        div()
            .child(heading("Step 2 of 3", "Connect a model", text, cx))
            .child(grid)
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
        let app = self.app.read(cx);
        let is_found = app.is_connected(provider) && !app.rejected.contains(provider.id);
        let choose = cx.listener(move |onboarding, _, window, cx| onboarding.choose(provider, window, cx));
        let text = match provider.id {
            "ollama" if is_found => "Found · free, no key",
            _ if is_found => "Key saved",
            "anthropic" => "Claude models",
            "openai" => "GPT models",
            "gemini" => "Google models",
            "open_router" => "Many models, one key",
            "groq" => "Fast open models",
            "xai" => "Grok models",
            "ollama" => "Free, on this computer",
            _ => "DeepSeek models",
        };
        let is_chosen = provider == self.state.provider;
        card(provider.id, provider.name, text, is_found, is_chosen, cx).on_click(choose)
    }

    /// The user's own server, which a sheet asks for.
    fn custom_card(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let add = cx.listener(|onboarding, _, window, cx| {
            onboarding.state.connecting = None;
            onboarding.custom_before = onboarding.app.read(cx).settings.custom_providers.len();
            onboarding.sheet.update(cx, |sheet, cx| sheet.add_custom(window, cx));
        });
        card("custom", "Custom", "Your own server", false, false, cx).on_click(add)
    }

    /// After the sheet closed: goes on with the provider, if one was added.
    pub(super) fn use_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.app.read(cx).settings.custom_providers.len();
        if count <= self.custom_before {
            return;
        }
        self.custom_before = count;
        let groups = models::groups();
        let Some(added) = groups.iter().rfind(|group| group.provider.is_custom()) else { return };
        let model = added.shown_models().next().map(|model| model.name);
        self.go_on(model, window, cx);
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

    /// Saves the key, if there is a new one, and goes on with the first model of the provider. Codez knows no
    /// models of some providers, so it waits for their list, see [`Self::follow_app`].
    pub(super) fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.connecting.is_some() {
            return;
        }
        let (provider, typed) = (self.state.provider, self.key.read(cx).value());
        match self.app.update(cx, |app, cx| connect(app, provider, &typed, cx)) {
            Ok(Some(model)) => self.go_on(Some(&model), window, cx),
            Ok(None) => {
                self.state.error = None;
                self.state.connecting = Some(provider);
            }
            Err(error) => self.state.error = Some(format!("{error:#}")),
        }
        cx.notify();
    }

    /// Goes on when the models that Continue waits for are loaded.
    pub(super) fn follow_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(provider) = self.state.connecting else { return };
        let app = self.app.read(cx);
        if app.loading_models.contains(provider.id) {
            return;
        }
        self.state.connecting = None;
        let problem = app.model_problems.get(provider.id).cloned();
        match (problem, first_model(provider, None)) {
            (None, Some(model)) => self.go_on(Some(&model), window, cx),
            (Some(problem), _) => {
                if problem.contains("refused the API key") {
                    self.app.update(cx, |app, _| app.rejected.insert(provider.id));
                }
                self.state.error = Some(format!("The models of {} did not load: {problem}.", provider.name));
            }
            (None, None) => self.state.error = Some(format!("{} offers no models.", provider.name)),
        }
    }

    fn go_on(&mut self, model: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(model) = model {
            self.app.update(cx, |app, cx| app.use_model(model, cx));
        }
        self.skip_model(window, cx);
    }

    /// A model can also be connected later, in the settings.
    pub(super) fn skip_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.key.update(cx, |key, cx| key.set_value("", window, cx));
        self.show(Step::PickFolder, window, cx);
    }
}

/// Saves the key, if there is a new one, and gives the first model of the provider. `None` while its models
/// are loading.
fn connect(
    app: &mut AppState,
    provider: Provider,
    typed: &str,
    cx: &mut Context<AppState>,
) -> Result<Option<String>> {
    let key = key_to_save(provider, typed, app.is_connected(provider))?;
    let has_new_key = key.is_some();
    if let Some(key) = key {
        // This loads the models too.
        app.save_key(provider, key, cx)?;
    }
    let is_known = MAIN_PROVIDERS.contains(&provider);
    let model = first_model(provider, app.ollama_models.as_deref());
    if provider == OLLAMA {
        let advice = "Ollama has no models yet. Get one first, for example: ollama pull qwen3-coder:30b";
        return model.context(advice).map(Some);
    }
    // A new key is tried first, also if an older list is there.
    if model.is_some() && (is_known || !has_new_key) {
        return Ok(model);
    }
    app.load_models(provider, cx);
    Ok(None)
}

/// Where the provider gives out its keys.
fn key_page(provider: Provider) -> Option<&'static str> {
    match provider.id {
        "anthropic" => Some("https://platform.claude.com/settings/keys"),
        "openai" => Some("https://platform.openai.com/api-keys"),
        "gemini" => Some("https://aistudio.google.com/apikey"),
        "groq" => Some("https://console.groq.com/keys"),
        "xai" => Some("https://console.x.ai"),
        "deepseek" => Some("https://platform.deepseek.com/api_keys"),
        "open_router" => Some("https://openrouter.ai/settings/keys"),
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
