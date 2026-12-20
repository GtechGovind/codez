//! Providers and keys. A key goes to the backend and is never shown again.

use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, Entity, Focusable, FontWeight, SharedString, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use super::{
    SettingsView,
    state::{self, KeyStatus, OTHER_PROVIDER, ago, count, key_status, provider_row, without_scheme},
    text_field,
};
use crate::{
    app::AppState,
    features::usage::state::money,
    models::{self, Group, MAIN_PROVIDERS, Provider},
    ollama,
    platform::KEY_STORE,
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui::{self, Button, ButtonStyle, IconName, icon},
};

/// The field with the space above it.
const FIELD_HEIGHT: f32 = 40.0;

/// The field for a new key of one provider.
pub(super) struct KeyForm {
    app: Entity<AppState>,
    pub(super) provider: Provider,
    pub(super) is_open: bool,
    /// How far the field has unfolded below the name of its provider, from 0 to 1.
    pub(super) shown: f32,
    input: Entity<InputState>,
    error: Option<SharedString>,
}

impl KeyForm {
    pub(super) fn entity(
        app: &Entity<AppState>,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Entity<Self> {
        let form = cx.new(|cx| Self::new(app.clone(), provider, window, cx));
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        form
    }

    fn new(app: Entity<AppState>, provider: Provider, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Paste a new key").masked(true));
        cx.subscribe_in(&input, window, |form, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => form.save(window, cx),
            InputEvent::Change => {
                form.error = None;
                cx.notify();
            }
            InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();
        Self { app, provider, is_open: false, shown: 0.0, input, error: None }
    }

    pub(super) fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = true;
        self.error = None;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Also forgets what was typed. An error stays, so that it does not vanish before the rest does.
    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = false;
        if self.input.read(cx).focus_handle(cx).is_focused(window) {
            window.blur(cx);
        }
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.close(window, cx);
    }

    /// Whether the field shows. A rejected key always has one.
    pub(super) fn is_wanted(&self, cx: &App) -> bool {
        self.is_open || self.app.read(cx).rejected.contains(self.provider.id)
    }

    /// If the key is refused, the saved one stays.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.input.read(cx).value();
        let provider = self.provider;
        let saved = self.app.update(cx, |app, cx| {
            app.save_key(provider, &key, cx)?;
            app.toast_success("Key saved", cx);
            anyhow::Ok(())
        });
        match saved {
            Ok(()) => self.reset(window, cx),
            Err(error) => {
                self.error = Some(format!("Not saved: {error:#}").into());
                cx.notify();
            }
        }
    }

    fn error_line(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let error = div().text_caption().text_color(colors(cx).stop_text).child(self.error.clone()?);
        Some(error.with_animation("key-error", motion::standard(), motion::rise))
    }
}

/// The field and its button, below the name of the provider.
impl Render for KeyForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let save = Button::new("save-key", "Save", ButtonStyle::Primary)
            .small()
            .on_click(cx.listener(|form, _, window, cx| form.save(window, cx)));
        let field = div().flex_1().min_w_0().child(text_field(&self.input));
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .pt(px(8.0))
            .child(div().flex().items_center().gap(px(8.0)).child(field).child(save))
            .children(self.error_line(cx))
            .when(self.shown < 1.0, |form| {
                form.relative().h(px(FIELD_HEIGHT * self.shown)).overflow_hidden().opacity(self.shown)
            })
            .when(!self.is_wanted(cx), |form| form.child(shield()))
    }
}

/// Over something that fades away, so that it takes no more clicks.
fn shield() -> Div {
    div().absolute().inset_0().occlude()
}

