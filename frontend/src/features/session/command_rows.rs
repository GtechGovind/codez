//! The rows of commands, and the row that says the AI is thinking.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, ClipboardItem, Context, Div, FontWeight, HighlightStyle, Hsla,
    SharedString, Stateful, StyledText, base::SelectableText, component::tooltip::Tooltip, div, prelude::*,
    px,
};

use super::{
    check::drawn_check,
    state::{Command, CommandResult, Entry, RunningTask},
    view::{Fold, SessionPage},
    words,
};
use crate::{
    theme::{TextStyles, colors, motion, radius, tokens::scaled},
    ui::{Button, ButtonStyle, IconName, icon, round_button, spinner},
};

/// Longer output and longer code are cut here. The output pane shows all of the output.
const MOST_LINES: usize = 20;
/// How long a finished command shows its check.
const CHECK_TIME: Duration = Duration::from_secs(1);

pub fn command_row(
    page: &SessionPage,
    entry: usize,
    command: &Command,
    cx: &mut Context<SessionPage>,
) -> Div {
    let fold = Fold::Output(entry);
    let line = match &command.result {
        Some(result) => finished_line(page, entry, command, result, cx),
        None => running_line(entry, command, cx),
    };
    let line = line.on_click(cx.listener(move |page, _, _, cx| page.toggle(fold, cx)));
    let details = page.is_open(fold).then(|| details(page, entry, command, cx));
    div().flex().flex_col().w_full().child(line).children(details)
}

fn finished_line(
    page: &SessionPage,
    entry: usize,
    command: &Command,
    result: &CommandResult,
    cx: &mut Context<SessionPage>,
) -> Stateful<Div> {
    let is_open = page.is_open(Fold::Output(entry));
    let lead = if just_finished_well(command) { new_check(entry, cx) } else { chevron(is_open, cx) };
    let colors = colors(cx).clone();
    let timed_out = matches!(result, CommandResult::TimedOut { .. });
    let time = words::time_note(result).map(|time| {
        let time = div().flex_none().child(time);
        if timed_out { time } else { time.text_caption() }
    });
    let failed = words::exit_note(result)
        .map(|note| div().flex_none().text_caption().text_color(colors.stop_text).child(note));
    let (verb, what) = words::deed(command);
    quiet_line(("command", entry), cx)
        .when(timed_out, |line| line.h(px(36.0)).px(px(12.0)).bg(colors.group).text_color(colors.ink))
        .child(lead)
        .child(div().flex_none().child(verb))
        .child(code(what, colors.ink))
        .children(failed)
        .children(time)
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
        .map(|failed| div().flex_none().text_caption().text_color(colors(cx).stop_text).child(failed));
    let deeds = div().min_w_0().truncate().text_caption().child(format!("· {}", words::deeds(&commands)));
    let line = quiet_line(("commands", first), cx)
        .child(chevron(is_open, cx))
        .child(div().flex_none().child(format!("Ran {}", words::commands(commands.len()))))
        .children((!is_open).then_some(deeds))
        .children(failed)
        .on_click(cx.listener(move |page, _, _, cx| page.toggle(fold, cx)));
    let group = div().flex().flex_col().w_full().child(line);
    if !is_open {
        return group;
    }
    let rows = commands.iter().enumerate().map(|(index, command)| {
        let row = command_row(page, first + index, command, cx);
        page.marked(first + index, row, cx)
    });
    group.child(div().flex().flex_col().gap(px(4.0)).pt(px(4.0)).pl(px(20.0)).children(rows))
}

fn running_line(entry: usize, command: &Command, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let seconds = command.started.map_or(0.0, |started| started.elapsed().as_secs_f64());
    let (verb, what) = words::deed(command);
    div()
        .id(("running", entry))
        .flex()
        .items_center()
        .gap(px(10.0))
        .w_full()
        .h(px(34.0))
        .px(px(11.0))
        .rounded(radius::ROW)
        .bg(colors.working_fill)
        .text_color(colors.working_text)
        .cursor_pointer()
        .child(spinner("running", 14.0, colors.working_text))
        .child(div().flex_none().child(verb))
        .child(code(what, colors.working_text))
        .child(div().flex_none().text_code().child(words::clock(seconds)))
}

