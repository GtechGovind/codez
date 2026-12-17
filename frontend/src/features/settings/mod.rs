//! Story F11: change settings. One sheet with every page, and a sidebar that jumps to them.

mod agent;
mod appearance;
mod models;
mod more;
mod nav;
mod providers;
pub mod state;

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, ScrollHandle, SharedString, Window,
    component::{
        IndexPath,
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement,
        select::{SelectEvent, SelectItem, SelectState},
    },
    div, point,
    prelude::*,
    px,
};

use self::{
    providers::KeyForm,
    state::{Field, Page, Row, Search, Storage},
};
use crate::{
    app::{AppState, Route},
    models::{MAIN_PROVIDERS, MODELS, OTHER_PROVIDERS, label},
    theme::{
        TextStyles, colors, radius,
        tokens::{scaled, text_size},
    },
    title_bar::WindowTop,
    ui,
    workspace::{COMPACT_WIDTH, sheet},
};

/// Beside the text of the sheet, in a narrow window.
const PAGE_PADDING: f32 = 24.0;

pub struct SettingsView {
    app: Entity<AppState>,
    is_shown: bool,
    scroll: ScrollHandle,
    search: Search,
    search_input: Entity<InputState>,
    /// One per [`Field`], in the same order.
    fields: [FieldInput; Field::ALL.len()],
    model: Choices,
    /// One per provider that can have a row.
    key_forms: Vec<Entity<KeyForm>>,
    /// The "Add a provider" sheet.
    new_key: Entity<KeyForm>,
    new_provider: Choices,
    /// `None` until it is read.
    storage: Option<Storage>,
}

struct FieldInput {
    input: Entity<InputState>,
    /// Why the last value was refused.
    error: Option<SharedString>,
}

type Choices = Entity<SelectState<Vec<Choice>>>;

/// One line of a drop-down list.
#[derive(Clone)]
struct Choice {
    value: SharedString,
    label: SharedString,
}

impl SelectItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &SharedString {
        &self.value
    }
}

