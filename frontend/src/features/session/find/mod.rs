//! The find bar over the chat: the text to look for, how many matches there are, and back and forth.

mod page;
pub mod state;

pub use page::Find;

use gpui_kit::{
    App, Context, Entity, EventEmitter, Focusable, IntoElement, Render, Window,
    component::{
        input::{Input, InputEvent, InputState},
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px,
};

use crate::{
    actions::{Run, UserAction},
    theme::{TextStyles, colors, radius, tokens::low_shadow},
    ui::{IconName, icon, round_button},
};

pub enum FindEvent {
    /// The text to look for has changed.
    Search,
    Step {
        is_back: bool,
    },
    Close,
}

pub struct FindBar {
    input: Entity<InputState>,
    /// Such as `3 of 12`. The chat knows it.
    count: String,
}

impl EventEmitter<FindEvent> for FindBar {}

impl FindBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in this session"));
        cx.subscribe(&input, |_, _, event: &InputEvent, cx| match event {
            InputEvent::Change => cx.emit(FindEvent::Search),
            InputEvent::PressEnter { shift, .. } => cx.emit(FindEvent::Step { is_back: *shift }),
            _ => {}
        })
        .detach();
        Self { input, count: String::new() }
    }

    /// Also selects what is there, so that typing replaces it.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    pub fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    pub fn count(&self) -> &str {
        &self.count
    }

    pub fn show_count(&mut self, count: String, cx: &mut Context<Self>) {
        if self.count != count {
            self.count = count;
            cx.notify();
        }
    }

    fn button(
        &self,
        name: IconName,
        tooltip: &'static str,
        event: fn() -> FindEvent,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        round_button(tooltip, name, cx)
            .size(px(28.0))
            .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(event())))
    }
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx).clone();
        let count = div().flex_none().text_caption().text_color(colors.secondary).child(self.count.clone());
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .w(px(330.0))
            .max_w_full()
            .h(px(38.0))
            .pl(px(13.0))
            .pr(px(5.0))
            .rounded(radius::GROUP)
            .border_1()
            .border_color(colors.line)
            .bg(colors.card)
            .shadow(low_shadow())
            .occlude()
            // Esc stops the agent everywhere else.
            .on_action(cx.listener(|_, Run(action): &Run, _, cx| match action {
                UserAction::Stop => cx.emit(FindEvent::Close),
                _ => cx.propagate(),
            }))
            .child(icon(IconName::Search, 15.0, colors.secondary))
            .child(div().flex_1().min_w_0().child(Input::new(&self.input).appearance(false).text_body()))
            .child(count)
            .child(self.button(
                IconName::ChevronUp,
                "Previous (Shift Enter)",
                || FindEvent::Step { is_back: true },
                cx,
            ))
            .child(self.button(
                IconName::ChevronDown,
                "Next (Enter)",
                || FindEvent::Step { is_back: false },
                cx,
            ))
            .child(self.button(IconName::Close, "Close (Esc)", || FindEvent::Close, cx))
    }
}
