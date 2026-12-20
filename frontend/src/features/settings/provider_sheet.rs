//! The sheet above the settings that adds a provider, changes a custom one, and chooses its models.

use std::{collections::HashSet, ops::Range, rc::Rc};

use codez_backend::domain::{CustomProvider, ModelInfo};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, SharedString,
    Task, Window,
    component::{
        IndexPath,
        input::{Input, InputEvent, InputState},
        select::{Select, SelectEvent, SelectState},
    },
    div,
    prelude::*,
    px, uniform_list,
};

use super::{Choice, Choices, state::models_url_of, text_field};
use crate::{
    actions::{Run, UserAction},
    app::AppState,
    features::session::context::state::window_text,
    models::{self, OTHER_PROVIDERS, Provider},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{high_shadow, scaled},
    },
    ui::{self, Button, ButtonStyle, IconName, icon},
};

const WIDTH: f32 = 480.0;
const ROW_HEIGHT: f32 = 34.0;
const MOST_ROWS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// A provider that Codez knows: only its key.
    Known,
    /// The name, addresses and key of a custom provider.
    Custom,
    /// Which models show in the picker.
    Choose,
    /// The models are typed, because the server does not list them.
    Type,
}

/// One model in the list to choose from.
#[derive(Debug, Clone, PartialEq)]
struct Offered {
    /// The provider's own name for it.
    id: String,
    label: SharedString,
    window: Option<u64>,
    is_free: bool,
}

/// Sent when the sheet wants to close.
pub(crate) struct Closed;

pub(crate) struct ProviderSheet {
    app: Entity<AppState>,
    pub(crate) is_open: bool,
    pub(super) focus: FocusHandle,
    step: Step,
    /// The provider that is changed. `None` while one is added.
    edited: Option<Provider>,
    known: Provider,
    select: Choices,
    key: Entity<InputState>,
    name: Entity<InputState>,
    address: Entity<InputState>,
    models_url: Entity<InputState>,
    /// The models endpoint was typed, so it no longer follows the address.
    has_own_url: bool,
    search: Entity<InputState>,
    typed: Entity<InputState>,
    offered: Rc<Vec<Offered>>,
    ticked: HashSet<String>,
    /// What the server of a custom provider answered, to be saved with it.
    found: Option<Vec<ModelInfo>>,
    error: Option<SharedString>,
    /// Asks the server. Dropping it forgets the answer.
    loading: Option<Task<()>>,
    /// The known provider whose key was just saved, until its models are loaded.
    added: Option<Provider>,
    /// "Remove provider" was clicked once.
    is_removing: bool,
}

impl EventEmitter<Closed> for ProviderSheet {}

