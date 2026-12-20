//! Story F11: change settings. One sheet with every page, and a sidebar that jumps to them.

mod agent;
mod appearance;
mod models;
mod more;
mod nav;
pub(crate) mod provider_sheet;
mod providers;
pub mod state;

use std::time::Instant;

use gpui_kit::{
    AnimationExt, AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    IntoElement, Pixels, ScrollHandle, SharedString, Window,
    component::{
        IndexPath,
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement,
        select::{SearchableVec, SelectEvent, SelectItem, SelectState},
    },
    div, point,
    prelude::*,
    px,
};

use self::{
    provider_sheet::ProviderSheet,
    providers::KeyForm,
    state::{Field, Page, Row, Search, Storage},
};
use crate::{
    app::{AppState, Route},
    models::{MAIN_PROVIDERS, OTHER_PROVIDERS, Provider, groups, label},
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{scaled, text_size},
    },
    title_bar::WindowTop,
    ui,
    workspace::{COMPACT_WIDTH, fade_in, sheet},
};

/// Beside the text of the sheet, in a narrow window.
const PAGE_PADDING: f32 = 24.0;

pub struct SettingsView {
    app: Entity<AppState>,
    is_shown: bool,
    scroll: ScrollHandle,
    /// On its way to a page that was clicked in the sidebar.
    slide: Option<Slide>,
    search: Search,
    search_input: Entity<InputState>,
    /// How far the ring around the search field shows, from 0 to 1.
    search_focus: f32,
    /// The transparency slider, which the arrow keys move.
    transparency_focus: FocusHandle,
    /// One per [`Field`], in the same order.
    fields: [FieldInput; Field::ALL.len()],
    model: Entity<SelectState<SearchableVec<Choice>>>,
    /// What `model` offers now.
    model_choices: Vec<Choice>,
    /// One per provider that can have a row.
    key_forms: Vec<Entity<KeyForm>>,
    /// Adds a provider, changes a custom one, or chooses the models of one.
    sheet: Entity<ProviderSheet>,
    /// How far the sheet is open. `None` when it is closed.
    sheet_shown: Option<f32>,
    /// `None` until it is read.
    storage: Option<Storage>,
}

/// The sheet of pages scrolls by itself to a page.
struct Slide {
    page: Page,
    from: Pixels,
    to: Pixels,
    started: Instant,
    /// Where it put the sheet last. If the sheet is somewhere else, the user scrolled.
    last: Pixels,
}

struct FieldInput {
    input: Entity<InputState>,
    /// Why the last value was refused.
    error: Option<SharedString>,
}

type Choices = Entity<SelectState<Vec<Choice>>>;

