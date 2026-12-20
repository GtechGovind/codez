//! The lines about commands. A line of several commands opens in place; the commands themselves and what
//! they printed are in the side panel, where a click on a command shows them.

use std::{ops::Range, path::Path, time::Duration};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Context, Div, HighlightStyle, Hsla, Stateful, StyledText,
    Window, div, prelude::*, px,
};

use super::{
    check::check_at,
    hints::{self, Line, deed},
    state::{Command, CommandResult, Entry, NOTICE_TIME, SessionState},
    view::SessionPage,
    words,
};
use crate::{
    features::output::state::{lines_text, paths_of},
    theme::{
        TextStyles, colors, mix, motion,
        tokens::{CODE_FONT, scaled, text_size},
    },
    ui::{Chevron, IconName, icon},
};

/// The last lines of what a failed command printed, below it in an opened group.
const ERROR_LINES: usize = 2;

/// How long a finished command shows its check.
const CHECK_TIME: Duration = Duration::from_secs(1);

/// The line of the command at this entry. It reads the command in the session, so that no frame copies it.
pub fn command_row(
    page: &SessionPage,
    entry: usize,
    window: &mut Window,
    cx: &mut Context<SessionPage>,
) -> Option<Div> {
    let running = {
        let session = page.app.read(cx).session()?;
        let Entry::Command(command) = session.entries.get(entry)? else { return None };
        command.result.is_none().then(|| running_parts(command, window, cx))
    };
    if let Some((text, time, glow)) = running {
        let line = running_line(("command", entry), text, time, glow, cx);
        let open = cx.listener(move |page, _, _, cx| page.show_commands(entry..entry + 1, None, cx));
        return Some(row(line.on_click(open)));
    }
    let (parts, look, file) = {
        let session = page.app.read(cx).session()?;
        let Entry::Command(command) = session.entries.get(entry)? else { return None };
        command_parts(page, entry, command, &session.info.folder, window, cx)
    };
    let open = cx.listener(move |page, _, _, cx| page.show_commands(entry..entry + 1, file.clone(), cx));
    Some(row(command_line(("command", entry), parts, look, window, cx).on_click(open)))
}

/// What the line of a running command says, how long it runs, and how much that shows.
fn running_parts(command: &Command, window: &Window, cx: &App) -> (String, String, f32) {
    let line = hints::line(command);
    let text = match line.hint.is_empty() {
        true => line.title,
        false => format!("{} · {}", line.title, line.hint),
    };
    let time = command.started.map_or(NOTICE_TIME, |started| started.elapsed());
    (text, words::clock(time.as_secs_f64()), glow(command, window, cx))
}