impl ProviderSheet {
    pub(crate) fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field = |placeholder: &'static str, is_secret: bool, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(is_secret));
            cx.subscribe_in(&input, window, Self::on_input).detach();
            input
        };
        let key = field("Paste the key", true, cx);
        let name = field("Office gateway", false, cx);
        let address = field("https://llm.example.com/v1", false, cx);
        let models_url = field("https://llm.example.com/v1/models", false, cx);
        let search = field("Search", false, cx);
        let typed = field("llama-4-scout, qwen4-coder", false, cx);
        let choices =
            OTHER_PROVIDERS.map(|provider| Choice { value: provider.id.into(), label: provider.name.into() });
        let select = cx.new(|cx| SelectState::new(choices.to_vec(), Some(IndexPath::new(0)), window, cx));
        cx.subscribe(&select, |sheet, _, event, cx| {
            let SelectEvent::Confirm(Some(id)) = event else { return };
            if let Some(provider) = OTHER_PROVIDERS.into_iter().find(|provider| *id == provider.id) {
                sheet.known = provider;
                sheet.error = None;
                cx.notify();
            }
        })
        .detach();
        cx.observe_in(&app, window, |sheet, _, window, cx| sheet.follow_app(window, cx)).detach();
        Self {
            app,
            is_open: false,
            focus: cx.focus_handle(),
            step: Step::Known,
            edited: None,
            known: OTHER_PROVIDERS[0],
            select,
            key,
            name,
            address,
            models_url,
            has_own_url: false,
            search,
            typed,
            offered: Rc::default(),
            ticked: HashSet::new(),
            found: None,
            error: None,
            loading: None,
            added: None,
            is_removing: false,
        }
    }

    // ---- Opening and closing ----

    /// To add a provider: `known` is the one to start with.
    pub(super) fn add(&mut self, known: Option<Provider>, window: &mut Window, cx: &mut Context<Self>) {
        self.clear(window, cx);
        if let Some(provider) = known.filter(|provider| OTHER_PROVIDERS.contains(provider)) {
            self.known = provider;
            let id = SharedString::from(provider.id);
            self.select.update(cx, |select, cx| select.set_selected_value(&id, window, cx));
        }
        self.step = Step::Known;
        self.is_open = true;
        self.key.update(cx, |key, cx| key.focus(window, cx));
        cx.notify();
    }

    /// To add a custom provider.
    pub(crate) fn add_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add(None, window, cx);
        self.step = Step::Custom;
        self.name.update(cx, |name, cx| name.focus(window, cx));
    }

    /// To change a custom provider.
    pub(super) fn edit(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        self.clear(window, cx);
        let saved = self.app.read(cx).settings.custom_provider(provider.id).cloned();
        let Some(saved) = saved else { return };
        self.has_own_url = saved.models_url != models_url_of(&saved.address);
        set(&self.name, &saved.name, window, cx);
        set(&self.address, &saved.address, window, cx);
        set(&self.models_url, &saved.models_url, window, cx);
        self.ticked = saved.models.into_iter().collect();
        self.edited = Some(provider);
        self.step = Step::Custom;
        self.is_open = true;
        self.name.update(cx, |name, cx| name.focus(window, cx));
        cx.notify();
    }

    /// To choose which models of a provider show in the picker.
    pub(super) fn choose(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        if provider.is_custom() {
            self.edit(provider, window, cx);
            return self.load(window, cx);
        }
        self.clear(window, cx);
        let groups = models::groups();
        let Some(group) = groups.iter().find(|group| group.provider == provider) else { return };
        self.offered = Rc::new(group.models.iter().map(Offered::from).collect());
        self.ticked = group.shown_models().map(|model| models::own_name(model.name).into()).collect();
        self.edited = Some(provider);
        self.step = Step::Choose;
        self.is_open = true;
        self.search.update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    /// Forgets what was typed, above all the key.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [&self.key, &self.name, &self.address, &self.models_url, &self.search, &self.typed] {
            set(input, "", window, cx);
        }
        self.has_own_url = false;
        self.edited = None;
        self.offered = Rc::default();
        self.ticked.clear();
        self.found = None;
        self.error = None;
        self.loading = None;
        self.added = None;
        self.is_removing = false;
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = false;
        self.loading = None;
        self.added = None;
        // The rest is cleared when it opens again, so that it does not empty while it fades away.
        set(&self.key, "", window, cx);
        let inputs = [&self.key, &self.name, &self.address, &self.models_url, &self.search, &self.typed];
        let has_focus = inputs.iter().any(|input| input.read(cx).focus_handle(cx).is_focused(window));
        if has_focus || self.focus.is_focused(window) {
            window.blur(cx);
        }
        cx.emit(Closed);
        cx.notify();
    }

    // ---- What the user does ----

    fn on_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.go_on(window, cx),
            InputEvent::Change => {
                if *input == self.address && !self.has_own_url {
                    let url = models_url_of(&input.read(cx).value());
                    set(&self.models_url, &url, window, cx);
                } else if *input == self.models_url {
                    let url = input.read(cx).value();
                    let filled = models_url_of(&self.address.read(cx).value());
                    self.has_own_url = !url.trim().is_empty() && *url != filled;
                }
                if self.step != Step::Choose {
                    self.error = None;
                }
                cx.notify();
            }
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    /// The main button.
    pub(super) fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open || self.is_busy() {
            return;
        }
        match (self.step, self.edited) {
            (Step::Known, _) => self.save_known(cx),
            (Step::Custom, None) => self.load(window, cx),
            (Step::Custom, Some(_)) => self.save_custom(window, cx),
            (Step::Choose, Some(provider)) if !provider.is_custom() => {
                self.save_chosen(provider, window, cx);
            }
            (Step::Choose, _) => self.save_custom(window, cx),
            (Step::Type, _) => {
                let typed = self.typed.read(cx).value();
                let names = typed.split(',').map(str::trim).filter(|name| !name.is_empty());
                self.ticked = names.map(Into::into).collect();
                match self.ticked.is_empty() {
                    true => self.fail("Type at least one model name.".into(), cx),
                    false => self.save_custom(window, cx),
                }
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.loading.is_some() || self.added.is_some()
    }

    fn fail(&mut self, error: SharedString, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn save_known(&mut self, cx: &mut Context<Self>) {
        let (provider, key) = (self.known, self.key.read(cx).value());
        // Set first: the app tells at once that it loads the models.
        match self.app.update(cx, |app, cx| app.save_key(provider, &key, cx)) {
            Ok(()) => self.added = Some(provider),
            Err(error) => self.error = Some(format!("Not saved: {error:#}").into()),
        }
        cx.notify();
    }

    /// Waits for the models of the provider that was just added.
    fn follow_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = self.added else { return };
        let app = self.app.read(cx);
        if app.loading_models.contains(provider.id) {
            return;
        }
        let problem = app.model_problems.get(provider.id).cloned();
        self.added = None;
        match problem {
            // The key is saved, so the sheet can be closed or another key typed.
            Some(problem) => self.fail(format!("The models did not load: {problem}").into(), cx),
            None => {
                self.app.update(cx, |app, cx| app.toast_success(format!("{} added", provider.name), cx));
                self.close(window, cx);
            }
        }
    }

    /// The custom provider as it is typed.
    fn custom(&self, cx: &App) -> CustomProvider {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let name = text(&self.name);
        let others = &self.app.read(cx).settings.custom_providers;
        let id = self.edited.map_or_else(|| CustomProvider::new_id(&name, others), |edited| edited.id.into());
        // In the order of the list, so that it does not change from one time to the next.
        let mut models: Vec<String> = self.ticked.iter().cloned().collect();
        let place = |id: &String| self.offered.iter().position(|model| model.id == *id);
        models.sort_by_key(|id| (place(id).unwrap_or(usize::MAX), id.clone()));
        CustomProvider { id, name, address: text(&self.address), models_url: text(&self.models_url), models }
    }

    /// Asks the server for its models, then shows them to choose from.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let provider = self.custom(cx);
        if let Err(error) = provider.check() {
            return self.fail(sentence(&format!("{error:#}")), cx);
        }
        self.error = None;
        let key = self.key.read(cx).value().to_string();
        let found = self.app.update(cx, |app, cx| app.find_models(provider, key, cx));
        self.loading = Some(cx.spawn_in(window, async move |sheet, cx| {
            let found = found.await;
            let _ = sheet.update_in(cx, |sheet, window, cx| {
                sheet.loading = None;
                match found {
                    Some(Ok(models)) if models.is_empty() => {
                        sheet.fail("The server answered, but its list has no models.".into(), cx);
                    }
                    Some(Ok(models)) => sheet.show_found(models, window, cx),
                    Some(Err(error)) => sheet.fail(sentence(&format!("{error:#}")), cx),
                    None => sheet.fail("Codez hit an internal error.".into(), cx),
                }
            });
        }));
        cx.notify();
    }

    fn show_found(&mut self, found: Vec<ModelInfo>, window: &mut Window, cx: &mut Context<Self>) {
        let mut offered: Vec<_> = found.iter().map(Offered::from).collect();
        // The ones in use stay in the list, also if the server does not name them.
        let missing = self.ticked.iter().filter(|id| !found.iter().any(|model| model.id == **id));
        offered.extend(missing.map(|id| Offered {
            id: id.clone(),
            label: id.into(),
            window: None,
            is_free: false,
        }));
        self.offered = Rc::new(offered);
        self.found = Some(found);
        self.step = Step::Choose;
        set(&self.search, "", window, cx);
        self.search.update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    fn save_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (provider, key) = (self.custom(cx), self.key.read(cx).value());
        let found = self.found.clone();
        let (is_new, name) = (self.edited.is_none(), provider.name.clone());
        let saved = self.app.update(cx, |app, cx| {
            app.save_provider(provider, Some(key.as_str()), found, cx)?;
            app.toast_success(if is_new { format!("{name} added") } else { format!("{name} saved") }, cx);
            anyhow::Ok(())
        });
        match saved {
            Ok(()) => self.close(window, cx),
            Err(error) => self.fail(format!("Not saved: {error:#}").into(), cx),
        }
    }

    fn save_chosen(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.offered.iter().all(|model| self.ticked.contains(&model.id));
        let in_order = self.offered.iter().filter(|model| self.ticked.contains(&model.id));
        // With all of them, the models that the provider adds later show too.
        let ids = (!all).then(|| in_order.map(|model| model.id.clone()).collect());
        match self.app.update(cx, |app, cx| app.choose_models(provider, ids, cx)) {
            Ok(()) => self.close(window, cx),
            Err(error) => self.fail(format!("Not saved: {error:#}").into(), cx),
        }
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = self.edited else { return };
        // The first click only asks.
        if !self.is_removing {
            self.is_removing = true;
            return cx.notify();
        }
        let removed = self.app.update(cx, |app, cx| {
            app.remove_provider(provider.id, cx)?;
            app.toast_success(format!("{} removed", provider.name), cx);
            anyhow::Ok(())
        });
        match removed {
            Ok(()) => self.close(window, cx),
            Err(error) => self.fail(format!("Not removed: {error:#}").into(), cx),
        }
    }

    pub(super) fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.ticked.remove(id) {
            self.ticked.insert(id.into());
        }
        cx.notify();
    }

    // ---- How it looks ----

    fn button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        style: ButtonStyle,
        cx: &Context<Self>,
        act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        Button::new(id, label, style)
            .on_click(cx.listener(move |sheet, _, window, cx| act(sheet, window, cx)))
    }

    fn title(&self) -> SharedString {
        match (self.step, self.edited) {
            (Step::Choose, Some(provider)) => format!("Models of {}", provider.name).into(),
            (Step::Choose, None) => "Choose models".into(),
            (Step::Type, _) => "Type the model names".into(),
            (_, Some(provider)) => format!("Edit {}", provider.name).into(),
            (_, None) => "Add a provider".into(),
        }
    }

    fn known_fields(&self, cx: &App) -> Div {
        column()
            .child(label("Provider"))
            .child(div().child(Select::new(&self.select).h(px(36.0)).text_ui()))
            .child(label("API key"))
            .child(self.field(&self.key, cx))
            .children(self.error_line(cx))
            .child(hint("Only models that can use tools are added.", cx))
    }

    fn custom_fields(&self, cx: &mut Context<Self>) -> Div {
        let key_hint = match self.edited {
            Some(_) => "Leave it empty to keep the saved key.",
            None => "Leave it empty if the server needs none.",
        };
        let url_hint = "Filled in from the address. Change it if yours is different.";
        let in_use = self.edited.map(|_| {
            let offered = self
                .edited
                .and_then(|provider| self.app.read(cx).loaded_models.get(provider.id))
                .map_or(self.ticked.len(), |list| list.models.len().max(self.ticked.len()));
            let choose = self
                .button("choose-models", "Choose models", ButtonStyle::Secondary, cx, |sheet, window, cx| {
                    sheet.load(window, cx);
                })
                .small()
                .disabled(self.is_busy());
            let text = format!("{} of {offered} models in use", self.ticked.len());
            div().flex().items_center().justify_between().pt(px(10.0)).text_ui().child(text).child(choose)
        });
        column()
            .child(label("Name"))
            .child(self.field(&self.name, cx))
            .child(label("Address"))
            .child(self.field(&self.address, cx))
            .child(hint("For servers that speak OpenAI's chat format, with the version, such as /v1.", cx))
            .child(label("API key"))
            .child(self.field(&self.key, cx))
            .child(hint(key_hint, cx))
            .child(label("Models endpoint"))
            .child(self.field(&self.models_url, cx))
            .child(match self.error_line(cx) {
                Some(error) => error,
                None => hint(url_hint, cx),
            })
            .children(in_use)
    }

    fn type_fields(&self, cx: &App) -> Div {
        column()
            .child(hint("As the server calls them, with commas between them.", cx))
            .child(self.field(&self.typed, cx))
            .children(self.error_line(cx))
    }

    fn model_list(&self, cx: &mut Context<Self>) -> Div {
        let is_custom = self.edited.is_none_or(|provider| provider.is_custom());
        let about = match is_custom {
            true => {
                "Only the ones you tick show in the model picker. Pick models that can use tools: this \
                 server doesn't say which can."
            }
            false => "Only the ones you tick show in the model picker.",
        };
        let search = self.search.read(cx).value().to_lowercase();
        let words: Vec<_> = search.split_whitespace().collect();
        let matches = |model: &&Offered| {
            let free = if model.is_free { "free" } else { "" };
            let text = format!("{} {} {free}", model.id, model.label).to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        let shown: Rc<Vec<Offered>> = Rc::new(self.offered.iter().filter(matches).cloned().collect());
        let count = shown.len();
        let all_ticked = count > 0 && shown.iter().all(|model| self.ticked.contains(&model.id));
        let ids: Vec<String> = shown.iter().map(|model| model.id.clone()).collect();
        let all = self
            .button(
                "tick-all",
                if all_ticked { "Untick all" } else { "Tick all" },
                ButtonStyle::Link,
                cx,
                move |sheet, _, cx| {
                    for id in &ids {
                        match all_ticked {
                            true => sheet.ticked.remove(id),
                            false => sheet.ticked.insert(id.clone()),
                        };
                    }
                    cx.notify();
                },
            )
            .small();
        let draw = cx.processor(move |sheet, range: Range<usize>, _, cx| {
            let rows = range.filter_map(|index| Some((index, shown.get(index)?.clone())));
            rows.map(|(index, model)| sheet.model_row(index, model, cx)).collect::<Vec<_>>()
        });
        let height = ROW_HEIGHT * MOST_ROWS as f32;
        let list = match count {
            0 => {
                div().p(px(12.0)).text_color(colors(cx).secondary).child("No model fits.").into_any_element()
            }
            _ => uniform_list("offered-models", count, draw).size_full().into_any_element(),
        };
        let search = Input::new(&self.search).appearance(false).text_ui().flex_1();
        column()
            .child(hint(about, cx))
            .child(
                div()
                    .rounded(radius::ROW)
                    .border_1()
                    .border_color(colors(cx).line)
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(38.0))
                            .pl(px(12.0))
                            .pr(px(10.0))
                            .border_b_1()
                            .border_color(colors(cx).hairline)
                            .child(icon(IconName::Search, 14.0, colors(cx).secondary))
                            .child(search)
                            .child(all),
                    )
                    .child(div().h(px(height + 8.0)).p(px(4.0)).child(list)),
            )
            .children(self.error_line(cx))
    }

    fn model_row(&self, index: usize, model: Offered, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx).clone();
        let is_ticked = self.ticked.contains(&model.id);
        let tick = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .rounded(px(4.0))
            .border_1()
            .map(|tick| match is_ticked {
                true => tick.border_color(colors.accent).bg(colors.accent).child(icon(
                    IconName::Check,
                    11.0,
                    gpui_kit::white(),
                )),
                false => tick.border_color(colors.off),
            });
        let window = model.window.map(|window| {
            div().flex_none().text_caption().text_color(colors.secondary).child(window_text(window))
        });
        let (hovered, id) = (colors.fill, model.id);
        div()
            .id(index)
            .flex()
            .items_center()
            .gap(px(10.0))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(8.0))
            .rounded(radius::ROW)
            .text_ui()
            .cursor_pointer()
            .hover(move |row| row.bg(hovered))
            .tooltip(ui::tooltip(id.clone()))
            .child(tick)
            .child(div().flex_1().min_w_0().truncate().child(ui::without_free(&model.label, model.is_free)))
            .children(model.is_free.then(|| ui::free_badge(cx)))
            .children(window)
            .on_click(cx.listener(move |sheet, _, _, cx| sheet.toggle(&id, cx)))
            .into_any_element()
    }

    fn field(&self, input: &Entity<InputState>, cx: &App) -> Input {
        let is_wrong = self.error.is_some()
            && match self.step {
                Step::Known => *input == self.key,
                Step::Custom => *input == self.models_url,
                Step::Choose | Step::Type => true,
            };
        text_field(input).h(px(36.0)).when(is_wrong, |field| field.border_color(colors(cx).stop))
    }

    fn error_line(&self, cx: &App) -> Option<Div> {
        Some(div().text_caption().text_color(colors(cx).stop_text).child(self.error.clone()?))
    }

    fn buttons(&self, cx: &Context<Self>) -> Div {
        let cancel = self.button("cancel", "Cancel", ButtonStyle::Secondary, cx, |sheet, window, cx| {
            sheet.close(window, cx);
        });
        let go_on = |label: &'static str| {
            self.button("go-on", label, ButtonStyle::Primary, cx, |sheet, window, cx| sheet.go_on(window, cx))
        };
        let quiet = colors(cx).secondary;
        let is_busy = self.is_busy();
        let has_failed = self.error.is_some();
        let left: Option<AnyElement> = match (self.step, self.edited) {
            _ if is_busy => {
                let line = div().flex().items_center().gap(px(8.0)).text_ui().text_color(quiet);
                let spinner = ui::spinner("provider-loading", 14.0, quiet);
                Some(line.child(spinner).child("Loading models").into_any_element())
            }
            (Step::Choose, _) => {
                let count = format!("{} selected", self.ticked.len());
                Some(div().text_ui().text_color(quiet).child(count).into_any_element())
            }
            (Step::Custom, Some(_)) => {
                let red = colors(cx).stop_text;
                let label = if self.is_removing { "Remove it and its key?" } else { "Remove provider" };
                let remove = div()
                    .id("remove-provider")
                    .text_ui()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(red)
                    .cursor_pointer()
                    .hover(move |label| label.text_color(red.opacity(0.8)))
                    .active(move |label| label.text_color(red.opacity(0.6)))
                    .child(label)
                    .on_click(cx.listener(|sheet, _, window, cx| sheet.remove(window, cx)));
                Some(remove.into_any_element())
            }
            // The server may have no list at all.
            (Step::Custom, None) if has_failed => Some(
                self.button("type-names", "Type names", ButtonStyle::Quiet, cx, |sheet, window, cx| {
                    if let Err(error) = sheet.custom(cx).check() {
                        return sheet.fail(sentence(&format!("{error:#}")), cx);
                    }
                    sheet.step = Step::Type;
                    sheet.error = None;
                    sheet.typed.update(cx, |typed, cx| typed.focus(window, cx));
                    cx.notify();
                })
                .into_any_element(),
            ),
            _ => None,
        };
        let main = match (self.step, self.edited) {
            (Step::Known, _) => go_on("Add"),
            (Step::Custom, None) if has_failed => go_on("Try again"),
            (Step::Custom, None) => go_on("Load models"),
            (Step::Choose, _) => go_on("Save").disabled(self.ticked.is_empty()),
            _ => go_on("Save"),
        };
        let main = if is_busy { main.disabled(true) } else { main };
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pt(px(10.0))
            .child(div().flex_1().min_w_0().flex().children(left))
            .child(cancel)
            .child(main)
    }

    /// The card itself. `t` is how far it is open.
    fn card(&self, cx: &mut Context<Self>) -> Div {
        let sheet = cx.entity();
        let kinds = matches!((self.step, self.edited), (Step::Known | Step::Custom, None)).then(|| {
            let labels = vec!["Known provider".into(), "Custom".into()];
            let select = move |index: usize, window: &mut Window, cx: &mut App| {
                sheet.update(cx, |sheet, cx| {
                    if sheet.is_busy() {
                        return;
                    }
                    sheet.step = if index == 0 { Step::Known } else { Step::Custom };
                    sheet.error = None;
                    let first = if index == 0 { &sheet.key } else { &sheet.name };
                    first.clone().update(cx, |first, cx| first.focus(window, cx));
                    cx.notify();
                });
            };
            let selected = usize::from(self.step == Step::Custom);
            div().pt(px(4.0)).child(ui::segmented("provider-kind", labels, selected, select, cx))
        });
        let fields = match self.step {
            Step::Known => self.known_fields(cx),
            Step::Custom => self.custom_fields(cx),
            Step::Choose => self.model_list(cx),
            Step::Type => self.type_fields(cx),
        };
        let colors = colors(cx);
        column()
            .w(px(WIDTH))
            .max_w_full()
            .p(px(22.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow(high_shadow())
            .occlude()
            .child(div().text_heading().child(self.title()))
            .children(kinds)
            .child(fields)
            .child(self.buttons(cx))
    }
}

#[cfg(test)]
impl ProviderSheet {
    /// Types a custom provider and asks for its models.
    pub(super) fn add_custom_for_test(
        &mut self,
        name: &str,
        address: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_custom(window, cx);
        set(&self.name, name, window, cx);
        set(&self.address, address, window, cx);
        let url = models_url_of(address);
        set(&self.models_url, &url, window, cx);
        self.go_on(window, cx);
    }

    pub(super) fn has_error_for_test(&self) -> bool {
        self.error.is_some()
    }

    pub(super) fn offered_for_test(&self) -> Vec<&str> {
        self.offered.iter().map(|model| model.id.as_str()).collect()
    }
}

impl Render for ProviderSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.card(cx)
    }
}