/// One line of a drop-down list.
#[derive(Debug, Clone, PartialEq)]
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
        let choices = model_choices(app.read(cx), &current);
        let selected = choices.iter().position(|choice| choice.value == current).map(IndexPath::new);
        let model = cx.new(|cx| {
            SelectState::new(SearchableVec::new(choices.clone()), selected, window, cx).searchable(true)
        });
        cx.subscribe(&model, |view, _, event, cx| {
            if let SelectEvent::Confirm(Some(name)) = event {
                view.app.update(cx, |app, cx| app.use_default_model(name, cx));
            }
        })
        .detach();

        let providers = MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS);
        let key_forms = providers.map(|provider| KeyForm::entity(&app, provider, window, cx)).collect();
        let sheet = cx.new(|cx| ProviderSheet::new(app.clone(), window, cx));
        cx.observe(&sheet, |_, _, cx| cx.notify()).detach();

        Self {
            fields: Field::ALL.map(|field| FieldInput::new(field, &app, window, cx)),
            app,
            is_shown: false,
            scroll: ScrollHandle::new(),
            slide: None,
            search: Search::default(),
            search_input,
            search_focus: 0.0,
            transparency_focus: cx.focus_handle().tab_stop(true),
            model,
            model_choices: choices,
            key_forms,
            sheet,
            sheet_shown: None,
            storage: None,
        }
    }

    fn follow_app(&mut self, app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.is_shown;
        self.is_shown = app.read(cx).route == Route::Settings;
        if self.is_shown && !was_shown {
            self.refresh(window, cx);
        }
        if self.is_shown {
            self.open_wanted_key(&app, window, cx);
        }
        // The model can also be changed in the composer.
        let current: SharedString = app.read(cx).settings.model.clone().into();
        let choices = model_choices(app.read(cx), &current);
        if self.model.read(cx).selected_value() != Some(&current) || self.model_choices != choices {
            self.model_choices = choices.clone();
            self.model.update(cx, |model, cx| {
                model.set_items(SearchableVec::new(choices), window, cx);
                model.set_selected_value(&current, window, cx);
            });
        }
        cx.notify();
    }

    /// Opens the key field that another view asked for, such as the model picker for a model whose
    /// provider has no key. The providers are the first page, so they are in view already.
    fn open_wanted_key(&mut self, app: &Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider) = app.update(cx, |app, _| app.key_wanted.take()) else { return };
        if provider.is_custom() {
            return self.sheet.update(cx, |sheet, cx| sheet.edit(provider, window, cx));
        }
        // Another provider has a row only when it has a key.
        let has_row = MAIN_PROVIDERS.contains(&provider) || app.read(cx).is_connected(provider);
        if !has_row {
            return self.sheet.update(cx, |sheet, cx| sheet.add(Some(provider), window, cx));
        }
        let form = self.key_forms.iter().find(|form| form.read(cx).provider == provider);
        if let Some(form) = form.cloned() {
            form.update(cx, |form, cx| form.open(window, cx));
        }
    }

    /// Looks again at what can change elsewhere, and forgets what was typed but not saved.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for form in &self.key_forms {
            form.update(cx, |form, cx| form.reset(window, cx));
        }
        self.sheet.update(cx, |sheet, cx| sheet.close(window, cx));
        for field in Field::ALL {
            self.show_saved(field, window, cx);
            self.fields[field as usize].error = None;
        }
        self.app.update(cx, |app, cx| {
            app.check_providers(cx);
            app.load_balances(cx);
        });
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
            let line = div().px(px(ui::ROW_PADDING)).pb(px(14.0)).text_caption().text_color(colors.stop_text);
            line.child(error).with_animation(("error", field as usize), motion::standard(), motion::rise)
        });
        let about = field.about(&self.app.read(cx).settings).map(|about| detail(about, cx));
        div().child(self.row(field.row(), about, control.flex_none())).children(error).into_any_element()
    }

    /// `detail` is the smaller line below the title.
    fn row(&self, row: Row, detail: Option<Div>, control: impl IntoElement) -> Div {
        let text = div().flex().flex_col().min_w_0().gap(px(3.0)).child(row.title).children(detail);
        self.highlight(row, ui::row(text, control))
    }

    /// Colours a row that the search finds.
    fn highlight(&self, row: Row, drawn: Div) -> Div {
        let tint = Tint { title: row.title, is_found: self.search.finds(&row) };
        div().relative().child(tint).child(drawn)
    }

    // ---- Pages ----

    /// The page at the top of the sheet, or the one it scrolls to.
    fn page_in_view(&self, pages: &[Page]) -> Option<Page> {
        let target = self.slide.as_ref().map(|slide| slide.page);
        target.or_else(|| pages.get(self.scroll.top_item()).copied())
    }

    fn jump_to(&mut self, page: Page, cx: &mut Context<Self>) {
        let place = self.search.pages().iter().position(|shown| *shown == page);
        if let Some(bounds) = place.and_then(|place| self.scroll.bounds_for_item(place)) {
            // One pixel further, so that the end of the page before it is not in view.
            let down = bounds.top() - self.scroll.bounds().top() + px(1.0);
            let (from, to) = (self.scroll.offset().y, (-down).max(-self.scroll.max_offset().y));
            let started = cx.background_executor().now();
            self.slide = Some(Slide { page, from, to, started, last: from });
            cx.notify();
        }
    }

    /// Moves the sheet a step closer to the page that was clicked. It stops when the user scrolls.
    fn keep_sliding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slide) = &mut self.slide else { return };
        if self.scroll.offset().y != slide.last {
            self.slide = None;
            return;
        }
        let passed = cx.background_executor().now() - slide.started;
        let is_there = passed >= motion::GENTLE || cx.reduce_motion();
        let t = motion::ease(passed.as_secs_f32() / motion::GENTLE.as_secs_f32());
        slide.last = if is_there { slide.to } else { slide.from + (slide.to - slide.from) * t };
        self.scroll.set_offset(point(px(0.0), slide.last));
        match is_there {
            true => self.slide = None,
            false => window.request_animation_frame(),
        }
    }

    /// Asks in every frame how far the things are that open, close or light up.
    fn sample_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_focus = self.search_input.read(cx).focus_handle(cx).is_focused(window);
        let focus = if has_focus { 1.0 } else { 0.0 };
        self.search_focus = motion::glide("search-focus", focus, motion::QUICK, window, cx);
        for form in &self.key_forms {
            let open = if form.read(cx).is_wanted(cx) { 1.0 } else { 0.0 };
            let id = ElementId::from(("key-form", form.entity_id()));
            let shown = motion::glide(id, open, motion::STANDARD, window, cx);
            form.update(cx, |form, _| form.shown = shown);
        }
        let is_open = self.sheet.read(cx).is_open;
        self.sheet_shown = motion::presence("provider-sheet", is_open, motion::GENTLE, window, cx);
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
            true => ui::title(page.title(), text_size::TITLE, FontWeight::BOLD, -0.01).into_any_element(),
            false => div().text_heading().child(page.title()).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(16.0))
            .w(px(680.0 + 2.0 * PAGE_PADDING))
            .max_w_full()
            .px(px(PAGE_PADDING))
            .pt(px(if is_first { 40.0 } else { 48.0 }))
            // Every page can then be scrolled to the top, which selects it in the sidebar.
            .when(is_last, |page| page.min_h_full())
            .child(title)
            .child(content.flex().flex_col().gap(px(16.0)))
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
        let content = fade_in("settings", content);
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