/// A quiet grey line, with a lighter band that goes across its words, and the time at the right.
fn running_line(id: (&'static str, usize), text: String, time: String, glow: f32, cx: &App) -> Stateful<Div> {
    let colors = colors(cx);
    let (secondary, band) = (colors.secondary, mix(colors.secondary, colors.ink, 0.7));
    let words = match cx.reduce_motion() {
        true => div().child(text).into_any_element(),
        false => {
            let shimmer = Animation::new(motion::SHIMMER).repeat_synced();
            div()
                .with_animation(id, shimmer, move |words, t| {
                    words.child(shimmering(&text, t, secondary, band))
                })
                .into_any_element()
        }
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(scaled(25.0))
        .text_body()
        .text_color(secondary)
        .cursor_pointer()
        .child(div().flex_1().min_w_0().truncate().child(words))
        .child(
            div()
                .flex_none()
                .font_family(CODE_FONT)
                .text_size(scaled(text_size::CAPTION))
                .text_color(colors.faint)
                .opacity(glow)
                .child(time),
        )
}

/// A lighter band goes across the letters. At the start of the loop it is still outside.
fn shimmering(text: &str, t: f32, color: Hsla, band: Hsla) -> StyledText {
    const WIDTH: f32 = 0.3;
    let middle = t * (1.0 + 2.0 * WIDTH) - WIDTH;
    let length = text.len();
    let letters = text.char_indices().map(move |(start, letter)| {
        let distance = ((start as f32 + 0.5) / length as f32 - middle).abs();
        let strength = (1.0 - distance / WIDTH).max(0.0);
        let color = Some(mix(color, band, strength));
        (start..start + letter.len_utf8(), HighlightStyle { color, ..HighlightStyle::default() })
    });
    StyledText::new(text.to_owned()).with_highlights(letters)
}

/// What the line of a command shows, and the file that it wrote.
fn command_parts(
    page: &SessionPage,
    entry: usize,
    command: &Command,
    folder: &Path,
    window: &Window,
    cx: &App,
) -> (Parts, Look, Option<String>) {
    let line = hints::line(command);
    // The Files tab has the file, if this command wrote one. It finds it by its full path, because after
    // a `cd` two files can have the same name.
    let file = deed(command)
        .filter(|words| hints::Deed::of(words).is_file())
        .and_then(|words| paths_of(folder, &words).pop().map(|path| path.display().to_string()));
    let result = command.result.as_ref();
    let end = line.lines.map(lines_text).or_else(|| result.and_then(words::time_note));
    let (lead, failed, end) =
        (lead(command, &line, window, cx), result.and_then(words::exit_note), end.map(small));
    let is_timed_out = matches!(command.result, Some(CommandResult::TimedOut { .. }));
    let look = Look { is_shown: page.is_shown(entry, cx), is_timed_out };
    (Parts { lead, title: line.title, hint: line.hint, failed, end }, look, file)
}

/// Several finished commands in a row: one quiet line, which opens in place into a card with a row for each.
pub fn group_row(page: &SessionPage, range: Range<usize>, cx: &mut Context<SessionPage>) -> Option<Div> {
    let first = range.start;
    let is_open = page.is_open_group(first);
    let (title, failed, steps) = {
        let session = page.app.read(cx).session()?;
        let entries = session.entries.get(range.clone())?;
        let commands: Vec<(usize, &Command)> = (first..)
            .zip(entries)
            .filter_map(|(entry, shown)| match shown {
                Entry::Command(command) => Some((entry, command)),
                _ => None,
            })
            .collect();
        let only_commands: Vec<&Command> = commands.iter().map(|(_, command)| *command).collect();
        let title = hints::group_line(&only_commands).title;
        let steps = match is_open {
            true => {
                commands.iter().map(|(entry, command)| Step::of(page, *entry, command, session, cx)).collect()
            }
            false => Vec::new(),
        };
        (title, words::failed_count(&only_commands), steps)
    };
    let colors = colors(cx).clone();
    let toggle = cx.listener(move |page, _, _, cx| page.toggle_group(first, cx));
    let line = div()
        .id(("commands", first))
        .flex()
        .items_center()
        .gap(px(5.0))
        .h(scaled(25.0))
        .text_body()
        .text_color(colors.secondary)
        .cursor_pointer()
        .hover(move |line| line.text_color(colors.ink))
        .child(div().flex_none().child(title))
        .children(
            failed.map(|failed| div().flex_none().text_color(colors.stop_text).child(format!("({failed})"))),
        )
        .child(Chevron::new(("commands-chevron", first), !is_open, 12.0, colors.secondary))
        .on_click(toggle);
    let card = is_open.then(|| {
        let rows = steps.into_iter().enumerate().map(|(index, step)| step.render(index > 0, cx));
        div()
            .flex()
            .flex_col()
            .w_full()
            .mt(px(6.0))
            .mb(px(4.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(colors.line)
            .bg(colors.group)
            .overflow_hidden()
            .children(rows)
    });
    Some(row(line).children(card))
}

/// One command in an opened group.
struct Step {
    entry: usize,
    title: String,
    /// How long it took.
    time: Option<String>,
    /// The command and the last lines that it printed, if it failed.
    failure: Option<(String, Vec<String>)>,
    file: Option<String>,
    /// The side panel shows it.
    is_shown: bool,
}

impl Step {
    fn of(page: &SessionPage, entry: usize, command: &Command, session: &SessionState, cx: &App) -> Self {
        let went_well = matches!(command.result, Some(CommandResult::Exit { code: 0, .. }));
        let failure = (!went_well).then(|| {
            let text = command.text.lines().next().unwrap_or_default().to_owned();
            let lines = command.output.lines().map(str::trim_end).filter(|line| !line.trim().is_empty());
            let mut last: Vec<String> = lines.rev().take(ERROR_LINES).map(str::to_owned).collect();
            last.reverse();
            (text, last)
        });
        let file = deed(command)
            .filter(|words| hints::Deed::of(words).is_file())
            .and_then(|words| paths_of(&session.info.folder, &words).pop())
            .map(|path| path.display().to_string());
        Self {
            entry,
            title: hints::step_title(command),
            time: command.result.as_ref().and_then(words::time_note),
            failure,
            file,
            is_shown: page.is_shown(entry, cx),
        }
    }

    /// A click shows the command in the side panel.
    fn render(self, has_line_above: bool, cx: &mut Context<SessionPage>) -> Stateful<Div> {
        let colors = colors(cx).clone();
        let Self { entry, title, time, failure, file, is_shown } = self;
        let end = match &failure {
            Some(_) => {
                div().flex_none().text_size(scaled(13.0)).text_color(colors.stop_text).child("Failed ›")
            }
            None => div()
                .flex_none()
                .text_size(scaled(text_size::CAPTION))
                .text_color(colors.faint)
                .children(time),
        };
        let line = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .h(scaled(36.0))
            .text_body()
            .child(div().flex_1().min_w_0().truncate().child(title))
            .child(end);
        let code = failure.map(|(text, last)| {
            let lines =
                last.into_iter().map(|line| div().truncate().text_color(colors.stop_text).child(line));
            div()
                .flex()
                .flex_col()
                .mb(px(10.0))
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(colors.sheet)
                .text_code()
                .line_height(scaled(20.0))
                .child(div().truncate().text_color(colors.soft).child(format!("$ {text}")))
                .children(lines)
        });
        let open = cx.listener(move |page, _, _, cx| page.show_commands(entry..entry + 1, file.clone(), cx));
        let (hovered, shown) = (colors.fill.opacity(0.5), colors.fill);
        div()
            .id(("step", entry))
            .flex()
            .flex_col()
            .px(px(14.0))
            .text_color(colors.secondary)
            .when(has_line_above, |step| step.border_t_1().border_color(colors.line))
            .when(is_shown, |step| step.bg(shown))
            .cursor_pointer()
            .hover(move |step| step.bg(hovered))
            .child(line)
            .children(code)
            .on_click(open)
    }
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
    end: Option<Div>,
}

struct Look {
    /// The side panel shows this command.
    is_shown: bool,
    is_timed_out: bool,
}

/// How much the time of a running command shows. Most commands are so fast that it would only flash, so
/// it fades in when one takes longer.
fn glow(command: &Command, window: &Window, cx: &App) -> f32 {
    let Some(started) = command.started else { return 1.0 };
    // The time goes on, also when the words do not shimmer.
    window.request_animation_frame();
    let noticed = started.elapsed().saturating_sub(NOTICE_TIME);
    match cx.reduce_motion() {
        true => f32::from(u8::from(!noticed.is_zero())),
        false => motion::ease((noticed.as_secs_f32() / motion::STANDARD.as_secs_f32()).min(1.0)),
    }
}

fn command_line(
    id: (&'static str, usize),
    parts: Parts,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colors = colors(cx).clone();
    let Look { is_shown, is_timed_out } = look;
    let (background, text) = match (is_shown, is_timed_out) {
        (true, _) => (colors.fill, colors.ink),
        (false, true) => (colors.group, colors.ink),
        (false, false) => (colors.sheet.opacity(0.0), colors.secondary),
    };
    let background = motion::glide_color((id, "background"), background, motion::QUICK, window, cx);
    let text = motion::glide_color((id, "text"), text, motion::QUICK, window, cx);
    let (hovered, pressed) = match is_shown || is_timed_out {
        true => (mix(colors.fill, colors.line, 0.5), colors.line),
        false => (background, colors.group),
    };
    let lead = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        // As large as its icon, which grows with the text.
        .size(scaled(14.0))
        .child(parts.lead);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(scaled(34.0))
        .mx(px(-12.0))
        // It takes the room of the text alone, so nothing moves when the background comes.
        .my(px(-4.5))
        .px(px(12.0))
        .rounded(px(9.0))
        .bg(background)
        .text_body()
        .text_color(text)
        .cursor_pointer()
        .hover(move |line| line.text_color(colors.ink).bg(hovered))
        .active(move |line| line.bg(pressed))
        .child(lead)
        .child(div().flex_none().child(parts.title))
        .child(hint(parts.hint))
        .children(parts.failed.map(|failed| small(failed).text_color(colors.stop_text)))
        .children(parts.end)
}

/// At the right end of a line.
fn small(text: String) -> Div {
    div().flex_none().text_size(scaled(13.0)).child(text)
}

/// Takes the room that is left, so that the time is always at the right edge.
/// The dot has the same room on both sides.
fn hint(text: String) -> Div {
    let hint = div().flex().flex_1().min_w_0().gap(px(5.0)).text_size(scaled(13.0));
    hint.when(!text.is_empty(), |hint| {
        hint.ml(px(-4.0))
            .child(div().flex_none().child("·"))
            .child(div().flex_1().min_w_0().truncate().child(text))
    })
}

/// The icon of a finished command. First it is a check that draws itself, if the command went well and
/// ran long enough to be seen: after a quick one the check would only flash.
fn lead(command: &Command, line: &Line, window: &Window, cx: &App) -> AnyElement {
    let colors = colors(cx);
    let went_well = matches!(command.result, Some(CommandResult::Exit { code: 0, .. }));
    let icon = match line.hint == "tests" && went_well {
        true => icon(IconName::Check, 12.0, colors.done),
        false => icon(line.icon, 14.0, colors.secondary),
    };
    let was_seen =
        command.started.zip(command.ended).filter(|(started, ended)| *ended - *started > NOTICE_TIME);
    let Some((_, ended)) = was_seen.filter(|_| went_well) else { return icon.into_any_element() };
    let shown = motion::ease(motion::passed(ended + CHECK_TIME, motion::STANDARD, window, cx));
    if shown == 1.0 {
        return icon.into_any_element();
    }
    let drawn = motion::spring(motion::passed(ended, motion::STANDARD, window, cx));
    let check = div().absolute().inset_0().flex().items_center().justify_center();
    let check = check.opacity(1.0 - shown).child(check_at(12.0, colors.done, drawn));
    let place = div().relative().flex().items_center().justify_center().size(px(14.0));
    place.child(div().opacity(shown).child(icon)).child(check).into_any_element()
}