impl From<&ModelInfo> for Offered {
    fn from(model: &ModelInfo) -> Self {
        let label = model.name.as_ref().unwrap_or(&model.id).into();
        Self { id: model.id.clone(), label, window: model.context_window, is_free: model.is_free }
    }
}

impl From<&models::Model> for Offered {
    fn from(model: &models::Model) -> Self {
        let id = models::own_name(model.name).into();
        Self { id, label: model.label.into(), window: model.context_window, is_free: model.is_free }
    }
}

/// The sheet above a page, until it is saved or cancelled. `t` is how far it is open.
pub(crate) fn above_page(sheet: &Entity<ProviderSheet>, t: f32, cx: &App) -> impl IntoElement + use<> {
    let is_open = sheet.read(cx).is_open;
    let (clicked, escaped) = (sheet.clone(), sheet.clone());
    div()
        .id("provider-sheet")
        .track_focus(&sheet.read(cx).focus)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(px(16.0))
        .bg(colors(cx).shell.opacity(0.7 * t))
        .occlude()
        .on_click(move |_, window, cx| clicked.update(cx, |sheet, cx| sheet.close(window, cx)))
        // Escape closes the sheet first, and only then the page.
        .on_action(move |Run(action): &Run, window, cx| match action {
            UserAction::Stop => escaped.update(cx, |sheet, cx| sheet.close(window, cx)),
            _ => cx.propagate(),
        })
        .child(motion::rise(div().max_w_full().child(sheet.clone()), t))
        // While it fades away, it takes no more clicks.
        .when(!is_open, |screen| screen.child(div().absolute().inset_0().occlude()))
}

fn column() -> Div {
    div().flex().flex_col().gap(px(8.0))
}

fn label(text: &'static str) -> Div {
    div().pt(px(6.0)).text_size(scaled(13.0)).font_weight(FontWeight::MEDIUM).child(text)
}

fn hint(text: &'static str, cx: &App) -> Div {
    div().text_caption().text_color(colors(cx).secondary).child(text)
}

fn set(input: &Entity<InputState>, text: &str, window: &mut Window, cx: &mut App) {
    let text = text.to_owned();
    input.update(cx, |input, cx| input.set_value(text, window, cx));
}

/// The errors of the backend start in lower case, because they usually follow other words.
fn sentence(error: &str) -> SharedString {
    let mut letters = error.chars();
    let first = letters.next().map(|letter| letter.to_uppercase().to_string()).unwrap_or_default();
    let dot = if error.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{}{dot}", letters.as_str()).into()
}
