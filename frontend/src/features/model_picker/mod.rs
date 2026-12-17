//! Story F8: pick a model.

pub mod state;

use gpui_kit::{
    AnimationExt, App, Context, Div, Entity, FontWeight, MouseButton, ScrollHandle, Stateful, Window,
    component::input::{Input, InputEvent, InputState, MoveDown, MoveUp},
    div,
    prelude::*,
    px,
};

use crate::{
    app::{AppState, Overlay, Route},
    models,
    theme::{TextStyles, colors, motion, radius, tokens::high_shadow},
    ui::{self, IconName, coming_soon, icon},
};
use state::{Access, Choice, choices, highlighted};

const WIDTH: f32 = 340.0;
/// Five rows, as in the design. The list scrolls to the others.
const LIST_HEIGHT: f32 = 296.0;
/// The rest of the card, and some space around it.
const REST_HEIGHT: f32 = 340.0;

pub struct ModelPicker {
    app: Entity<AppState>,
    search: Entity<InputState>,
    /// The name of the model the arrow keys moved to.
    picked: Option<String>,
    scroll: ScrollHandle,
    is_open: bool,
}

impl ModelPicker {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search or type any model name"));
        cx.observe_in(&app, window, |picker, _, window, cx| picker.follow_app(window, cx)).detach();
        cx.subscribe_in(&search, window, |picker, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => picker.pick(None, cx),
            InputEvent::PressEnter { .. } => picker.choose_highlighted(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();
        Self { app, search, picked: None, scroll: ScrollHandle::new(), is_open: false }
    }

    /// Each time it opens, the search is empty and has the focus.
    fn follow_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.is_open;
        self.is_open = self.app.read(cx).overlay == Some(Overlay::ModelPicker);
        if self.is_open && !was_open {
            self.search.update(cx, |search, cx| {
                search.set_value("", window, cx);
                search.focus(window, cx);
            });
            self.pick(None, cx);
        }
        cx.notify();
    }

    fn choices(&self, cx: &App) -> Vec<Choice> {
        let app = self.app.read(cx);
        let ollama_models = app.ollama_models.as_deref().unwrap_or_default();
        let search = self.search.read(cx).value();
        choices(&search, &app.settings.model, ollama_models, |provider| Access::of(provider, app))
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
            self.choose(choice, cx);
        }
    }

    /// Uses the model, or shows the settings if its provider has to be fixed first.
    fn choose(&self, choice: &Choice, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| match choice.is_broken {
            true => app.show(Route::Settings, cx),
            false => app.use_model(&choice.name, cx),
        });
    }

    fn close(&self, cx: &mut Context<Self>) {
        // After the click itself: a click on the model pill closes the picker too, and must not find it
        // closed already and open it again.
        let app = self.app.clone();
        cx.defer(move |cx| {
            app.update(cx, |app, cx| {
                if app.overlay == Some(Overlay::ModelPicker) {
                    app.close_overlay(cx);
                }
            });
        });
    }

    fn search_row(&self, cx: &App) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(46.0))
            .pl(px(16.0))
            .pr(px(6.0))
            .child(icon(IconName::Search, 14.0, colors(cx).secondary))
            .child(Input::new(&self.search).appearance(false).text_ui())
    }

    fn list(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let choices = self.choices(cx);
        let highlighted = self.highlighted(&choices, cx);
        let rows: Vec<_> = choices
            .into_iter()
            .enumerate()
            .map(|(index, choice)| row(index, choice, index == highlighted, cx))
            .collect();
        // Shorter in a low window, so that the rest of the card stays on screen.
        let height =
            (window.viewport_size().height - px(REST_HEIGHT)).clamp(px(LIST_HEIGHT / 3.0), px(LIST_HEIGHT));
        div()
            .id("models")
            .flex()
            .flex_col()
            .gap(px(1.0))
            .max_h(height)
            .p(px(6.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(rows)
    }

    fn effort(&self, cx: &App) -> Stateful<Div> {
        let model = models::label(&self.app.read(cx).settings.model);
        let levels = ["Low", "Medium", "High", "Max"].map(Into::into).to_vec();
        let title = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().min_w_0().truncate().child(format!("Effort for {model}")))
            .child(ui::later_badge(cx));
        let control = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(10.0))
            .text_caption()
            .text_color(colors(cx).secondary)
            .child(title)
            .child(ui::segmented("effort", levels, 1, |_, _, _| {}, cx))
            .child("Higher effort thinks longer and costs more.");
        coming_soon("effort-later", control)
    }
}

fn row(index: usize, choice: Choice, is_highlighted: bool, cx: &mut Context<ModelPicker>) -> Stateful<Div> {
    let colors = colors(cx).clone();
    let (label, detail) = match (choice.is_broken, is_highlighted) {
        (true, _) => (colors.secondary, colors.secondary),
        (false, true) => (colors.on_accent, colors.on_accent.opacity(0.85)),
        (false, false) => (colors.ink, colors.secondary),
    };
    let text = div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_ui()
                .font_weight(FontWeight::MEDIUM)
                .text_color(label)
                .child(choice.label.clone()),
        )
        .child(div().truncate().text_caption().text_color(detail).child(choice.detail.clone()));
    let fix = div().flex_none().text_caption().text_color(colors.accent).child("Fix");
    div()
        .id(index)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(56.0))
        .px(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .map(|row| match (is_highlighted, choice.is_broken) {
            (true, false) => row.bg(colors.accent),
            (true, true) => row.bg(colors.fill),
            (false, _) => row.hover(move |row| row.bg(colors.fill)),
        })
        .child(text)
        .when(choice.is_current, |row| row.child(icon(IconName::Check, 14.0, label)))
        .when(choice.is_broken, |row| row.child(fix))
        .on_click(cx.listener(move |picker, _, _, cx| picker.choose(&choice, cx)))
}

fn manage_row(cx: &mut Context<ModelPicker>) -> Stateful<Div> {
    let hovered = colors(cx).fill;
    div()
        .id("manage-providers")
        .flex()
        .flex_none()
        .items_center()
        .h(px(40.0))
        .m(px(6.0))
        .px(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .hover(move |row| row.bg(hovered))
        .child("Manage providers and keys…")
        .on_click(cx.listener(|picker, _, _, cx| {
            picker.app.update(cx, |app, cx| app.show(Route::Settings, cx));
        }))
}

impl Render for ModelPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx).clone();
        let line = || div().flex_none().h(px(1.0)).mx(px(12.0)).bg(colors.line);
        div()
            .relative()
            .flex()
            .flex_col()
            .w(px(WIDTH))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .text_color(colors.ink)
            .text_ui()
            .shadow(high_shadow())
            .occlude()
            // Captured, because the search field uses these keys too.
            .capture_action(cx.listener(|picker, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                picker.move_highlight(-1, cx);
            }))
            .capture_action(cx.listener(|picker, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                picker.move_highlight(1, cx);
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|picker, _, _, cx| picker.close(cx)))
            .child(self.search_row(cx))
            .child(line())
            .child(self.list(window, cx))
            .child(line())
            .child(self.effort(cx))
            .child(line())
            .child(manage_row(cx))
            .with_animation("model-picker", motion::standard(), |card, t| {
                card.opacity(t).top(px(4.0 * (1.0 - t)))
            })
    }
}
