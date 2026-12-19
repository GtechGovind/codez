//! Providers and keys. A key goes to the backend and is never shown again.

use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, Entity, Focusable, FontWeight, SharedString, Window,
    component::{
        input::{InputEvent, InputState},
        select::Select,
    },
    div,
    prelude::*,
    px,
};

use super::{
    SettingsView,
    state::{self, KeyStatus, OTHER_PROVIDER, count, key_status, provider_row},
    text_field,
};
use crate::{
    actions::{Run, UserAction},
    app::AppState,
    models::{MAIN_PROVIDERS, Provider},
    ollama,
    platform::KEY_STORE,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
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
        let about = format!(
            "Keys live in {KEY_STORE}, never in a file. Codez picks the provider from the model name."
        );
        let mut rows: Vec<_> = self.key_forms.iter().filter_map(|form| self.provider_row(form, cx)).collect();
        rows.push(self.other_provider_row(cx));
        div()
            .child(div().text_ui().text_color(colors(cx).secondary).child(about))
            .child(ui::group(rows, cx))
            .child(ui::group(vec![self.ollama_row(cx)], cx))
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
        let label = match status {
            _ if is_open => "Cancel",
            KeyStatus::Connected => "Replace",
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
        let detail = div().child(div().text_color(color).child(detail)).children(field);
        let text = with_tile(initial, provider.name, detail, cx).flex_1();
        // With a field below the name, the tile stays beside the name.
        let text = text.when(has_field, |text| text.items_start());
        let remove = (has_key && !is_open).then(|| {
            Button::new(("remove-key", form.entity_id()), "Remove", ButtonStyle::Secondary).small().on_click(
                cx.listener(move |view, _, _, cx| {
                    view.app.update(cx, |app, cx| app.remove_key(provider, cx))
                }),
            )
        });
        let controls = div().flex().flex_none().items_center().gap(px(6.0)).children(remove);
        let row = match is_rejected {
            true => ui::row(text, controls),
            false => ui::row(text, controls.child(toggle)),
        };
        Some(self.highlight(provider_row(provider), row).into_any_element())
    }

    fn other_provider_row(&self, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let detail = div().text_color(colors.secondary).child("Groq, xAI, DeepSeek and OpenRouter");
        let plus = icon(IconName::Plus, 15.0, colors.secondary);
        let open = cx.listener(|view, _, window, cx| {
            view.new_key.update(cx, |form, cx| form.open(window, cx));
        });
        let add = Button::new("add-provider", "Add key", ButtonStyle::Secondary).small().on_click(open);
        let row = ui::row(with_tile(plus, OTHER_PROVIDER.title, detail, cx), add);
        self.highlight(OTHER_PROVIDER, row).into_any_element()
    }

    fn ollama_row(&self, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let detail = match &self.app.read(cx).ollama_models {
            Some(models) => div()
                .text_color(colors.done_text)
                .child(format!("Running, {}", count(models.len() as u64, "model"))),
            None => div().text_color(colors.secondary).child("Not running"),
        };
        let address = self.app.read(cx).ollama_address.clone().unwrap_or_else(|| ollama::ADDRESS.into());
        let address = div().flex_none().text_code().text_color(colors.secondary).child(address);
        // OpenAI has the letter O already; a local server gets its sign.
        let initial = ui::icon(IconName::Server, 15.0, colors.ink);
        let text = with_tile(initial, state::OLLAMA.title, detail, cx);
        let row = ui::row(text, address);
        self.highlight(state::OLLAMA, row).into_any_element()
    }

    /// Above the settings, until it is saved or cancelled. `t` is how far it is open.
    pub(super) fn add_provider_sheet(&self, t: f32, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let form = self.new_key.read(cx);
        let label = |text: &'static str| {
            div().pt(px(6.0)).text_size(scaled(13.0)).font_weight(FontWeight::MEDIUM).child(text)
        };
        let cancel = Button::new("cancel", "Cancel", ButtonStyle::Secondary)
            .on_click(cx.listener(|view, _, window, cx| view.close_sheet(window, cx)));
        let save = cx.listener(|view, _, window, cx| {
            view.new_key.update(cx, |form, cx| form.save(window, cx));
        });
        let save = Button::new("save", "Save", ButtonStyle::Primary).on_click(save);
        let key = text_field(&form.input).h(px(36.0));
        let card = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .w(px(420.0))
            .max_w_full()
            .p(px(22.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow(high_shadow())
            .occlude()
            .child(div().text_heading().child("Add a provider"))
            .child(label("Provider"))
            .child(div().child(Select::new(&self.new_provider).h(px(36.0)).text_ui()))
            .child(label("API key"))
            .child(key.when(form.error.is_some(), |key| key.border_color(colors.stop)))
            .children(form.error_line(cx))
            .child(
                div().flex().items_center().justify_end().gap(px(8.0)).pt(px(8.0)).child(cancel).child(save),
            );
        div()
            .id("add-provider-sheet")
            .track_focus(&self.sheet_focus)
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(colors.shell.opacity(0.7 * t))
            .occlude()
            .on_click(cx.listener(|view, _, window, cx| view.close_sheet(window, cx)))
            // Escape closes the sheet first, and only then the settings.
            .on_action(cx.listener(|view, Run(action): &Run, window, cx| match action {
                UserAction::Stop => view.close_sheet(window, cx),
                _ => cx.propagate(),
            }))
            .child(motion::rise(card, t))
            .when(!form.is_open, |sheet| sheet.child(shield()))
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_key.update(cx, |form, cx| form.close(window, cx));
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