impl SettingsView {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&app, window, Self::follow_app).detach();

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        cx.subscribe(&search_input, |view, input, event, cx| {
            if let InputEvent::Change = event {
                view.search = Search::new(&input.read(cx).value());
                view.scroll.set_offset(point(px(0.0), px(0.0)));
                cx.notify();
            }
        })
        .detach();

        let current = app.read(cx).settings.model.clone();
        let choices = model_choices(&current);
        let selected = choices.iter().position(|choice| choice.value == current).map(IndexPath::new);
        let model = cx.new(|cx| SelectState::new(choices, selected, window, cx));
        cx.subscribe(&model, |view, _, event, cx| {
            if let SelectEvent::Confirm(Some(name)) = event {
                view.app.update(cx, |app, cx| app.use_default_model(name, cx));
            }
        })
        .detach();

        let providers = MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS);
        let key_forms = providers.map(|provider| KeyForm::entity(&app, provider, window, cx)).collect();
        let new_key = KeyForm::entity(&app, OTHER_PROVIDERS[0], window, cx);
        let choices =
            OTHER_PROVIDERS.map(|provider| Choice { value: provider.id.into(), label: provider.name.into() });
        let first = Some(IndexPath::new(0));
        let new_provider = cx.new(|cx| SelectState::new(choices.to_vec(), first, window, cx));
        cx.subscribe(&new_provider, |view, _, event, cx| {
            let SelectEvent::Confirm(Some(id)) = event else { return };
            if let Some(provider) = OTHER_PROVIDERS.into_iter().find(|provider| *id == provider.id) {
                view.new_key.update(cx, |form, _| form.provider = provider);
            }
        })
        .detach();

        Self {
            fields: Field::ALL.map(|field| FieldInput::new(field, &app, window, cx)),
            app,
            is_shown: false,
            scroll: ScrollHandle::new(),
            search: Search::default(),
            search_input,
            model,
            key_forms,
            new_key,
            new_provider,
            storage: None,
        }
    }

    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.is_shown;
        self.is_shown = app.read(cx).route == Route::Settings;
        if self.is_shown && !was_shown {
            self.refresh(window, cx);
        }
        // The model can also be changed in the composer.
        let current: SharedString = app.read(cx).settings.model.clone().into();
        if self.model.read(cx).selected_value() != Some(&current) {
            self.model.update(cx, |model, cx| {
                model.set_items(model_choices(&current), window, cx);
                model.set_selected_value(&current, window, cx);
            });
        }
        cx.notify();
    }

    /// Looks again at what can change elsewhere, and forgets what was typed but not saved.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for form in self.key_forms.iter().chain([&self.new_key]) {
            form.update(cx, |form, cx| form.close(window, cx));
        }
        for field in Field::ALL {
            self.show_saved(field, window, cx);
            self.fields[field as usize].error = None;
        }
        self.app.update(cx, |app, cx| app.check_providers(cx));
        let folder = self.app.read(cx).home().join("sessions");
        let storage = cx.background_executor().spawn(async move { Storage::of(&folder) });
        cx.spawn(async move |view, cx| {
            let storage = storage.await;
            let _ = view.update(cx, |view, cx| {
                view.storage = Some(storage);
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Text fields ----

    /// Saves what is typed. If it is refused, the saved value comes back with the reason below it.
    fn save_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.fields[field as usize].input.read(cx).value();
        if typed == self.saved_text(field, cx) {
            return;
        }
        let saved = self.app.update(cx, |app, cx| {
            let (mut settings, mut preferences) = (app.settings.clone(), app.preferences.clone());
            field.edit(&typed, &mut settings, &mut preferences)?;
            app.save_settings(|current| *current = settings, cx)?;
            app.save_preferences(|current| *current = preferences, cx);
            anyhow::Ok(())
        });
        self.fields[field as usize].error = saved.err().map(|error| format!("Not saved: {error:#}").into());
        self.show_saved(field, window, cx);
        cx.notify();
    }

    fn show_saved(&self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.saved_text(field, cx);
        self.fields[field as usize].input.update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn saved_text(&self, field: Field, cx: &Context<Self>) -> String {
        let app = self.app.read(cx);
        field.text(&app.settings, &app.preferences)
    }

    // ---- Rows ----

    fn field_row(&self, field: Field, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let FieldInput { input, error } = &self.fields[field as usize];
        let control = match field.unit() {
            Some(unit) => text_field(input)
                .w(px(160.0))
                .suffix(div().text_size(scaled(13.0)).text_color(colors.secondary).child(unit)),
            None => text_field(input).w(px(280.0)),
        };
        let error = error.clone().map(|error| {
            div().px(px(16.0)).pb(px(10.0)).text_caption().text_color(colors.stop_text).child(error)
        });
        let about = field.about(&self.app.read(cx).settings).map(|about| detail(about, cx));
        div().child(self.row(field.row(), about, control.flex_none(), cx)).children(error).into_any_element()
    }

    /// `detail` is the smaller line below the title.
    fn row(&self, row: Row, detail: Option<Div>, control: impl IntoElement, cx: &Context<Self>) -> Div {
        let text = div().flex().flex_col().min_w_0().gap(px(2.0)).child(row.title).children(detail);
        self.highlight(row, ui::row(text, control), cx)
    }

    /// Colours a row that the search finds.
    fn highlight(&self, row: Row, drawn: Div, cx: &Context<Self>) -> Div {
        let is_found = self.search.finds(&row);
        drawn.rounded(radius::GROUP).when(is_found, |drawn| drawn.bg(colors(cx).accent.opacity(0.12)))
    }

    // ---- Pages ----

    /// The page at the top of the sheet.
    fn page_in_view(&self, pages: &[Page]) -> Option<Page> {
        pages.get(self.scroll.top_item()).copied()
    }

    fn jump_to(&self, page: Page, cx: &mut Context<Self>) {
        let place = self.search.pages().iter().position(|shown| *shown == page);
        if let Some(bounds) = place.and_then(|place| self.scroll.bounds_for_item(place)) {
            // One pixel further, so that the end of the page before it is not in view.
            let down = bounds.top() - self.scroll.bounds().top() + px(1.0);
            self.scroll.set_offset(point(px(0.0), -down));
            cx.notify();
        }
    }

    fn page(&self, page: Page, is_first: bool, is_last: bool, cx: &Context<Self>) -> Div {
        let content = match page {
            Page::Providers => self.providers(cx),
            Page::Agent => self.agent(cx),
            Page::Models => self.models(cx),
            Page::Appearance => self.appearance(cx),
            Page::Shortcuts => self.shortcuts(cx),
            Page::Data => self.data(cx),
            Page::About => self.about(cx),
        };
        let title = match is_first {
            true => ui::title(page.title(), text_size::TITLE, FontWeight::BOLD, -0.02).into_any_element(),
            false => div().text_heading().child(page.title()).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(14.0))
            .w(px(680.0 + 2.0 * PAGE_PADDING))
            .max_w_full()
            .px(px(PAGE_PADDING))
            .pt(px(32.0))
            // Every page can then be scrolled to the top, which selects it in the sidebar.
            .when(is_last, |page| page.min_h_full())
            .child(title)
            .child(content.flex().flex_col().gap(px(14.0)))
    }

    fn pages(&self, pages: &[Page], cx: &Context<Self>) -> Div {
        let last = pages.len().saturating_sub(1);
        let shown =
            pages.iter().enumerate().map(|(index, page)| self.page(*page, index == 0, index == last, cx));
        let nothing = pages
            .is_empty()
            .then(|| div().pt(px(80.0)).text_color(colors(cx).secondary).child("No setting matches this"));
        let content = div()
            .id("pages")
            .flex()
            .flex_col()
            .items_center()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(shown)
            .children(nothing);
        sheet(cx).relative().flex_1().min_h_0().child(content).vertical_scrollbar(&self.scroll)
    }
}

impl FieldInput {
    fn new(
        field: Field,
        app: &Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Self {
        let state = app.read(cx);
        let text = field.text(&state.settings, &state.preferences);
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(field.placeholder()).default_value(text));
        cx.subscribe_in(&input, window, move |view, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => view.save_field(field, window, cx),
            InputEvent::Change => {
                view.fields[field as usize].error = None;
                cx.notify();
            }
            InputEvent::Focus => {}
        })
        .detach();
        Self { input, error: None }
    }
}

/// The models the app knows, and the current one if it is another.
fn model_choices(current: &str) -> Vec<Choice> {
    let known = MODELS.iter().map(|model| model.name);
    let other = (!known.clone().any(|name| name == current)).then_some(current);
    let choice = |name: &str| Choice { value: name.to_owned().into(), label: label(name).to_owned().into() };
    known.chain(other).map(choice).collect()
}

/// The smaller line below the title of a row.
fn detail(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_caption().line_height(scaled(19.4)).text_color(colors(cx).secondary).child(text.into())
}

fn text_field(input: &Entity<InputState>) -> Input {
    Input::new(input).h(px(32.0)).rounded(radius::ROW).text_ui()
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_compact = window.viewport_size().width < px(COMPACT_WIDTH);
        let top = WindowTop::of(window);
        let pages = self.search.pages();
        let is_adding = self.new_key.read(cx).is_open;
        div()
            .relative()
            .flex()
            .size_full()
            .gap(px(8.0))
            .px(px(8.0))
            .pt(top.sheet_gap())
            .pb(px(8.0))
            // The bubble of the selected page lies on the border of the sheet, so the list is drawn last.
            .map(|screen| match is_compact {
                true => screen.flex_col().child(self.compact_nav(top, cx)).child(self.pages(&pages, cx)),
                false => {
                    screen.flex_row_reverse().child(self.pages(&pages, cx)).child(self.nav(&pages, top, cx))
                }
            })
            .when(is_adding, |screen| screen.child(self.add_provider_sheet(cx)))
    }
}
