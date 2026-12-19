//! The lines about commands. The commands themselves and what they printed are in the side panel: a click
//! on a line shows them there.

use std::{
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

use gpui_kit::{AnyElement, App, Context, Div, Stateful, Window, div, prelude::*, px};

use super::{
    check::check_at,
    hints::{self, Line, deed},
    state::{Command, CommandResult, Entry, NOTICE_TIME, Row, SessionState},
    view::SessionPage,
    words,
};
use crate::{
    features::output::state::{lines_text, paths_of},
    theme::{
        TextStyles, colors, mix, motion,
        tokens::{CODE_FONT, scaled},
    },
    ui::{IconName, icon, spinner},
};

/// How long a finished command shows its check.
const CHECK_TIME: Duration = Duration::from_secs(1);

/// The line of the command at this entry. It reads the command in the session, so that no frame copies it.
pub fn command_row(
    page: &SessionPage,
    entry: usize,
    window: &mut Window,
    cx: &mut Context<SessionPage>,
) -> Option<Div> {
    let (parts, look, file) = {
        let session = page.app.read(cx).session()?;
        let Entry::Command(command) = session.entries.get(entry)? else { return None };
        command_parts(page, entry, command, &session.info.folder, window, cx)
    };
    let open = cx.listener(move |page, _, _, cx| page.show_commands(entry..entry + 1, file.clone(), cx));
    Some(row(command_line(("command", entry), parts, look, window, cx).on_click(open)))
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
    let glow = glow(command, window, cx);
    let (lead, failed, end) = match &command.result {
        None => {
            (icon(line.icon, 14.0, colors(cx).secondary).into_any_element(), None, Some(clock(command, glow)))
        }
        Some(result) => {
            let end = line.lines.map(lines_text).or_else(|| words::time_note(result));
            (lead(command, &line, window, cx), words::exit_note(result), end.map(small))
        }
    };
    let is_timed_out = matches!(command.result, Some(CommandResult::TimedOut { .. }));
    let look =
        Look { glow, is_running: command.result.is_none(), is_shown: page.is_shown(entry, cx), is_timed_out };
    (Parts { lead, title: line.title, hint: line.hint, failed, end }, look, file)
}

/// Several finished commands in a row.
pub fn group_row(
    page: &SessionPage,
    range: Range<usize>,
    window: &mut Window,
    cx: &mut Context<SessionPage>,
) -> Option<Div> {
    let parts = {
        let entries = page.app.read(cx).session()?.entries.get(range.clone())?;
        let commands: Vec<&Command> = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Command(command) => Some(command),
                _ => None,
            })
            .collect();
        let Line { icon: name, title, hint, .. } = hints::group_line(&commands);
        let lead = icon(name, 14.0, colors(cx).secondary).into_any_element();
        Parts { lead, title, hint, failed: words::failed_count(&commands), end: None }
    };
    let look = Look { is_shown: page.is_shown(range.start, cx), ..Look::default() };
    let id = ("commands", range.start);
    let open = cx.listener(move |page, _, _, cx| page.show_commands(range.clone(), None, cx));
    Some(row(command_line(id, parts, look, window, cx).on_click(open)))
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

#[derive(Default)]
struct Look {
    /// How much it looks like a running command, from 0 to 1.
    glow: f32,
    is_running: bool,
    /// The side panel shows this command.
    is_shown: bool,
    is_timed_out: bool,
}

/// A command that just started looks like a finished one. The signs that it runs fade in when it takes
/// longer, because most commands are so fast that they would only flash. When it ends they fade out.
fn glow(command: &Command, window: &Window, cx: &App) -> f32 {
    let Some(started) = command.started else {
        return if command.result.is_none() { 1.0 } else { 0.0 };
    };
    let ended = command.ended.unwrap_or_else(Instant::now);
    let noticed = ended.saturating_duration_since(started).saturating_sub(NOTICE_TIME);
    let glow = motion::ease((noticed.as_secs_f32() / motion::STANDARD.as_secs_f32()).min(1.0));
    match command.ended {
        Some(ended) if glow > 0.0 => {
            glow * (1.0 - motion::ease(motion::passed(ended, motion::STANDARD, window, cx)))
        }
        _ => glow,
    }
}

/// A command that ended can go into the line above, and then "Thinking" stands in its place. There its
/// colour fades out too.
pub fn last_glow(session: &SessionState, above: Option<&Row>, window: &Window, cx: &App) -> Option<Div> {
    let Some(Row::Commands(range)) = above else { return None };
    let Entry::Command(last) = session.entries.get(range.end - 1)? else { return None };
    let glow = glow(last, window, cx);
    let place = div().absolute().left(px(-12.0)).right(px(-12.0)).top(px(-4.5)).bottom(px(-4.5));
    (glow > 0.0).then(|| place.rounded(px(9.0)).bg(colors(cx).working_fill.opacity(glow)))
}

fn command_line(
    id: (&'static str, usize),
    parts: Parts,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let colors = colors(cx).clone();
    let Look { glow, is_running, is_shown, is_timed_out } = look;
    let (background, text) = match (is_shown, is_timed_out) {
        (true, _) => (colors.fill, colors.ink),
        (false, true) => (colors.group, colors.ink),
        (false, false) => (colors.sheet.opacity(0.0), colors.secondary),
    };
    let background = motion::glide_color((id, "background"), background, motion::QUICK, window, cx);
    let text = motion::glide_color((id, "text"), text, motion::QUICK, window, cx);
    let (hovered, pressed) = match (glow > 0.0, is_shown || is_timed_out) {
        (true, _) => {
            (mix(colors.working_fill, colors.working, 0.08), mix(colors.working_fill, colors.working, 0.16))
        }
        (false, true) => (mix(colors.fill, colors.line, 0.5), colors.line),
        (false, false) => (background, colors.group),
    };
    // It turns from the start, and so every frame is drawn while the colours change.
    let spins = is_running || glow > 0.0;
    let spinner = spins.then(|| {
        div().absolute().inset_0().opacity(glow).child(spinner("running", 14.0, colors.working_text))
    });
    let lead = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        // As large as its icon, which grows with the text.
        .size(scaled(14.0))
        .child(div().opacity(1.0 - glow).child(parts.lead))
        .children(spinner);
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
        .bg(mix(background, colors.working_fill, glow))
        .text_body()
        .text_color(mix(text, colors.working_text, glow))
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

/// How long it runs.
fn clock(command: &Command, glow: f32) -> Div {
    let time = command.started.map_or(NOTICE_TIME, |started| started.elapsed());
    small(words::clock(time.as_secs_f64())).font_family(CODE_FONT).opacity(glow)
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
