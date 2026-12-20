//! Story F8: pick a model. The providers are on the left, and the models of one of them on the right. A
//! search goes through all of them.

pub mod state;

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Entity, Focusable, FontWeight, KeyDownEvent, MouseButton,
    ScrollStrategy, SharedString, Stateful, UniformListScrollHandle, Window,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::*,
    px, uniform_list,
};

use crate::{
    app::{AppState, Overlay, Route},
    features::session::controls::{close_later, effort_slider, menu_card},
    models::{self, Effort, Provider},
    theme::{TextStyles, colors, radius},
    ui::{self, Button, ButtonStyle, IconName, icon},
};
use state::{Access, Choice, Column, choices, columns, highlighted};

const WIDTH: f32 = 560.0;
const WINDOW_GAP: f32 = 12.0;
const PROVIDERS_WIDTH: f32 = 180.0;
const ROW_HEIGHT: f32 = 34.0;
/// Nine rows and the space around them. The lists scroll to the others.
const LIST_HEIGHT: f32 = 9.0 * ROW_HEIGHT + 12.0;
/// In a low window the lists give way first, but not further than this.
const LEAST_LIST_HEIGHT: f32 = 3.0 * ROW_HEIGHT;

pub struct ModelPicker {
    app: Entity<AppState>,
    search: Entity<InputState>,
    /// The provider on the left whose models show. `None` for a model whose provider is not known.
    provider: Option<Provider>,
    /// The name of the model the arrow keys moved to.
    picked: Option<String>,
    scroll: UniformListScrollHandle,
    is_open: bool,
    /// The model in use, as of the last time the picker was open: a picker that closes does not change.
    model: String,
}

impl ModelPicker {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search all models"));
        cx.observe_in(&app, window, |picker, _, window, cx| picker.follow_app(window, cx)).detach();
        cx.subscribe_in(&search, window, |picker, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => picker.pick(None, cx),
            InputEvent::PressEnter { .. } | InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();
        Self {
            app,
            search,
            provider: None,
            picked: None,
            scroll: UniformListScrollHandle::new(),
            is_open: false,
            model: String::new(),
        }
    }