impl SettingsView {
    pub(super) fn providers(&self, cx: &Context<Self>) -> Div {
        let about = format!("Keys live in {KEY_STORE}, never in a file.");
        let quiet = colors(cx).secondary;
        let app = self.app.read(cx);
        let updated = match app.loading_models.is_empty() {
            true => app.models_age_s().map(|age| format!("Models updated {}", ago(age))),
            false => Some("Loading models…".into()),
        };
        let refresh = updated.map(|updated| {
            let refresh = Button::new("refresh-models", "Refresh", ButtonStyle::Link).small().on_click(
                cx.listener(|view, _, _, cx| view.app.update(cx, |app, cx| app.refresh_providers(cx))),
            );
            div().flex().flex_none().items_center().gap(px(10.0)).child(updated).child(refresh)
        });
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(16.0))
            .text_ui()
            .text_color(quiet)
            .child(about)
            .children(refresh);
        let mut rows: Vec<_> = self.key_forms.iter().filter_map(|form| self.provider_row(form, cx)).collect();
        let groups = models::groups();
        let custom = groups.iter().filter(|group| group.provider.is_custom());
        rows.extend(custom.map(|group| self.custom_row(group, cx)));
        rows.push(self.other_provider_row(cx));
        div().child(head).child(ui::group(rows, cx)).child(ui::group(vec![self.ollama_row(cx)], cx))
    }

    /// `None` for one of the other providers while it has no key.
    fn provider_row(&self, form: &Entity<KeyForm>, cx: &Context<Self>) -> Option<AnyElement> {
        let KeyForm { provider, is_open, shown, .. } = *form.read(cx);
        let has_field = shown > 0.0 || form.read(cx).is_wanted(cx);
        let app = self.app.read(cx);
        let status = key_status(provider, app.connected.as_ref(), &app.rejected);
        let has_key = matches!(status, KeyStatus::Connected | KeyStatus::Rejected);
        if !has_key && !MAIN_PROVIDERS.contains(&provider) {
            return None;
        }
        let colors = colors(cx);
        let (detail, color): (SharedString, _) = match status {
            KeyStatus::Checking => ("Looking for a key…".into(), colors.secondary),
            KeyStatus::Missing => {
                (format!("No key. {} also works.", provider.key_variable).into(), colors.secondary)
            }
            KeyStatus::Connected => ("Connected".into(), colors.done_text),
            KeyStatus::Rejected => ("Key rejected".into(), colors.stop_text),
        };
        let more = (status == KeyStatus::Connected).then(|| self.about_models(provider, cx)).flatten();
        let label = match status {
            _ if is_open => "Cancel",
            KeyStatus::Connected => "Edit",
            _ => "Add key",
        };
        let toggled = form.clone();
        let toggle = Button::new(("key", form.entity_id()), label, ButtonStyle::Secondary).small().on_click(
            move |_, window, cx| {
                toggled.update(cx, |form, cx| match is_open {
                    true => form.close(window, cx),
                    false => form.open(window, cx),
                });
            },
        );
        // A rejected key always shows its field, so there is nothing to open.
        let is_rejected = status == KeyStatus::Rejected;
        let initial = div().font_weight(FontWeight::SEMIBOLD).child(first_letter(provider.name));
        let field = has_field.then(|| form.clone());
        let status_line =
            div().flex().child(div().flex_none().text_color(color).child(detail)).children(more);
        let detail = div().child(status_line).children(field);
        let text = with_tile(initial, provider.name, detail, cx).flex_1();
        // With a field below the name, the tile stays beside the name.
        let text = text.when(has_field, |text| text.items_start());
        let remove = (has_key && (is_open || is_rejected)).then(|| {
            Button::new(("remove-key", form.entity_id()), "Remove key", ButtonStyle::Secondary)
                .small()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.app.update(cx, |app, cx| app.remove_key(provider, cx));
                    let form = view.key_forms.iter().find(|form| form.read(cx).provider == provider);
                    if let Some(form) = form.cloned() {
                        form.update(cx, |form, cx| form.close(window, cx));
                    }
                }))
        });
        let models = (status == KeyStatus::Connected && !is_open).then(|| self.models_button(provider, cx));
        let controls = div().flex().flex_none().items_center().gap(px(6.0)).children(remove).children(models);
        let row = match is_rejected {
            true => ui::row(text, controls),
            false => ui::row(text, controls.child(toggle)),
        };
        Some(self.highlight(provider_row(provider), row).into_any_element())
    }

    fn models_button(&self, provider: Provider, cx: &Context<Self>) -> Button {
        let id = SharedString::from(format!("models-{}", provider.id));
        Button::new(id, "Models", ButtonStyle::Secondary).small().on_click(cx.listener(
            move |view, _, window, cx| {
                view.sheet.update(cx, |sheet, cx| sheet.choose(provider, window, cx));
            },
        ))
    }

    /// Behind "Connected": how many models show, what is left to use, or why the models did not load.
    fn about_models(&self, provider: Provider, cx: &Context<Self>) -> Option<Div> {
        let app = self.app.read(cx);
        let line = div().flex_1().min_w_0().truncate();
        if let Some(problem) = app.model_problems.get(provider.id) {
            let text = format!(" · Models did not load: {problem}");
            return Some(line.text_color(colors(cx).stop_text).child(text));
        }
        let groups = models::groups();
        let group = groups.iter().find(|group| group.provider == provider)?;
        let mut parts = Vec::new();
        match app.loading_models.contains(provider.id) {
            true => parts.push("Loading models…".into()),
            false => parts.extend(shown_of(group)),
        }
        parts.extend(app.balances.get(provider.id).map(|balance| format!("{} left", money(balance))));
        let text: String = parts.iter().map(|part| format!(" · {part}")).collect();
        (!text.is_empty()).then(|| line.text_color(colors(cx).secondary).child(text))
    }

    fn custom_row(&self, group: &Group, cx: &Context<Self>) -> AnyElement {
        let provider = group.provider;
        let app = self.app.read(cx);
        let address = app.settings.custom_provider(provider.id).map(|custom| custom.address.as_str());
        let address = without_scheme(address.unwrap_or_default());
        let models = shown_of(group).unwrap_or_else(|| "No models".into());
        let is_rejected = app.rejected.contains(provider.id);
        let (status, color) = match is_rejected {
            true => (format!("Key rejected · {address}"), colors(cx).stop_text),
            false => (format!("{models} · {address}"), colors(cx).secondary),
        };
        let edit =
            Button::new(SharedString::from(format!("edit-{}", provider.id)), "Edit", ButtonStyle::Secondary)
                .small()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.sheet.update(cx, |sheet, cx| sheet.edit(provider, window, cx));
                }));
        let controls = div().flex().flex_none().items_center().gap(px(6.0));
        let controls = controls.child(self.models_button(provider, cx)).child(edit);
        let initial = div().font_weight(FontWeight::SEMIBOLD).child(first_letter(provider.name));
        let detail = div().truncate().text_color(color).child(status);
        let row = ui::row(with_tile(initial, provider.name, detail, cx).flex_1(), controls);
        self.highlight(provider_row(provider), row).into_any_element()
    }

    fn other_provider_row(&self, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let detail = div().text_color(colors.secondary).child("Groq, xAI, or your own server");
        let plus = icon(IconName::Plus, 15.0, colors.secondary);
        let open = cx.listener(|view, _, window, cx| {
            view.sheet.update(cx, |sheet, cx| sheet.add(None, window, cx));
        });
        let add = Button::new("add-provider", "Add", ButtonStyle::Secondary).small().on_click(open);
        let row = ui::row(with_tile(plus, OTHER_PROVIDER.title, detail, cx), add);
        self.highlight(OTHER_PROVIDER, row).into_any_element()
    }

    fn ollama_row(&self, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let app = self.app.read(cx);
        let address = app.ollama_address.clone().unwrap_or_else(|| ollama::ADDRESS.into());
        let address = without_scheme(&address).to_owned();
        let groups = models::groups();
        let group = groups.iter().find(|group| group.provider == models::OLLAMA);
        let detail = match &app.ollama_models {
            Some(_) => {
                let shown = group.and_then(shown_of).unwrap_or_else(|| "no models".into());
                let more = div().text_color(colors.secondary).child(format!(" · {shown} · {address}"));
                div().flex().child(div().text_color(colors.done_text).child("Running")).child(more)
            }
            None => div().text_color(colors.secondary).child(format!("Not running · {address}")),
        };
        let has_models = app.ollama_models.as_ref().is_some_and(|models| !models.is_empty());
        let button = has_models.then(|| self.models_button(models::OLLAMA, cx));
        // OpenAI has the letter O already; a local server gets its sign.
        let initial = ui::icon(IconName::Server, 15.0, colors.ink);
        let text = with_tile(initial, state::OLLAMA.title, detail, cx);
        let row = ui::row(text, div().flex_none().children(button));
        self.highlight(state::OLLAMA, row).into_any_element()
    }
}

/// `422 models`, or `2 of 14 models` if the user chose some.
fn shown_of(group: &Group) -> Option<String> {
    let (shown, all) = (group.shown_models().count(), group.models.len());
    match all {
        0 => None,
        _ if shown == all => Some(count(all as u64, "model")),
        _ => Some(format!("{shown} of {}", count(all as u64, "model"))),
    }
}

/// A white tile with a letter or icon, then two lines of text.
fn with_tile(sign: impl IntoElement, title: &'static str, detail: Div, cx: &App) -> Div {
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(radius::ROW)
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).card)
        .child(sign);
    let detail = detail.text_caption().line_height(scaled(19.4));
    let text = div().flex().flex_col().flex_1().min_w_0().gap(px(3.0)).child(title).child(detail);
    div().flex().items_center().gap(px(14.0)).min_w_0().child(tile).child(text)
}

/// The first letter of a name, for its tile. Whole, even if it takes more than one byte.
fn first_letter(name: &str) -> String {
    name.chars().next().map(String::from).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_is_whole() {
        assert_eq!(first_letter("Élan"), "É");
        assert_eq!(first_letter(""), "");
    }
}