/// Behind a row that the search finds.
#[derive(IntoElement)]
struct Tint {
    title: &'static str,
    is_found: bool,
}

impl RenderOnce for Tint {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let strength = if self.is_found { 0.12 } else { 0.0 };
        let strength = motion::glide((self.title, "tint"), strength, motion::STANDARD, window, cx);
        div().absolute().inset_0().rounded(radius::GROUP).bg(colors(cx).accent.opacity(strength))
    }
}

/// The models that can be used now, the ones that Codez knows well, and the current one if it is another.
fn model_choices(app: &AppState, current: &str) -> Vec<Choice> {
    let groups = groups();
    let is_offered = |provider: Provider| MAIN_PROVIDERS.contains(&provider) || app.is_connected(provider);
    let offered = groups.iter().filter(|group| is_offered(group.provider));
    let mut choices: Vec<_> = offered
        .flat_map(|group| group.shown_models())
        .map(|model| Choice {
            value: model.name.into(),
            label: match MAIN_PROVIDERS.contains(&model.provider) {
                true => model.label.into(),
                // The same model can come from more than one provider.
                false => format!("{} · {}", model.label, model.provider.name).into(),
            },
        })
        .collect();
    if !choices.iter().any(|choice| choice.value == current) {
        choices.push(Choice { value: current.to_owned().into(), label: label(current).to_owned().into() });
    }
    choices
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
        self.keep_sliding(window, cx);
        self.sample_motion(window, cx);
        let is_compact = window.viewport_size().width < px(COMPACT_WIDTH);
        let top = WindowTop::of(window);
        let pages = self.search.pages();
        div()
            .relative()
            .flex()
            .size_full()
            .gap(px(8.0))
            .px(px(8.0))
            .pt(top.sheet_gap())
            .pb(px(8.0))
            .map(|screen| match is_compact {
                true => screen.flex_col().child(self.compact_nav(top, cx)),
                false => screen.child(self.nav(&pages, top, cx)),
            })
            .child(self.pages(&pages, cx))
            .children(self.sheet_shown.map(|t| provider_sheet::above_page(&self.sheet, t, cx)))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read as _, Write as _},
        net::TcpListener,
        time::Duration,
    };

    use codez_backend::{Backend, keys::Keys};
    use gpui_kit::{TestAppContext, VisualTestContext, size};
    use tempfile::{TempDir, tempdir};
    use tokio::runtime::Runtime;

    use super::*;
    use crate::{bridge::Bridge, preferences::Preferences, theme};

    /// Without the route to the settings, so that no key is read.
    fn open<'a>(
        home: &TempDir,
        tokio: &Runtime,
        cx: &'a mut TestAppContext,
    ) -> (Entity<SettingsView>, &'a mut VisualTestContext) {
        let backend = Backend::new(home.path(), Keys::new("codez-test-settings-view"));
        let bridge = Bridge::new(backend, tokio.handle().clone());
        cx.update(gpui_kit::init);
        cx.update(|cx| theme::apply(&Preferences::default(), cx));
        let app = cx.new(|_| AppState::new(home.path().into(), bridge));
        let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(app, window, cx));
        cx.simulate_resize(size(px(1000.0), px(600.0)));
        cx.run_until_parked();
        (view, cx)
    }

    fn wait(time: Duration, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(time);
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_sheet_fades_away_without_the_keyboard(cx: &mut TestAppContext) {
        let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
        let (view, cx) = open(&home, &tokio, cx);
        let shown = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.sheet_shown);
        assert_eq!(shown(cx), None);

        let sheet = view.read_with(cx, |view, _| view.sheet.clone());
        cx.update(|window, cx| sheet.update(cx, |sheet, cx| sheet.add(None, window, cx)));
        wait(motion::QUICK, cx);
        assert!(shown(cx).is_some_and(|t| t > 0.0 && t < 1.0));
        wait(motion::GENTLE, cx);
        assert_eq!(shown(cx), Some(1.0));
        assert!(cx.update(|window, cx| window.focused(cx).is_some()));

        cx.update(|window, cx| sheet.update(cx, |sheet, cx| sheet.close(window, cx)));
        cx.run_until_parked();
        assert!(shown(cx).is_some(), "it is on its way out");
        assert!(cx.update(|window, cx| window.focused(cx).is_none()));
        wait(motion::GENTLE, cx);
        assert_eq!(shown(cx), None);
    }

    /// Waits for what runs outside the window, such as a request.
    fn wait_until(cx: &mut VisualTestContext, is_done: impl Fn(&mut VisualTestContext) -> bool) {
        for _ in 0..500 {
            cx.run_until_parked();
            if is_done(cx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it took too long");
    }

    /// Answers every request with `answers`, one after the other. Returns its address.
    fn serve(answers: Vec<(&'static str, &'static str)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let length = body.len();
                let head = "Content-Type: application/json\r\nConnection: close";
                let _ =
                    write!(stream, "HTTP/1.1 {status}\r\n{head}\r\nContent-Length: {length}\r\n\r\n{body}");
            }
        });
        address
    }

    #[gpui_kit::test]
    fn a_custom_provider_is_added_with_the_chosen_models(cx: &mut TestAppContext) {
        let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
        cx.executor().allow_parking();
        let list = r#"{"data":[{"id":"small"},{"id":"large"}]}"#;
        let address = serve(vec![("404 Not Found", "{}"), ("200 OK", list)]);
        let (view, cx) = open(&home, &tokio, cx);
        let (sheet, app) = view.read_with(cx, |view, _| (view.sheet.clone(), view.app.clone()));

        cx.update(|window, cx| {
            sheet.update(cx, |sheet, cx| sheet.add_custom_for_test("Office", &address, window, cx));
        });
        wait_until(cx, |cx| sheet.read_with(cx, |sheet, _| sheet.has_error_for_test()));
        assert!(app.read_with(cx, |app, _| app.settings.custom_providers.is_empty()), "nothing is saved");

        // Again, and now the server has a list.
        cx.update(|window, cx| sheet.update(cx, |sheet, cx| sheet.go_on(window, cx)));
        wait_until(cx, |cx| sheet.read_with(cx, |sheet, _| sheet.offered_for_test() == ["small", "large"]));
        cx.update(|window, cx| {
            sheet.update(cx, |sheet, cx| {
                sheet.toggle("large", cx);
                sheet.go_on(window, cx);
            });
        });
        assert!(!sheet.read_with(cx, |sheet, _| sheet.is_open));
        app.read_with(cx, |app, _| {
            let saved = &app.settings.custom_providers[0];
            assert_eq!(
                (saved.id.as_str(), saved.models.as_slice()),
                ("custom.office", &["large".to_owned()][..])
            );
            assert_eq!(saved.models_url, format!("{address}/models"), "filled in from the address");
            assert_eq!(app.loaded_models["custom.office"].models.len(), 2);
        });
        let offered = view.read_with(cx, |view, _| view.model_choices.clone());
        assert!(offered.iter().any(|choice| choice.value == "custom.office::large"));
        assert!(!offered.iter().any(|choice| choice.value == "custom.office::small"));
    }

    #[gpui_kit::test]
    fn a_jump_scrolls_there_unless_the_user_scrolls(cx: &mut TestAppContext) {
        let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
        let (view, cx) = open(&home, &tokio, cx);
        let down = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| -view.scroll.offset().y);
        let in_view =
            |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.page_in_view(&Page::ALL));
        let jump = |page: Page, cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| view.jump_to(page, cx));
            cx.run_until_parked();
        };

        jump(Page::Shortcuts, cx);
        wait(motion::QUICK / 2, cx);
        let halfway = down(cx);
        assert_eq!(in_view(cx), Some(Page::Shortcuts), "the sidebar does not wait");
        wait(motion::GENTLE, cx);
        let there = down(cx);
        assert!(halfway > px(0.0) && halfway < there);
        assert_eq!(in_view(cx), Some(Page::Shortcuts));

        jump(Page::Providers, cx);
        wait(motion::QUICK / 2, cx);
        view.update(cx, |view, cx| {
            view.scroll.set_offset(point(px(0.0), px(-50.0)));
            cx.notify();
        });
        wait(motion::GENTLE, cx);
        assert_eq!(down(cx), px(50.0), "it stays where the user scrolled to");
    }
}