    /// Each time it opens, it shows the provider of the model in use.
    fn follow_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.is_open;
        let app = self.app.read(cx);
        self.is_open = app.overlay == Some(Overlay::ModelPicker);
        if self.is_open {
            self.model = app.model().to_owned();
        }
        if self.is_open && !was_open {
            self.search.update(cx, |search, cx| {
                search.set_value("", window, cx);
                search.focus(window, cx);
            });
            self.show_provider(models::provider_of(&self.model), cx);
        }
        // It is still on screen while it closes, but the keyboard is no longer for it.
        if was_open && !self.is_open && self.search.read(cx).focus_handle(cx).is_focused(window) {
            window.blur(cx);
        }
        cx.notify();
    }

    fn show_provider(&mut self, provider: Option<Provider>, cx: &mut Context<Self>) {
        self.provider = provider;
        self.pick(None, cx);
        if let Some(provider) = provider {
            // Later, because the app may be the one that says that the picker opens.
            let app = self.app.clone();
            cx.defer(move |cx| app.update(cx, |app, cx| app.load_old_models(provider, cx)));
        }
    }

    fn is_searching(&self, cx: &App) -> bool {
        !self.search.read(cx).value().trim().is_empty()
    }

    fn columns(&self, cx: &App) -> Vec<Column> {
        let app = self.app.read(cx);
        columns(&self.model, |provider| Access::of(provider, app))
    }

    /// Of the provider on the left, or what the search finds at all of them.
    fn choices(&self, cx: &App) -> Vec<Choice> {
        let app = self.app.read(cx);
        let search = self.search.read(cx).value();
        let mut choices = choices(&search, &self.model, |provider| Access::of(provider, app));
        if !self.is_searching(cx) {
            let name = self.provider.map_or("Unknown provider", |provider| provider.name);
            choices.retain(|choice| choice.provider == name);
        }
        choices
    }

    fn highlighted(&self, choices: &[Choice], cx: &App) -> usize {
        highlighted(choices, self.picked.as_deref(), &self.search.read(cx).value())
    }

    fn pick(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.picked = name;
        self.scroll.scroll_to_item(self.highlighted(&self.choices(cx), cx), ScrollStrategy::Nearest);
        cx.notify();
    }

    fn move_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        let choices = self.choices(cx);
        let next = self.highlighted(&choices, cx).checked_add_signed(step);
        if let Some(choice) = next.and_then(|next| choices.get(next)) {
            self.pick(Some(choice.name.clone()), cx);
        }
    }

    fn move_provider(&mut self, step: isize, cx: &mut Context<Self>) {
        let columns = self.columns(cx);
        let place = columns.iter().position(|column| Some(column.provider) == self.provider);
        let next = place.map_or(Some(0), |place| place.checked_add_signed(step));
        if let Some(column) = next.and_then(|next| columns.get(next)) {
            self.show_provider(Some(column.provider), cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let is_browsing = !self.is_searching(cx);
        match event.keystroke.key.as_str() {
            "up" => self.move_highlight(-1, cx),
            "down" => self.move_highlight(1, cx),
            "tab" if is_browsing && event.keystroke.modifiers.shift => self.move_provider(-1, cx),
            "tab" | "right" if is_browsing => self.move_provider(1, cx),
            "left" if is_browsing => self.move_provider(-1, cx),
            "enter" => self.choose_highlighted(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn choose_highlighted(&self, cx: &mut Context<Self>) {
        let choices = self.choices(cx);
        if let Some(choice) = choices.get(self.highlighted(&choices, cx)) {
            self.choose(choice, self.effort(cx), cx);
        }
    }

    /// Uses the model, or shows the settings if its provider has to be fixed first.
    fn choose(&self, choice: &Choice, effort: Option<Effort>, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| match choice.is_broken {
            true => app.fix_provider(models::provider_of(&choice.name), cx),
            false => app.use_model(&models::with_effort(&choice.name, effort), cx),
        });
    }

    /// The level that was typed at the end of a name, else the one in use.
    fn effort(&self, cx: &App) -> Option<Effort> {
        let typed = models::split_effort(self.search.read(cx).value().trim()).1;
        typed.or(models::split_effort(&self.model).1)
    }

    fn search_row(&self, found: usize, cx: &App) -> Div {
        let quiet = colors(cx).secondary;
        let count = if found == 1 { "1 match".into() } else { format!("{found} matches") };
        let count = self.is_searching(cx).then(|| div().flex_none().text_caption().child(count));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(44.0))
            .px(px(14.0))
            .text_color(quiet)
            .child(icon(IconName::Search, 15.0, quiet))
            .child(Input::new(&self.search).appearance(false).text_body().flex_1())
            .children(count)
    }

    fn providers(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let app = self.app.clone();
        let rows = self.columns(cx).into_iter().map(|column| {
            let provider = column.provider;
            let is_shown = Some(provider) == self.provider;
            let quiet = colors(cx).secondary;
            let color = if column.access == Access::Ready { quiet } else { colors(cx).accent };
            let note = match app.read(cx).loading_models.contains(provider.id) {
                true => ui::spinner("loading-models", 13.0, quiet).into_any_element(),
                false => div().text_caption().text_color(color).child(column.note()).into_any_element(),
            };
            menu_row(SharedString::from(format!("provider-{}", provider.id)), is_shown, cx)
                .when(is_shown, |row| row.font_weight(FontWeight::MEDIUM))
                .child(div().flex_1().min_w_0().truncate().child(provider.name))
                .child(div().flex_none().font_weight(FontWeight::NORMAL).child(note))
                .on_click(cx.listener(move |picker, _, _, cx| picker.show_provider(Some(provider), cx)))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("providers")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(PROVIDERS_WIDTH))
            .p(px(6.0))
            .border_r_1()
            .border_color(colors(cx).hairline)
            .bg(colors(cx).group)
            .overflow_y_scroll()
            .children(rows)
    }

    fn models(&self, choices: Vec<Choice>, cx: &mut Context<Self>) -> AnyElement {
        if choices.is_empty() {
            return self.nothing(cx);
        }
        let is_searching = self.is_searching(cx);
        let highlighted = self.highlighted(&choices, cx);
        let (count, choices) = (choices.len(), Rc::new(choices));
        let draw = cx.processor(move |_, range: Range<usize>, _, cx| {
            let rows = range.filter_map(|index| Some((index, choices.get(index)?.clone())));
            rows.map(|(index, choice)| row(index, choice, index == highlighted, is_searching, cx))
                .collect::<Vec<_>>()
        });
        uniform_list("models", count, draw).track_scroll(&self.scroll).size_full().into_any_element()
    }

    /// In place of the models: why there are none, and what to do.
    fn nothing(&self, cx: &mut Context<Self>) -> AnyElement {
        let quiet = colors(cx).secondary;
        let provider = self.provider.filter(|_| !self.is_searching(cx));
        let Some(provider) = provider else {
            let text = "No model fits. To use one that is not in the list, type its provider too, such as \
                        groq::model-name.";
            return div().p(px(10.0)).text_color(quiet).child(text).into_any_element();
        };
        let app = self.app.read(cx);
        let problem = app.model_problems.get(provider.id).cloned();
        let access = Access::of(provider, app);
        let (title, text, button) = match access {
            _ if app.loading_models.contains(provider.id) => {
                ("Loading models".into(), provider.name.to_owned(), None)
            }
            Access::NoKey => (
                format!("{} has no key yet", provider.name),
                "Add one and its models load here.".into(),
                Some("Add key"),
            ),
            Access::KeyRejected => {
                (format!("{} refused the key", provider.name), "Replace it to go on.".into(), Some("Fix key"))
            }
            Access::NotRunning => ("Ollama is not running".into(), "Start it, then look again.".into(), None),
            Access::Ready => (
                "No models yet".into(),
                problem.unwrap_or_else(|| "Choose its models in the settings.".into()),
                Some("Open settings"),
            ),
        };
        let button = button.map(|label| {
            Button::new("fix-provider", label, ButtonStyle::Primary).small().on_click(cx.listener(
                move |picker, _, _, cx| {
                    picker.app.update(cx, |app, cx| app.fix_provider(Some(provider), cx));
                },
            ))
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .px(px(24.0))
            .text_center()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_ui().text_color(quiet).child(text))
            .children(button.map(|button| div().pt(px(8.0)).child(button)))
            .into_any_element()
    }

    /// How much the model in use thinks, and the way to the settings.
    fn foot(&self, cx: &mut Context<Self>) -> Div {
        let app = self.app.clone();
        let use_effort = move |effort, cx: &mut App| app.update(cx, |app, cx| app.use_effort(effort, cx));
        let effort = effort_slider(&self.model, use_effort, cx);
        let manage = Button::new("manage-providers", "Manage providers", ButtonStyle::Quiet)
            .small()
            .on_click(cx.listener(|picker, _, _, cx| {
                picker.app.update(cx, |app, cx| app.show(Route::Settings, cx));
            }));
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(46.0))
            .px(px(6.0))
            .child(div().flex_1().min_w_0().max_w(px(300.0)).children(effort))
            .child(manage)
    }
}

fn row(
    index: usize,
    choice: Choice,
    is_highlighted: bool,
    shows_provider: bool,
    cx: &mut Context<ModelPicker>,
) -> Stateful<Div> {
    let colors = colors(cx).clone();
    let label = if choice.is_broken { colors.secondary } else { colors.ink };
    let name = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(label)
        .child(ui::without_free(&choice.label, choice.is_free));
    let note = match (choice.is_broken, shows_provider) {
        (true, _) => Some(("Set up".to_owned(), colors.accent)),
        (false, true) => Some((choice.provider.clone(), colors.secondary)),
        (false, false) => choice.window.clone().map(|window| (window, colors.secondary)),
    };
    let free = (choice.is_free && !choice.is_broken).then(|| ui::free_badge(cx));
    let tooltip = SharedString::from(format!("{} · {}", models::own_name(&choice.name), choice.detail));
    menu_row(index, is_highlighted, cx)
        .w_full()
        .when(choice.is_current, |row| row.font_weight(FontWeight::MEDIUM))
        .child(name)
        .children(free)
        .children(note.map(|(note, color)| div().flex_none().text_caption().text_color(color).child(note)))
        .when(choice.is_current, |row| row.child(icon(IconName::Check, 15.0, label)))
        .tooltip(ui::tooltip(tooltip))
        .on_click(cx.listener(move |picker, _, _, cx| picker.choose(&choice, picker.effort(cx), cx)))
}

fn menu_row(id: impl Into<ElementId>, is_highlighted: bool, cx: &App) -> Stateful<Div> {
    let (fill, pressed) = (colors(cx).fill, colors(cx).line);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .h(px(ROW_HEIGHT))
        .px(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .map(|row| match is_highlighted {
            true => row.bg(fill),
            false => row.hover(move |row| row.bg(fill.opacity(0.5))),
        })
        .active(move |row| row.bg(pressed))
}

impl Render for ModelPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = self.choices(cx);
        let line = colors(cx).hairline;
        let search = self.search_row(choices.len(), cx).border_b_1().border_color(line);
        let providers = (!self.is_searching(cx)).then(|| self.providers(cx));
        let models = div().flex_1().min_w_0().p(px(6.0)).child(self.models(choices, cx));
        let lists = div()
            .flex()
            .flex_shrink(1.0)
            .h(px(LIST_HEIGHT))
            .min_h(px(LEAST_LIST_HEIGHT))
            .children(providers)
            .child(models);
        // In a narrow window it stays inside, with a small gap on both sides.
        let width = px(WIDTH).min(window.viewport_size().width - px(2.0 * WINDOW_GAP));
        let app = self.app.clone();
        // The pill fades it in and out, see `Composer::menu`.
        menu_card(cx)
            .w(width)
            .p(px(0.0))
            .overflow_hidden()
            // Captured, because the search field uses these keys too.
            .capture_key_down(cx.listener(|picker, event: &KeyDownEvent, _, cx| picker.on_key(event, cx)))
            .when(self.is_open, |card| {
                card.on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    close_later(&app, Overlay::ModelPicker, cx);
                })
            })
            .child(search)
            .child(lists)
            .child(self.foot(cx).border_t_1().border_color(line))
    }
}
