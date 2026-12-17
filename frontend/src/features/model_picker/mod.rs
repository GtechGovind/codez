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
    models::{self, Effort},
    theme::{TextStyles, colors, motion, radius, tokens::high_shadow},
    ui::{IconName, icon},
};
use state::{Access, Choice, choices, highlighted};

const WIDTH: f32 = 356.0;
const ROW_HEIGHT: f32 = 56.0;
/// Five rows, as in the design. The list scrolls to the others.
const LIST_HEIGHT: f32 = 296.0;
/// In a low window the list gives way first, but not further than this.
const LEAST_LIST_HEIGHT: f32 = 120.0;
/// In a lower window the levels are only in the effort pill. On Home the card has only the lower half of
/// the window.
const LOW_HOME: f32 = 880.0;
const LOW_SESSION: f32 = 480.0;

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
        choices(&search, app.model(), ollama_models, |provider| Access::of(provider, app))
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
        typed.or(models::split_effort(self.app.read(cx).model()).1)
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

    /// Says what a choice changes.
    fn scope(&self, cx: &App) -> Div {
        let text = match self.app.read(cx).current {
            Some(_) => "For this session, from the next message on",
            None => "For new sessions",
        };
        let scope = div().flex_none().px(px(16.0)).pt(px(8.0)).pb(px(2.0));
        scope.text_caption().text_color(colors(cx).secondary).child(text)
    }

    fn list(&self, choices: &[Choice], highlighted: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows: Vec<_> = choices
            .iter()
            .enumerate()
            .map(|(index, choice)| row(index, choice.clone(), index == highlighted, cx))
            .collect();
        let nothing = "No model fits. To use one that is not in the list, type its provider too, such as \
                       groq::model-name.";
        let nothing = div().px(px(10.0)).py(px(8.0)).text_color(colors(cx).secondary).child(nothing);
        div()
            .id("models")
            .flex()
            .flex_col()
            .flex_shrink(1.0)
            .gap(px(1.0))
            .min_h(px(LEAST_LIST_HEIGHT.min(rows.len() as f32 * ROW_HEIGHT + 12.0)))
            .max_h(px(LIST_HEIGHT))
            .p(px(6.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(rows.is_empty(), |list| list.child(nothing))
            .children(rows)
    }

    /// The levels of the highlighted model. A click uses that model with the level.
    fn efforts(&self, choice: &Choice, cx: &mut Context<Self>) -> Option<Div> {
        let levels = models::efforts(&choice.name);
        if levels.is_empty() || choice.is_broken {
            return None;
        }
        let colors = colors(cx).clone();
        let current = self.effort(cx).filter(|effort| levels.contains(effort));
        let levels = [None].into_iter().chain(levels.iter().copied().map(Some)).map(|level| {
            let choice = choice.clone();
            let is_current = level == current;
            div()
                .id(models::effort_label(level))
                .flex()
                .items_center()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(radius::ROW)
                .whitespace_nowrap()
                .cursor_pointer()
                .map(|part| match is_current {
                    true => part.bg(colors.fill).text_color(colors.ink).font_weight(FontWeight::MEDIUM),
                    false => part.hover(move |part| part.bg(colors.fill.opacity(0.5))),
                })
                .child(models::effort_label(level))
                .on_click(cx.listener(move |picker, _, _, cx| picker.choose(&choice, level, cx)))
        });
        let efforts = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(4.0))
            .px(px(16.0))
            .py(px(10.0))
            .text_caption()
            .text_color(colors.secondary)
            .child(div().truncate().child(format!("Effort for {}", models::label(&choice.name))))
            .child(div().flex().flex_wrap().mx(px(-8.0)).children(levels))
            .child("Higher effort thinks longer and costs more.");
        Some(efforts)
    }
}

fn row(index: usize, choice: Choice, is_highlighted: bool, cx: &mut Context<ModelPicker>) -> Stateful<Div> {
    let colors = colors(cx).clone();
    let label = if choice.is_broken { colors.secondary } else { colors.ink };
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
        .child(div().truncate().text_caption().text_color(colors.secondary).child(choice.detail.clone()));
    let fix = div().flex_none().text_caption().text_color(colors.accent).child("Fix");
    div()
        .id(index)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(ROW_HEIGHT))
        .px(px(10.0))
        .rounded(radius::ROW)
        .cursor_pointer()
        .map(|row| match is_highlighted {
            true => row.bg(colors.fill),
            false => row.hover(move |row| row.bg(colors.fill.opacity(0.5))),
        })
        .child(text)
        .when(choice.is_current, |row| row.child(icon(IconName::Check, 14.0, label)))
        .when(choice.is_broken, |row| row.child(fix))
        .on_click(cx.listener(move |picker, _, _, cx| picker.choose(&choice, picker.effort(cx), cx)))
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
        let choices = self.choices(cx);
        let highlighted = self.highlighted(&choices, cx);
        let low = if self.app.read(cx).current.is_none() { LOW_HOME } else { LOW_SESSION };
        let is_low = window.viewport_size().height < px(low);
        let shown = choices.get(highlighted).filter(|_| !is_low);
        let efforts = shown.and_then(|choice| self.efforts(choice, cx));
        let colors = colors(cx).clone();
        let line = || div().flex_none().h(px(1.0)).mx(px(12.0)).bg(colors.line);
        div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .w(px(WIDTH))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.sheet)
            .text_color(colors.ink)
            .text_ui()
            .shadow(high_shadow())
            .overflow_hidden()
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
            .child(self.scope(cx))
            .child(self.list(&choices, highlighted, cx))
            .children(efforts.map(|efforts| div().flex_none().child(line()).child(efforts)))
            .child(line())
            .child(manage_row(cx))
            .with_animation("model-picker", motion::standard(), |card, t| {
                card.opacity(t).top(px(4.0 * (1.0 - t)))
            })
    }
}
