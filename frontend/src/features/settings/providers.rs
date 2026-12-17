//! Providers and keys. A key goes to the backend and is never shown again.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, SharedString, Window,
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
    theme::{TextStyles, colors, radius, tokens::high_shadow},
    ui::{self, Button, ButtonStyle, IconName, coming_soon, icon},
};

/// The field for a new key of one provider.
pub(super) struct KeyForm {
    app: Entity<AppState>,
    pub(super) provider: Provider,
    pub(super) is_open: bool,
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
        Self { app, provider, is_open: false, input, error: None }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = true;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Also forgets what was typed.
    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = false;
        self.error = None;
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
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
            Ok(()) => self.close(window, cx),
            Err(error) => {
                self.error = Some(format!("Not saved: {error:#}").into());
                cx.notify();
            }
        }
    }

    fn error_line(&self, cx: &App) -> Option<Div> {
        let error = self.error.clone()?;
        Some(div().text_caption().text_color(colors(cx).stop_text).child(error))
    }
}

/// The field and its button, below the row of the provider.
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
            .pl(px(58.0))
            .pr(px(16.0))
            .pb(px(12.0))
            .child(div().flex().items_center().gap(px(8.0)).child(field).child(save))
            .children(self.error_line(cx))
    }
}

impl SettingsView {
    pub(super) fn providers(&self, cx: &Context<Self>) -> Div {
        let about = format!(
            "Keys live in {KEY_STORE}, never in a file. Codez picks the provider from the model name."
        );
        let mut rows: Vec<_> = self.key_forms.iter().filter_map(|form| self.provider_row(form, cx)).collect();
        rows.push(self.other_provider_row(cx));
        div()
            .child(div().text_color(colors(cx).secondary).child(about))
            .child(ui::group(rows, cx))
            .child(ui::group(vec![self.ollama_row(cx)], cx))
    }

    /// `None` for one of the other providers while it has no key.
    fn provider_row(&self, form: &Entity<KeyForm>, cx: &Context<Self>) -> Option<AnyElement> {
        let KeyForm { provider, is_open, .. } = *form.read(cx);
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
        let control = div().flex_none().when(!is_rejected, |control| control.child(toggle));
        let initial = div().font_weight(FontWeight::SEMIBOLD).child(&provider.name[..1]);
        let text = with_tile(initial, provider.name, div().text_color(color).child(detail), cx);
        let row = self.highlight(provider_row(provider), ui::row(text, control), cx);
        let field = (is_open || is_rejected).then(|| form.clone());
        Some(div().child(row).children(field).into_any_element())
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
        self.highlight(OTHER_PROVIDER, row, cx).into_any_element()
    }

    fn ollama_row(&self, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let detail = match &self.app.read(cx).ollama_models {
            Some(models) => div()
                .text_color(colors.done_text)
                .child(format!("Running, {}", count(models.len() as u64, "model"))),
            None => div().text_color(colors.secondary).child("Not running"),
        };
        let address = fixed_value(format!("http://{}", ollama::ADDRESS), 200.0, cx).text_code();
        let initial = div().font_weight(FontWeight::SEMIBOLD).child("L");
        let text = with_tile(initial, state::OLLAMA.title, detail, cx);
        let row = ui::row(text, coming_soon("ollama-address", address).flex_none());
        self.highlight(state::OLLAMA, row, cx).into_any_element()
    }

    /// Above the settings, until it is saved or cancelled.
    pub(super) fn add_provider_sheet(&self, cx: &Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let form = self.new_key.read(cx);
        let label = |text: &'static str| div().pt(px(4.0)).font_weight(FontWeight::MEDIUM).child(text);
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
            .w(px(464.0))
            .max_w_full()
            .p(px(22.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .shadow(high_shadow())
            .occlude()
            .child(div().text_heading().child("Add a provider"))
            .child(label("Provider"))
            .child(div().child(Select::new(&self.new_provider).h(px(36.0)).text_ui()))
            .child(label("API key"))
            .child(key.when(form.error.is_some(), |key| key.border_color(colors.stop)))
            .children(form.error_line(cx))
            .child(div().flex().justify_end().gap(px(8.0)).pt(px(8.0)).child(cancel).child(save));
        div()
            .id("add-provider-sheet")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(colors.shell.opacity(0.7))
            .occlude()
            .on_click(cx.listener(|view, _, window, cx| view.close_sheet(window, cx)))
            // Escape closes the sheet first, and only then the settings.
            .on_action(cx.listener(|view, Run(action): &Run, window, cx| match action {
                UserAction::Stop => view.close_sheet(window, cx),
                _ => cx.propagate(),
            }))
            .child(card)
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
        .bg(colors(cx).sheet)
        .child(sign);
    let title = div().font_weight(FontWeight::MEDIUM).child(title);
    let text = div().flex().flex_col().min_w_0().child(title).child(detail.text_caption());
    div().flex().items_center().gap(px(10.0)).min_w_0().child(tile).child(text)
}

/// Looks like a text field, for a value that cannot be changed yet.
pub(super) fn fixed_value(text: impl Into<SharedString>, width: f32, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(width))
        .h(px(30.0))
        .px(px(12.0))
        .rounded(radius::ROW)
        .border_1()
        .border_color(colors(cx).line)
        .bg(colors(cx).sheet)
        .child(text.into())
}
