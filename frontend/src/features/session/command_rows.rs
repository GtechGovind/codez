//! The lines about commands, and the one that says the AI is thinking. The commands themselves and what
//! they printed are in the side panel: a click on a line shows them there.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Context, Div, FontWeight, HighlightStyle, Hsla, Stateful,
    StyledText, div, prelude::*, px,
};

use super::{
    check::drawn_check,
    hints::{self, Line, deed},
    state::{Command, CommandResult, Entry, NOTICE_TIME, RunningTask},
    view::SessionPage,
    words,
};
use crate::{
    features::output::state::lines_text,
    theme::{
        TextStyles, colors, mix, motion,
        tokens::{CODE_FONT, scaled},
    },
    ui::{IconName, icon, spinner},
};

/// How long a finished command shows its check.
const CHECK_TIME: Duration = Duration::from_secs(1);

pub fn command_row(
    page: &SessionPage,
    entry: usize,
    command: &Command,
    cx: &mut Context<SessionPage>,
) -> Div {
    let line = hints::line(command);
    // The Files tab has the file, if this command wrote one.
    let file = deed(command).filter(|words| hints::Deed::of(words).is_file());
    let file = file.and_then(|words| words.what.last().cloned());
    let open = cx.listener(move |page, _, _, cx| page.show_commands(entry..entry + 1, file.clone(), cx));
    let Some(result) = &command.result else {
        return row(running_line(entry, command, line, cx).on_click(open));
    };
    let lead = match just_finished_well(command) {
        true => new_check(entry, cx),
        false if line.hint == "tests" && matches!(result, CommandResult::Exit { code: 0, .. }) => {
            icon(IconName::Check, 12.0, colors(cx).done).into_any_element()
        }
        false => icon(line.icon, 14.0, colors(cx).secondary).into_any_element(),
    };
    let end = line.lines.map(lines_text).or_else(|| words::time_note(result));
    let parts = Parts { lead, title: line.title, hint: line.hint, failed: words::exit_note(result), end };
    let is_timed_out = matches!(result, CommandResult::TimedOut { .. });
    row(finished_line(("command", entry), parts, page.is_shown(entry), is_timed_out, cx).on_click(open))
}

/// Several finished commands in a row.
pub fn group_row(
    page: &SessionPage,
    range: Range<usize>,
    entries: &[Entry],
    cx: &mut Context<SessionPage>,
) -> Div {
    let commands: Vec<&Command> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Command(command) => Some(command),
            _ => None,
        })
        .collect();
    let Line { icon: name, title, hint, .. } = hints::group_line(&commands);
    let lead = icon(name, 14.0, colors(cx).secondary).into_any_element();
    let parts = Parts { lead, title, hint, failed: words::failed_count(&commands), end: None };
    let (id, is_shown) = (("commands", range.start), page.is_shown(range.start));
    let open = cx.listener(move |page, _, _, cx| page.show_commands(range.clone(), None, cx));
    row(finished_line(id, parts, is_shown, false, cx).on_click(open))
}

fn row(line: impl IntoElement) -> Div {
    div().flex().flex_col().w_full().child(line)
}

/// What stands in a line, from the left to the right.
struct Parts {
    lead: AnyElement,
    title: String,
    hint: String,
    failed: Option<String>,
    end: Option<String>,
}

