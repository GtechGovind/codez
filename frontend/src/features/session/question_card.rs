//! The card of a question an agent asks: its options, the user's own answer, and Answer. Once answered it
//! folds into one line with the answer.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Hsla, Window,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::*,
    px,
};

use super::{
    pipeline::{self, QuestionCard},
    state::Entry,
    view::SessionPage,
};
use crate::{
    actions::{QUESTION_CARD, QuestionKey},
    theme::{colors, tokens::scaled},
    ui::{Button, ButtonStyle, IconName, icon},
};

/// What the user does on a waiting card, kept while the app runs.
pub struct QuestionUi {
    /// The option under the cursor. Without `multi`, it is the picked one, once `has_pick`.
    pub cursor: usize,
    /// Without `multi`: an option is picked. False on a risky question until the user picks.
    pub has_pick: bool,
    /// The ticked options, with `multi`.
    pub ticked: Vec<usize>,
    pub own_answer: Entity<InputState>,
    pub focus: FocusHandle,
}

impl QuestionUi {
    fn new(card: &QuestionCard, window: &mut Window, cx: &mut Context<SessionPage>) -> Self {
        let first = card.first_pick();
        let own_answer = cx.new(|cx| InputState::new(window, cx).placeholder("Your own answer…"));
        let call_id = card.call_id.clone();
        cx.subscribe(&own_answer, move |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                page.answer_on_card(&call_id, None, cx);
            }
        })
        .detach();
        Self {
            cursor: first.unwrap_or(0),
            has_pick: first.is_some(),
            ticked: first.filter(|_| card.question.multi).into_iter().collect(),
            own_answer,
            focus: cx.focus_handle(),
        }
    }

    /// The options picked now.
    pub fn picked(&self, card: &QuestionCard) -> Vec<usize> {
        match card.question.multi {
            true => {
                let mut ticked = self.ticked.clone();
                ticked.sort_unstable();
                ticked
            }
            false => vec![self.cursor]
                .into_iter()
                .filter(|index| self.has_pick && *index < card.question.options.len())
                .collect(),
        }
    }
}

impl SessionPage {
    /// Makes what a waiting question card at this entry needs to be drawn. A card that just came takes the
    /// keyboard, unless the user is typing a message.
    pub(super) fn prepare_question(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else { return };
        let card = match self.app.read(cx).session().and_then(|state| state.entries.get(entry)) {
            Some(Entry::Question(card)) if card.is_waiting() => card.clone(),
            _ => return,
        };
        let key = (session, card.call_id.clone());
        if self.questions.contains_key(&key) {
            return;
        }
        let ui = QuestionUi::new(&card, window, cx);
        let is_new = self.arrival(entry).is_some();
        if is_new && self.composer_is_empty(cx) {
            window.focus(&ui.focus, cx);
        }
        self.questions.insert(key, ui);
    }

    fn question_ui(&self, call_id: &str) -> Option<&QuestionUi> {
        self.questions.get(&(self.session.clone()?, call_id.to_owned()))
    }

    fn question_ui_mut(&mut self, call_id: &str) -> Option<&mut QuestionUi> {
        self.questions.get_mut(&(self.session.clone()?, call_id.to_owned()))
    }

    /// The card of this call in the session on screen, if it still waits.
    fn waiting_question(&self, call_id: &str, cx: &App) -> Option<QuestionCard> {
        let card = self.app.read(cx).session()?.question_card(call_id)?;
        card.is_waiting().then(|| card.clone())
    }

    /// Answers the question: with `answer`, or else with what the user typed or picked on the card.
    pub(super) fn answer_on_card(&mut self, call_id: &str, answer: Option<String>, cx: &mut Context<Self>) {
        let (Some(card), Some(session)) = (self.waiting_question(call_id, cx), self.session.clone()) else {
            return;
        };
        let answer = answer.or_else(|| {
            let ui = self.question_ui(call_id)?;
            let own = ui.own_answer.read(cx).value().trim().to_owned();
            Some(if own.is_empty() { card.answer_of(&ui.picked(&card)) } else { own })
        });
        let Some(answer) = answer.filter(|answer| !answer.trim().is_empty()) else { return };
        self.app.update(cx, |app, cx| app.answer_question(&session, call_id, &answer, cx));
        cx.notify();
    }

