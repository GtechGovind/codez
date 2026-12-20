//! How a task ended: the numbers of the turn, the red card, or the stopped row.

use gpui_kit::{AnyElement, ClickEvent, Context, Div, FontWeight, Window, div, prelude::*, px};

use super::{
    state::{Command, CommandResult, Ending, Entry, Failure, SessionState},
    view::SessionPage,
    words,
};
use crate::{
    app::{AppState, Overlay, Route},
    models,
    theme::{
        TextStyles, colors, motion, radius,
        tokens::{scaled, text_size},
    },
    ui::{Button, ButtonStyle, IconName, icon},
};

pub fn ending_row(
    page: &SessionPage,
    entry: usize,
    ending: &Ending,
    window: &mut Window,
    cx: &mut Context<SessionPage>,
) -> AnyElement {
    // What an older ending offers makes no sense any more.
    // Its ways out go once a retry runs. With an open question, the answer is the way on.
    let is_last = page.app.read(cx).session().is_some_and(|session| {
        entry + 1 == session.entries.len() && !session.is_working() && session.open_question().is_none()
    });
    match ending {
        Ending::Done { seconds, commands, cost_usd, .. } => {
            done_line(page, entry, words::done_summary(*seconds, *commands, *cost_usd), window, cx)
                .into_any_element()
        }
        Ending::Stopped { seconds } => stopped_row(page, entry, *seconds, is_last, cx).into_any_element(),
        Ending::Failed { message } => failed_card(page, message, is_last, cx).into_any_element(),
    }
}

/// The numbers of the turn. Only the turn under the mouse shows them, and their room stays, so that nothing
/// moves when they come.
fn done_line(
    page: &SessionPage,
    entry: usize,
    summary: String,
    window: &mut Window,
    cx: &mut Context<SessionPage>,
) -> Div {
    let faint = colors(cx).faint;
    let is_hovered = page.is_turn_hovered(entry, cx);
    let shown = motion::glide(
        (("turn", entry), "numbers"),
        f32::from(u8::from(is_hovered)),
        motion::QUICK,
        window,
        cx,
    );
    div()
        .flex()
        .justify_end()
        .w_full()
        .h(scaled(16.0))
        .my(px(-3.0))
        .opacity(shown)
        .text_size(scaled(text_size::CAPTION))
        .text_color(faint)
        .child(format!("Done {summary}"))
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
        .text_body()
        .line_height(scaled(22.0))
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
        .child(div().pt(px(2.0)).child(icon(IconName::CircleAlert, 18.0, colors.stop_text)))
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
    if matches!(failure, Failure::NoSuchModel | Failure::DayLimit) {
        let change = button("switch-model", "Change model", ButtonStyle::Primary).on_click(switch_model);
        return row.child(change).child(retry_button("Try again", ButtonStyle::Secondary, cx));
    }
    // A key is fixed in Settings first. Trying again before that only fails again.
    if matches!(failure, Failure::NoKey | Failure::KeyRejected) {
        let settings = button("open-settings", "Open Settings", ButtonStyle::Primary).on_click(open_settings);
        return row
            .child(settings)
            .child(retry_button("Try again", ButtonStyle::Secondary, cx))
            .child(button("switch-model", "Switch model", ButtonStyle::Link).on_click(switch_model));
    }
    row.child(retry_button("Try again", ButtonStyle::Primary, cx))
        .child(button("switch-model", "Switch model", ButtonStyle::Secondary).on_click(switch_model))
        .child(button("open-settings", "Open Settings", ButtonStyle::Link).on_click(open_settings))
}

/// The name, if the current model's provider still has this problem. The user may have switched to
/// another one since.
fn provider_name(app: &AppState, failure: Failure) -> Option<&'static str> {
    let provider = models::provider_of(app.model())?;
    let has_problem = match failure {
        // Every provider can run out of credit, so it is the one in use.
        Failure::NoCredit => true,
        // Only the words of OpenRouter are known for this.
        Failure::DayLimit => provider.id == "open_router",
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
        .child(div().flex_none().size(px(10.0)).rounded(px(2.5)).bg(colors.secondary))
        .child(div().flex_1().min_w_0().text_body().child(text))
        .when(is_last, |row| row.child(retry_button("Continue", ButtonStyle::Secondary, cx)))
}

fn ended_a_command(session: &SessionState, ending: usize) -> bool {
    let before = ending.checked_sub(1).and_then(|entry| session.entries.get(entry));
    matches!(before, Some(Entry::Command(Command { result: Some(CommandResult::Stopped), .. })))
}

/// Runs the failed task again from the transcript as it is: the user's message is not sent twice, and no
/// "Continue" is written in their name.
fn retry_button(label: &'static str, style: ButtonStyle, cx: &Context<SessionPage>) -> Button {
    let retry = cx.listener(|page: &mut SessionPage, _: &ClickEvent, _, cx| {
        page.app.update(cx, AppState::retry);
    });
    Button::new("try-again", label, style).small().on_click(retry)
}