/// `is_shown`: the side panel shows this command.
fn finished_line(
    id: (&'static str, usize),
    parts: Parts,
    is_shown: bool,
    is_timed_out: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.ink;
    let small = |text: String| div().flex_none().text_size(scaled(13.0)).child(text);
    let lead = div().flex().flex_none().items_center().justify_center().w(px(14.0)).child(parts.lead);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(px(25.0))
        .text_body()
        .text_color(colors.secondary)
        .cursor_pointer()
        .hover(move |line| line.text_color(hovered))
        .map(|line| match (is_shown, is_timed_out) {
            (false, false) => line,
            _ => line
                .h(px(34.0))
                .mx(px(-12.0))
                // The rows around it stay where they are.
                .my(px(-4.5))
                .px(px(12.0))
                .rounded(px(9.0))
                .bg(if is_shown { colors.fill } else { colors.group })
                .text_color(colors.ink),
        })
        .child(lead)
        .child(div().flex_none().child(parts.title))
        .child(hint(parts.hint))
        .children(parts.failed.map(|failed| small(failed).text_color(colors.stop_text)))
        .children(parts.end.map(small))
}

/// A command that just started looks like a finished one. The signs that it runs fade in when it takes
/// longer, because most commands are so fast that they would only flash.
fn running_line(entry: usize, command: &Command, line: Line, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let hovered = colors.ink;
    let time = command.started.map(|started| started.elapsed()).unwrap_or(NOTICE_TIME + motion::STANDARD);
    let shown = time.saturating_sub(NOTICE_TIME).as_secs_f32() / motion::STANDARD.as_secs_f32();
    let shown = motion::ease(shown.min(1.0));
    let clock = words::clock(time.as_secs_f64());
    let clock = div().flex_none().text_size(scaled(13.0)).font_family(CODE_FONT).child(clock);
    let lead = div()
        .relative()
        .flex()
        .flex_none()
        .child(div().opacity(1.0 - shown).child(icon(line.icon, 14.0, colors.secondary)))
        // It turns from the start, and so every frame is drawn while the colours change.
        .child(div().absolute().inset_0().opacity(shown).child(spinner(
            "running",
            14.0,
            colors.working_text,
        )));
    div()
        .id(("running", entry))
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(px(34.0))
        .mx(px(-12.0))
        // As high as a finished line, so nothing moves when it ends.
        .my(px(-4.5))
        .px(px(12.0))
        .rounded(px(9.0))
        .bg(colors.working_fill.opacity(shown))
        .text_body()
        .text_color(mix(colors.secondary, colors.working_text, shown))
        .cursor_pointer()
        .hover(move |line| line.text_color(hovered))
        .child(lead)
        .child(div().flex_none().child(line.title))
        .child(hint(line.hint))
        .child(clock.opacity(shown))
}

/// Takes the room that is left, so that the time is always at the right edge.
fn hint(text: String) -> Div {
    let hint = div().flex_1().min_w_0().truncate().text_size(scaled(13.0));
    hint.when(!text.is_empty(), |hint| hint.child(format!("· {text}")))
}

fn new_check(entry: usize, cx: &App) -> AnyElement {
    let animation = Animation::new(motion::STANDARD).with_easing(motion::spring);
    drawn_check(("check", entry), 12.0, colors(cx).done, animation).into_any_element()
}

fn just_finished_well(command: &Command) -> bool {
    match (command.started, &command.result) {
        (Some(started), Some(CommandResult::Exit { code: 0, seconds })) => {
            started.elapsed().saturating_sub(CHECK_TIME).as_secs_f64() < *seconds
        }
        _ => false,
    }
}

/// Shows that we wait for the AI, that it writes a command, or when a failed request is sent again.
pub fn thinking_row(task: &RunningTask, now: Instant, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let row = div().flex().items_center().gap(px(6.0)).h(px(25.0)).text_body().text_color(secondary);
    if let Some(retry) = &task.retry {
        let seconds = retry.at.saturating_duration_since(now).as_secs_f64().ceil();
        let reason = div().min_w_0().truncate().child(words::failure_reason(&retry.reason));
        return row.child(reason).child(div().flex_none().child(format!("Trying again in {seconds} s")));
    }
    let shimmer = Animation::new(motion::SHIMMER).repeat_synced();
    let words = div().font_weight(FontWeight::MEDIUM);
    if task.command_characters > 0 {
        let text = words::writing_command(task.command_characters);
        // The text changes all the time, so the animation must not depend on it.
        return row.child(words.with_animation("writing", shimmer, move |words, t| {
            words.child(shimmering(&text, t, secondary))
        }));
    }
    let word = words
        .with_animation("thinking", shimmer, move |word, t| word.child(shimmering("Thinking", t, secondary)));
    let seconds = now.saturating_duration_since(task.waiting_since).as_secs();
    row.child(word).when(seconds > 0, |row| row.child(format!("· {seconds} s")))
}

/// A lighter band goes across the letters. At the start of the loop it is still outside.
fn shimmering(text: &str, t: f32, color: Hsla) -> StyledText {
    const BAND: f32 = 0.3;
    let middle = t * (1.0 + 2.0 * BAND) - BAND;
    let length = text.len();
    let letters = (0..length).map(move |letter| {
        let distance = ((letter as f32 + 0.5) / length as f32 - middle).abs();
        let strength = (1.0 - distance / BAND).max(0.0);
        let color = Some(color.opacity(1.0 - 0.65 * strength));
        (letter..letter + 1, HighlightStyle { color, ..HighlightStyle::default() })
    });
    StyledText::new(text.to_owned()).with_highlights(letters)
}
