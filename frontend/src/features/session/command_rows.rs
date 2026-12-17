//! The rows of commands, and the row that says the AI is thinking.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Context, Div, FontWeight, HighlightStyle, Hsla, Stateful,
    StyledText, div, prelude::*, px,
};

use super::{
    check::drawn_check,
    state::{Command, CommandResult, Entry, Retry},
    view::{Fold, SessionPage},
    words,
};
use crate::{
    theme::{TextStyles, colors, motion, radius},
    ui::{IconName, icon, spinner},
};

/// Longer output is cut here. The output pane shows all of it.
const MOST_LINES: usize = 20;
/// How long a finished command shows its check.
const CHECK_TIME: Duration = Duration::from_secs(1);

pub fn command_row(
    page: &SessionPage,
    entry: usize,
    command: &Command,
    cx: &mut Context<SessionPage>,
) -> Div {
    let Some(result) = &command.result else { return running_row(command, cx) };
    let fold = Fold::Output(entry);
    let is_open = page.is_open(fold);
    let lead = if just_finished_well(command) { new_check(entry, cx) } else { chevron(is_open, cx) };
    let colors = colors(cx).clone();
    let timed_out = matches!(result, CommandResult::TimedOut { .. });
    let time = words::time_note(result).map(|time| {
        let time = div().flex_none().child(time);
        if timed_out { time } else { time.text_caption() }
    });
    let failed = words::exit_note(result)
        .map(|note| div().flex_none().text_caption().text_color(colors.stop_text).child(note));
    let line = quiet_line(("command", entry), cx)
        .when(timed_out, |line| line.h(px(36.0)).px(px(12.0)).bg(colors.group).text_color(colors.ink))
        .child(lead)
        .child(div().flex_none().child(words::verb(result)))
        .child(code(&command.text, colors.ink))
        .children(time)
        .children(failed)
        .on_click(cx.listener(move |page, _, _, cx| page.toggle(fold, cx)));
    let output = is_open.then(|| output_block(&command.output, cx));
    div().flex().flex_col().w_full().child(line).children(output)
}

/// Several finished commands in a row.
pub fn group_row(page: &SessionPage, first: usize, entries: &[Entry], cx: &mut Context<SessionPage>) -> Div {
    let fold = Fold::Group(first);
    let is_open = page.is_open(fold);
    let commands: Vec<&Command> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Command(command) => Some(command),
            _ => None,
        })
        .collect();
    let failed = words::failed_count(&commands)
        .map(|failed| div().text_caption().text_color(colors(cx).stop_text).child(failed));
    let line = quiet_line(("commands", first), cx)
        .child(chevron(is_open, cx))
        .child(format!("Ran {}", words::commands(commands.len())))
        .children(failed)
        .on_click(cx.listener(move |page, _, _, cx| page.toggle(fold, cx)));
    let group = div().flex().flex_col().w_full().child(line);
    if !is_open {
        return group;
    }
    let rows =
        commands.iter().enumerate().map(|(index, command)| command_row(page, first + index, command, cx));
    group.child(div().flex().flex_col().gap(px(4.0)).pt(px(4.0)).pl(px(20.0)).children(rows))
}

fn running_row(command: &Command, cx: &App) -> Div {
    let colors = colors(cx);
    let seconds = command.started.map_or(0.0, |started| started.elapsed().as_secs_f64());
    let row = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .min_w_0()
        .h(px(34.0))
        .px(px(11.0))
        .rounded(radius::ROW)
        .bg(colors.working_fill)
        .text_color(colors.working_text)
        .child(spinner("running", 14.0, colors.working_text))
        .child(div().flex_none().child("Running"))
        .child(code(&command.text, colors.working_text))
        .child(div().flex_none().text_code().child(words::clock(seconds)));
    div().flex().w_full().child(row)
}

/// One line that can be clicked.
fn quiet_line(id: (&'static str, usize), cx: &App) -> Stateful<Div> {
    let hovered = colors(cx).ink;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .max_w_full()
        .h(px(26.0))
        .rounded(radius::ROW)
        .text_color(colors(cx).secondary)
        .cursor_pointer()
        .hover(move |line| line.text_color(hovered))
}

fn chevron(is_open: bool, cx: &App) -> AnyElement {
    let name = if is_open { IconName::ChevronDown } else { IconName::ChevronRight };
    icon(name, 12.0, colors(cx).secondary).into_any_element()
}

fn new_check(entry: usize, cx: &App) -> AnyElement {
    let animation = Animation::new(motion::STANDARD).with_easing(motion::spring);
    drawn_check(("check", entry), 12.0, colors(cx).done, animation).into_any_element()
}

fn code(command: &str, color: Hsla) -> Div {
    div().min_w_0().truncate().text_code().text_color(color).child(words::first_line(command))
}

fn just_finished_well(command: &Command) -> bool {
    match (command.started, &command.result) {
        (Some(started), Some(CommandResult::Exit { code: 0, seconds })) => {
            started.elapsed().saturating_sub(CHECK_TIME).as_secs_f64() < *seconds
        }
        _ => false,
    }
}

fn output_block(output: &str, cx: &App) -> Div {
    let colors = colors(cx);
    let (shown, total) = words::last_lines(output, MOST_LINES);
    let note = match total {
        0 => Some("No output".to_owned()),
        _ if total > MOST_LINES => {
            Some(format!("The last {MOST_LINES} of {total} lines. The output pane shows all."))
        }
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .mt(px(4.0))
        .p(px(12.0))
        .rounded(radius::ROW)
        .bg(colors.group)
        .children(note.map(|note| div().text_caption().text_color(colors.secondary).child(note)))
        .when(total > 0, |block| {
            block.child(div().w_full().text_code().text_color(colors.ink).child(shown.to_owned()))
        })
}

/// Shows that we wait for the AI, or when a failed request is sent again.
pub fn thinking_row(since: Instant, retry: Option<&Retry>, now: Instant, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let row = div().flex().items_center().gap(px(6.0)).h(px(26.0)).text_color(secondary);
    if let Some(retry) = retry {
        let seconds = retry.at.saturating_duration_since(now).as_secs_f64().ceil();
        let reason = div().min_w_0().truncate().child(words::failure_reason(&retry.reason));
        return row.child(reason).child(div().flex_none().child(format!("Trying again in {seconds} s")));
    }
    let shimmer = Animation::new(motion::SHIMMER).repeat_synced();
    let word = div().font_weight(FontWeight::MEDIUM);
    let word = word.with_animation("thinking", shimmer, move |word, t| word.child(shimmering(t, secondary)));
    let seconds = now.saturating_duration_since(since).as_secs();
    row.child(word).when(seconds > 0, |row| row.child(format!("· {seconds} s")))
}

/// A lighter band goes across the letters. At the start of the loop it is still outside.
fn shimmering(t: f32, color: Hsla) -> StyledText {
    const WORD: &str = "Thinking";
    const BAND: f32 = 0.3;
    let middle = t * (1.0 + 2.0 * BAND) - BAND;
    let letters = (0..WORD.len()).map(|letter| {
        let distance = ((letter as f32 + 0.5) / WORD.len() as f32 - middle).abs();
        let strength = (1.0 - distance / BAND).max(0.0);
        let color = Some(color.opacity(1.0 - 0.65 * strength));
        (letter..letter + 1, HighlightStyle { color, ..HighlightStyle::default() })
    });
    StyledText::new(WORD).with_highlights(letters)
}
