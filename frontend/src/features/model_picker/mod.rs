//! Story F8: pick a model.

pub mod state;

use gpui_kit::{
    App, Context, Div, ElementId, Entity, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ScrollHandle,
    SharedString, Stateful, Window,
    component::{
        input::{Input, InputEvent, InputState},
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px,
};

use crate::{
    app::{AppState, Overlay, Route},
    features::session::controls::{close_later, effort_slider, menu_card},
    models::{self, Effort},
    theme::{TextStyles, colors, motion, radius},
    ui::{IconName, icon},
};
use state::{Access, Choice, choices, highlighted};

const ROW_HEIGHT: f32 = 34.0;
/// Nine rows. The list scrolls to the others.
const LIST_HEIGHT: f32 = 9.0 * ROW_HEIGHT;
/// In a low window the list gives way first, but not further than this.
const LEAST_LIST_HEIGHT: f32 = 3.0 * ROW_HEIGHT;

pub struct ModelPicker {
    app: Entity<AppState>,
    /// Only in the long list.
    search: Entity<InputState>,
    focus: FocusHandle,
    /// All models, with a search. Otherwise only those of the provider in use.
    shows_all: bool,
    /// The name of the model the arrow keys moved to.
    picked: Option<String>,
    scroll: ScrollHandle,
    is_open: bool,
    /// The model in use, as of the last time the picker was open: a picker that closes does not change.
    model: String,
}

impl ModelPicker {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search or type any model name"));
        cx.observe_in(&app, window, |picker, _, window, cx| picker.follow_app(window, cx)).detach();
        cx.subscribe_in(&search, window, |picker, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => picker.pick(None, cx),
            InputEvent::PressEnter { .. } | InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();
        Self {
            app,
            search,
            focus: cx.focus_handle(),
            shows_all: false,
            picked: None,
            scroll: ScrollHandle::new(),
            is_open: false,
            model: String::new(),
        }
    }

    /// Each time it opens, it shows the short list.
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
            });
            self.shows_all = false;
            self.focus.focus(window, cx);
            self.pick(None, cx);
        }
        // It is still on screen while it closes, but the keyboard is no longer for it.
        if was_open && !self.is_open && self.focus.contains_focused(window, cx) {
            window.blur(cx);
        }
        cx.notify();
    }

    fn choices(&self, cx: &App) -> Vec<Choice> {
        let app = self.app.read(cx);
        let ollama_models = app.ollama_models.as_deref().unwrap_or_default();
        let search = self.search.read(cx).value();
        let mut choices = choices(&search, &self.model, ollama_models, |provider| Access::of(provider, app));
        if !self.shows_all {
            let provider = models::provider_of(&self.model);
            choices.retain(|choice| choice.is_current || models::provider_of(&choice.name) == provider);
        }
        choices
    }

    fn show_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_all = true;
        self.search.update(cx, |search, cx| search.focus(window, cx));
        self.pick(None, cx);
    }

    fn highlighted(&self, choices: &[Choice], cx: &App) -> usize {
        highlighted(choices, self.picked.as_deref(), &self.search.read(cx).value())
    }

    fn pick(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.picked = name;
        self.scroll.scroll_to_item(self.highlighted(&self.choices(cx), cx));
        cx.notify();
    }

    fn move_highlight(&mut self, step: isize, cx: &mut Context<Self>) {
        let choices = self.choices(cx);
        let next = self.highlighted(&choices, cx).checked_add_signed(step);
        if let Some(choice) = next.and_then(|next| choices.get(next)) {
            self.pick(Some(choice.name.clone()), cx);
        }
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
            true => app.show(Route::Settings, cx),
            false => app.use_model(&models::with_effort(&choice.name, effort), cx),
        });
    }

    /// The level that was typed at the end of a name, else the one in use.
    fn effort(&self, cx: &App) -> Option<Effort> {
        let typed = models::split_effort(self.search.read(cx).value().trim()).1;
        typed.or(models::split_effort(&self.model).1)
    }

    fn search_row(&self, cx: &App) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW_HEIGHT))
            .pl(px(10.0))
            .child(icon(IconName::Search, 15.0, colors(cx).secondary))
            .child(Input::new(&self.search).appearance(false).text_body())
    }

    /// The card grows with its list when there are more rows.
    fn list(
        &self,
        choices: &[Choice],
        highlighted: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows: Vec<_> = choices
            .iter()
            .enumerate()
            .map(|(index, choice)| row(index, choice.clone(), index == highlighted, self.shows_all, cx))
            .collect();
        let height =
            if rows.is_empty() { LIST_HEIGHT } else { LIST_HEIGHT.min(rows.len() as f32 * ROW_HEIGHT) };
        let height = motion::glide("height", height, motion::STANDARD, window, cx);
        let nothing = "No model fits. To use one that is not in the list, type its provider too, such as \
                       groq::model-name.";
        let nothing = div().px(px(10.0)).py(px(8.0)).text_color(colors(cx).secondary).child(nothing);
        div()
            .id("models")
            .flex()
            .flex_col()
            .flex_shrink(1.0)
            .min_h(px(LEAST_LIST_HEIGHT.min(height).min(rows.len() as f32 * ROW_HEIGHT)))
            .max_h(px(height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(rows.is_empty(), |list| list.child(nothing))
            .children(rows)
    }

    /// For the model in use.
    fn effort_row(&self, cx: &Context<Self>) -> Option<Div> {
        let app = self.app.clone();
        let use_effort = move |effort, cx: &mut App| app.update(cx, |app, cx| app.use_effort(effort, cx));
        effort_slider(&self.model, use_effort, cx)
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
    let name = div().flex_1().min_w_0().truncate().text_color(label).child(choice.label.clone());
    let note = match (choice.is_broken, shows_provider) {
        (true, _) => Some(("Fix".to_owned(), colors.accent)),
        (false, true) => Some((choice.provider.clone(), colors.secondary)),
        (false, false) => None,
    };
    let tooltip = SharedString::from(choice.detail.clone());
    menu_row(index, is_highlighted, cx)
        .when(choice.is_current, |row| row.font_weight(FontWeight::MEDIUM))
        .child(name)
        .children(note.map(|(note, color)| div().flex_none().text_caption().text_color(color).child(note)))
        .when(choice.is_current, |row| row.child(icon(IconName::Check, 15.0, label)))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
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
        // The long list fades in where the short one was, below a search that makes room for itself.
        let all = motion::glide("all", f32::from(u8::from(self.shows_all)), motion::STANDARD, window, cx);
        let fade = if self.shows_all { all } else { 1.0 };
        let choices = self.choices(cx);
        let highlighted = self.highlighted(&choices, cx);
        let quiet = colors(cx).secondary;
        let line = colors(cx).hairline;
        let line = || div().flex_none().h(px(1.0)).my(px(6.0)).mx(px(10.0)).bg(line);
        let more = || {
            menu_row("more-models", false, cx).child(icon(IconName::Plus, 15.0, quiet)).child("More models…")
        };
        let manage = || {
            menu_row("providers", false, cx)
                .child(icon(IconName::Key, 15.0, quiet))
                .child("Manage providers and keys…")
        };
        let last = match self.shows_all {
            false => more().on_click(cx.listener(|picker, _, window, cx| picker.show_all(window, cx))),
            true => manage().on_click(cx.listener(|picker, _, _, cx| {
                picker.app.update(cx, |app, cx| app.show(Route::Settings, cx));
            })),
        };
        let search = self.shows_all.then(|| {
            let search = div().flex().flex_col().flex_none().overflow_hidden();
            search.h(px(all * (ROW_HEIGHT + 13.0))).opacity(all).child(self.search_row(cx)).child(line())
        });
        let app = self.app.clone();
        // The pill fades it in and out, see `Composer::menu`.
        menu_card(cx)
            .track_focus(&self.focus)
            // Captured, because the search field uses these keys too.
            .capture_key_down(cx.listener(|picker, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "up" => picker.move_highlight(-1, cx),
                    "down" => picker.move_highlight(1, cx),
                    "enter" => picker.choose_highlighted(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .when(self.is_open, |card| {
                card.on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    close_later(&app, Overlay::ModelPicker, cx);
                })
            })
            .children(search)
            .child(self.list(&choices, highlighted, window, cx).opacity(fade))
            .children(self.effort_row(cx).map(|row| div().flex_none().child(line()).child(row)))
            .child(line())
            .child(last.opacity(fade))
    }
}