    fn pick_option(&mut self, call_id: &str, index: usize, cx: &mut Context<Self>) {
        let Some(card) = self.waiting_question(call_id, cx) else { return };
        let Some(ui) = self.question_ui_mut(call_id) else { return };
        ui.cursor = index;
        ui.has_pick = true;
        if card.question.multi {
            match ui.ticked.iter().position(|ticked| *ticked == index) {
                Some(place) => _ = ui.ticked.remove(place),
                None => ui.ticked.push(index),
            }
        }
        cx.notify();
    }

    fn on_question_key(
        &mut self,
        call_id: &str,
        key: QuestionKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.waiting_question(call_id, cx) else { return cx.propagate() };
        let Some(ui) = self.question_ui(call_id) else { return cx.propagate() };
        // In the field of the own answer, the keys are for the text, but Enter and Esc.
        let is_typing = ui.own_answer.read(cx).focus_handle(cx).is_focused(window);
        let count = card.question.options.len();
        match key {
            QuestionKey::Up | QuestionKey::Down | QuestionKey::Toggle if is_typing || count == 0 => {
                cx.propagate()
            }
            QuestionKey::Up | QuestionKey::Down => {
                let Some(ui) = self.question_ui_mut(call_id) else { return };
                // The first arrow on a card with nothing picked picks the first or the last option.
                let is_placed = ui.has_pick || card.question.multi;
                ui.cursor = match (is_placed, key) {
                    (true, QuestionKey::Up) => (ui.cursor + count - 1) % count,
                    (true, _) => (ui.cursor + 1) % count,
                    (false, QuestionKey::Up) => count - 1,
                    (false, _) => 0,
                };
                ui.has_pick = true;
                cx.notify();
            }
            QuestionKey::Toggle => {
                let index = ui.cursor;
                self.pick_option(call_id, index, cx);
            }
            QuestionKey::Answer => self.answer_on_card(call_id, None, cx),
            QuestionKey::Skip => match card.suggested_answer() {
                Some(suggested) => self.answer_on_card(call_id, Some(suggested), cx),
                None => cx.propagate(),
            },
        }
    }
}

