//! How a task ended: the green pill, the red card, or the stopped row.

use gpui_kit::{
    AnimationExt, AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight,
    component::tooltip::Tooltip, div, prelude::*, px,
};

use super::{
    check::drawn_check,
    state::{Command, CommandResult, Ending, Entry, Failure, SessionState},
    view::SessionPage,
    words,
};
use crate::{
    app::{AppState, Overlay, Route},
    models,
    theme::{colors, motion, radius, tokens::scaled},
    ui::{Button, ButtonStyle, IconName, icon, round_button},
};

pub fn ending_row(
    page: &SessionPage,
    entry: usize,
    ending: &Ending,
    cx: &mut Context<SessionPage>,
) -> AnyElement {
    // What an older ending offers makes no sense any more.
    let is_last = page.app.read(cx).session().is_some_and(|session| entry + 1 == session.entries.len());
    match ending {
        Ending::Done { seconds, commands, cost_usd, .. } => {
            done_pill(page, entry, words::done_summary(*seconds, *commands, *cost_usd), cx)
        }
        Ending::Stopped { seconds } => stopped_row(page, entry, *seconds, is_last, cx).into_any_element(),
        Ending::Failed { message } => failed_card(page, message, is_last, cx).into_any_element(),
    }
}

fn done_pill(page: &SessionPage, entry: usize, summary: String, cx: &mut Context<SessionPage>) -> AnyElement {
    let colors = colors(cx).clone();
    // It pops in once, when the task ends in front of the user.
    let is_new = page.is_new_ending(entry);
    let check = match is_new {
        true => drawn_check(("done-check", entry), 14.0, colors.done, motion::payoff()).into_any_element(),
        false => icon(IconName::Check, 14.0, colors.done).into_any_element(),
    };
    let copy = round_button(("copy", entry), IconName::Copy, cx)
        .size(px(28.0))
        .rounded_full()
        .tooltip(|window, cx| Tooltip::new("Copy the reply").build(window, cx))
        .on_click(cx.listener(move |page, _, _, cx| copy_reply(page, entry, cx)));
    let pill = div()
        .relative()
        .flex()
        .items_center()
        .h(px(38.0))
        .pl(px(11.0))
        .pr(px(5.0))
        .rounded(radius::PILL)
        .bg(colors.done_fill)
        .child(check)
        .child(div().ml(px(8.0)).font_weight(FontWeight::SEMIBOLD).child("Done"))
        .child(div().ml(px(4.0)).mr(px(10.0)).text_color(colors.done_text).child(summary))
        .child(copy);
    let row = div().flex().w_full();
    if !is_new {
        return row.child(pill).into_any_element();
    }
    let pop = pill.with_animation(("done", entry), motion::payoff(), |pill, t| {
        pill.opacity(t.min(1.0)).top(px(6.0 * (1.0 - t)))
    });
    row.child(pop).into_any_element()
}

fn copy_reply(page: &SessionPage, entry: usize, cx: &mut Context<SessionPage>) {
    let session = page.app.read(cx).session();
    let Some(reply) = session.and_then(|session| session.reply_before(entry)) else { return };
    cx.write_to_clipboard(ClipboardItem::new_string(reply.to_owned()));
    page.app.update(cx, |app, cx| app.toast_success("Copied", cx));
}

fn failed_card(page: &SessionPage, message: &str, is_last: bool, cx: &mut Context<SessionPage>) -> Div {
    let colors = colors(cx).clone();
    let failure = Failure::of(message);
    let title = words::failure_title(failure, provider_name(page.app.read(cx), failure));
    let detail = format!("{} Nothing was lost, the transcript is saved.", words::failure_reason(message));
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .text_size(scaled(14.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(detail)
        .when(is_last, |text| text.child(ways_out(failure, cx)));
    div()
        .flex()
        .w_full()
        .gap(px(12.0))
        .p(px(16.0))
        .rounded(radius::GROUP)
        .bg(colors.stop_fill)
        .child(icon(IconName::CircleAlert, 18.0, colors.stop_text))
        .child(text)
}

fn ways_out(failure: Failure, cx: &mut Context<SessionPage>) -> Div {
    let switch_model = cx.listener(|page: &mut SessionPage, _: &ClickEvent, _, cx| {
        page.app.update(cx, |app, cx| app.toggle_overlay(Overlay::ModelPicker, cx));
    });
    let open_settings = cx.listener(|page: &mut SessionPage, _: &ClickEvent, _, cx| {
        page.app.update(cx, |app, cx| app.show(Route::Settings, cx));
    });
    let button = |id: &'static str, label: &'static str, style| Button::new(id, label, style).small();
    let row = div().flex().flex_wrap().items_center().gap(px(8.0)).pt(px(8.0));
    // Trying again makes sense only with another model.
    if failure == Failure::NoSuchModel {
        let change = button("switch-model", "Change model", ButtonStyle::Primary).on_click(switch_model);
        return row.child(change).child(continue_button("Try again", ButtonStyle::Secondary, cx));
    }
    row.child(continue_button("Try again", ButtonStyle::Primary, cx))
        .child(button("switch-model", "Switch model", ButtonStyle::Secondary).on_click(switch_model))
        .child(button("open-settings", "Open Settings", ButtonStyle::Link).on_click(open_settings))
}

/// The name, if the current model's provider still has this problem. The user may have switched to
/// another one since.
fn provider_name(app: &AppState, failure: Failure) -> Option<&'static str> {
    let provider = models::provider_of(app.model())?;
    let has_problem = match failure {
        Failure::KeyRejected => app.rejected.contains(provider.id),
        _ => !app.is_connected(provider),
    };
    has_problem.then_some(provider.name)
}

fn stopped_row(
    page: &SessionPage,
    entry: usize,
    seconds: f64,
    is_last: bool,
    cx: &mut Context<SessionPage>,
) -> Div {
    let colors = colors(cx).clone();
    let ended_a_command = page.app.read(cx).session().is_some_and(|session| ended_a_command(session, entry));
    let text = words::stopped_line(seconds, ended_a_command);
    div()
        .flex()
        .items_center()
        .w_full()
        .gap(px(14.0))
        .min_h(px(52.0))
        .px(px(16.0))
        .py(px(10.0))
        .rounded(radius::GROUP)
        .bg(colors.group)
        .child(div().flex_none().size(px(10.0)).rounded(px(2.0)).bg(colors.secondary))
        .child(div().flex_1().min_w_0().text_size(scaled(14.0)).child(text))
        .when(is_last, |row| row.child(continue_button("Continue", ButtonStyle::Secondary, cx)))
}

fn ended_a_command(session: &SessionState, ending: usize) -> bool {
    let before = ending.checked_sub(1).and_then(|entry| session.entries.get(entry));
    matches!(before, Some(Entry::Command(Command { result: Some(CommandResult::Stopped), .. })))
}

/// Goes on with the task. The AI still sees everything that happened before.
fn continue_button(label: &'static str, style: ButtonStyle, cx: &Context<SessionPage>) -> Button {
    let send = cx.listener(|page: &mut SessionPage, _: &ClickEvent, _, cx| {
        page.app.update(cx, |app, cx| app.send(words::CONTINUE, cx));
    });
    Button::new("continue", label, style).small().on_click(send)
}