/// One line that can be clicked.
fn quiet_line(id: (&'static str, usize), cx: &App) -> Stateful<Div> {
    let hovered = colors(cx).ink;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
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

/// Takes the room that is left, so that the time is always at the right edge.
fn code(text: String, color: Hsla) -> Div {
    div().flex_1().min_w_0().truncate().text_code().text_color(color).child(text)
}

fn just_finished_well(command: &Command) -> bool {
    match (command.started, &command.result) {
        (Some(started), Some(CommandResult::Exit { code: 0, seconds })) => {
            started.elapsed().saturating_sub(CHECK_TIME).as_secs_f64() < *seconds
        }
        _ => false,
    }
}

/// What an open row shows: the code, and under it what it printed.
fn details(page: &SessionPage, entry: usize, command: &Command, cx: &mut Context<SessionPage>) -> Div {
    let line = colors(cx).line;
    div()
        .flex()
        .flex_col()
        .w_full()
        .mt(px(4.0))
        .rounded(radius::ROW)
        .bg(colors(cx).group)
        .child(code_block(page, entry, command, cx))
        .child(output_block(page, entry, command, cx).border_t_1().border_color(line))
}

fn code_block(page: &SessionPage, entry: usize, command: &Command, cx: &mut Context<SessionPage>) -> Div {
    let fold = Fold::Code(entry);
    let is_open = page.is_open(fold);
    let code = words::code_of(command);
    let (start, total) = words::first_lines(code, MOST_LINES);
    let shown = if is_open { code } else { start };
    let more = (total > MOST_LINES).then(|| {
        let label = if is_open { "Show less".into() } else { format!("Show all {total} lines") };
        link(("more-code", entry), label).on_click(cx.listener(move |page, _, _, cx| page.toggle(fold, cx)))
    });
    let copied = code.to_owned();
    let copy = round_button(("copy-code", entry), IconName::Copy, cx)
        .absolute()
        .top(px(4.0))
        .right(px(4.0))
        .size(px(26.0))
        .tooltip(|window, cx| Tooltip::new("Copy").build(window, cx))
        .on_click(cx.listener(move |page, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            page.app.update(cx, |app, cx| app.toast_success("Copied", cx));
        }));
    block(cx)
        .relative()
        .pr(px(38.0))
        .child(text(("code", entry), shown))
        .children(more.map(|more| div().flex().child(more)))
        .child(copy)
}

fn output_block(page: &SessionPage, entry: usize, command: &Command, cx: &mut Context<SessionPage>) -> Div {
    let output = command.shown_output();
    // Of an output that is cut in the middle, only the end is whole.
    let output = command.cut().map_or(output, |cut| output[cut.end..].trim_start_matches(['\r', '\n']));
    let (shown, total) = words::last_lines(output, MOST_LINES);
    let note = words::output_note(command, MOST_LINES, total);
    let can_show_more = total > MOST_LINES || command.cut().is_some();
    let place = page.app.read(cx).session().and_then(|session| session.place_of_command(entry));
    let show_all = place.filter(|_| can_show_more).map(|place| {
        link(("show-all", entry), "Show all").on_click(cx.listener(move |page, _, _, cx| {
            page.app.update(cx, |app, cx| app.show_all_output(place, cx));
        }))
    });
    let secondary = colors(cx).secondary;
    let top = note.map(|note| {
        let note = div().text_caption().text_color(secondary).child(note);
        div().flex().flex_wrap().items_center().gap(px(8.0)).child(note).children(show_all)
    });
    block(cx).children(top).when(total > 0, |block| block.child(text(("output", entry), shown)))
}

fn block(cx: &App) -> Div {
    div().flex().flex_col().gap(px(6.0)).w_full().p(px(12.0)).text_color(colors(cx).ink)
}

/// Code that can be selected and copied.
fn text(id: (&'static str, usize), text: &str) -> Div {
    let text = text.replace('\t', "    ");
    div().w_full().min_w_0().text_code().line_height(scaled(19.75)).child(SelectableText::new(id, text))
}

fn link(id: (&'static str, usize), label: impl Into<SharedString>) -> Button {
    Button::new(id, label, ButtonStyle::Link).small()
}

/// Shows that we wait for the AI, that it writes a command, or when a failed request is sent again.
pub fn thinking_row(task: &RunningTask, now: Instant, cx: &App) -> Div {
    let secondary = colors(cx).secondary;
    let row = div().flex().items_center().gap(px(6.0)).h(px(26.0)).text_color(secondary);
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