/// The card of the question at this entry.
pub fn question_row(page: &SessionPage, entry: usize, cx: &mut Context<SessionPage>) -> Option<AnyElement> {
    let session = page.app.read(cx).session()?;
    let Entry::Question(card) = session.entries.get(entry)? else { return None };
    let card = card.clone();
    let number = pipeline::question_number(&session.entries, entry).and_then(pipeline::number_label);
    let colors = colors(cx).clone();
    if let Some(answer) = &card.answer {
        return Some(answered(&card, answer, &colors).into_any_element());
    }
    let ui = page.question_ui(&card.call_id)?;
    let picked = ui.picked(&card);
    let (cursor, own_answer, focus) = (ui.cursor, ui.own_answer.clone(), ui.focus.clone());
    let call_id = card.call_id.clone();

    let header_left = match (card.relayed_from(), number) {
        (Some(from), Some(number)) => div().text_color(colors.purple).child(format!("{from} · {number}")),
        (Some(from), None) => div().text_color(colors.purple).child(from),
        (None, number) => div()
            .debug_selector(|| "question-number".into())
            .text_color(colors.secondary)
            .child(number.unwrap_or_else(|| "Question".into())),
    };
    let header_right = card.safety().map(|safety| match card.question.risky {
        true => div().text_color(colors.stop_text).font_weight(FontWeight::BOLD).child(safety),
        false => div().text_color(colors.faint).font_weight(FontWeight::NORMAL).child(safety),
    });
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .text_size(scaled(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(header_left)
        .children(header_right);
    let question = div()
        .mt(px(6.0))
        .text_size(scaled(16.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors.ink)
        .child(card.question.question.clone());
    let context = (!card.question.context.is_empty()).then(|| {
        div()
            .mt(px(4.0))
            .text_size(scaled(12.5))
            .text_color(colors.secondary)
            .child(card.question.context.clone())
    });
    let options = card.question.options.iter().enumerate().map(|(index, choice)| {
        let is_picked = picked.contains(&index);
        let is_suggested = card.question.suggested == Some(index);
        let detail = match (is_suggested, choice.detail.is_empty()) {
            (true, true) => Some("Suggested".to_owned()),
            (true, false) => Some(format!("Suggested · {}", choice.detail)),
            (false, false) => Some(choice.detail.clone()),
            (false, true) => None,
        };
        let mark = match card.question.multi {
            true => tick_box(is_picked, &colors),
            false => radio(is_picked, &colors),
        };
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(scaled(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.ink)
                    .child(choice.label.clone()),
            )
            .children(
                detail.map(|detail| div().text_size(scaled(12.5)).text_color(colors.secondary).child(detail)),
            );
        let (picked_fill, hovered) = (colors.accent.opacity(0.1), colors.fill);
        let call_id = call_id.clone();
        let selector = format!("question-option-{index}{}", if is_picked { "-picked" } else { "" });
        div()
            .id(("question-option", entry * 8 + index))
            .debug_selector(move || selector.clone())
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(9.0))
            .cursor_pointer()
            .when(is_picked, |option| option.bg(picked_fill))
            .when(!is_picked, |option| option.hover(move |option| option.bg(hovered)))
            .when(index == cursor && card.question.multi, |option| {
                option.border_1().border_color(colors.accent.opacity(0.4))
            })
            .child(mark)
            .child(text)
            .on_click(cx.listener(move |page, _, window, cx| {
                page.pick_option(&call_id, index, cx);
                if let Some(ui) = page.question_ui(&call_id) {
                    window.focus(&ui.focus, cx);
                }
            }))
    });
    let options: Vec<_> = options.collect();
    let field = div()
        .mt(px(4.0))
        .px(px(4.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .text_size(scaled(14.0))
        .child(Input::new(&own_answer).appearance(false));
    let answer = Button::new(("question-answer", entry), "Answer", ButtonStyle::Primary).on_click({
        let page = cx.entity();
        let call_id = call_id.clone();
        move |_, _, cx| page.update(cx, |page, cx| page.answer_on_card(&call_id, None, cx))
    });
    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .mt(px(10.0))
        .child(
            div().flex_1().min_w_0().text_size(scaled(12.0)).text_color(colors.faint).child(card.key_hint()),
        )
        .child(answer);
    let edge = if card.question.risky { colors.stop } else { colors.accent };
    let on_key = cx.listener(move |page, key: &QuestionKey, window, cx| {
        page.on_question_key(&call_id, *key, window, cx)
    });
    let card = div()
        .id(("question", entry))
        .debug_selector(|| "question-card".into())
        .key_context(QUESTION_CARD)
        .track_focus(&focus)
        .on_action(on_key)
        .flex()
        .flex_col()
        .w_full()
        .px(px(16.0))
        .pt(px(14.0))
        .pb(px(14.0))
        .rounded(px(14.0))
        .border(px(1.5))
        .border_color(edge)
        .bg(colors.card)
        .child(header)
        .child(question)
        .children(context)
        .child(div().flex().flex_col().gap(px(4.0)).mt(px(10.0)).mx(px(-6.0)).children(options))
        .child(field)
        .child(footer);
    Some(card.into_any_element())
}

/// One line: the question, and the answer with a check.
fn answered(card: &QuestionCard, answer: &str, colors: &crate::theme::Colors) -> Div {
    let (mark, answer, note) = match answer.is_empty() {
        true => (icon(IconName::Minus, 16.0, colors.faint), "Not answered".to_owned(), None),
        false => (icon(IconName::CircleCheck, 16.0, colors.done), answer.to_owned(), Some("your answer")),
    };
    let line = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .mt(px(4.0))
        .child(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(scaled(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.ink)
                .child(answer),
        )
        .children(
            note.map(|note| div().flex_none().text_size(scaled(12.0)).text_color(colors.faint).child(note)),
        );
    div()
        .debug_selector(|| "question-answered".into())
        .flex()
        .flex_col()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(colors.line)
        .bg(colors.card)
        .child(
            div()
                .text_size(scaled(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.secondary)
                .child(card.question.question.clone()),
        )
        .child(line)
}

fn radio(is_on: bool, colors: &crate::theme::Colors) -> Div {
    let edge: Hsla = if is_on { colors.accent } else { colors.faint };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded_full()
        .border(px(1.6))
        .border_color(edge)
        .bg(colors.card)
        .when(is_on, |radio| radio.child(div().size(px(8.0)).rounded_full().bg(colors.accent)))
}

fn tick_box(is_on: bool, colors: &crate::theme::Colors) -> Div {
    let tick = div().flex().flex_none().items_center().justify_center().size(px(18.0)).rounded(px(5.0));
    match is_on {
        true => tick.bg(colors.accent).child(icon(IconName::Check, 12.0, colors.on_accent)),
        false => tick.border(px(1.5)).border_color(colors.faint).bg(colors.card),
    }
}
