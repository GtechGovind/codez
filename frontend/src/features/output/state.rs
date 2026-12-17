//! What the side panel shows: a card for every command, and the files that Codez wrote.

use std::{collections::HashSet, iter::once, ops::Range, path::PathBuf, time::Instant};

use gpui_kit::SharedString;

use super::text::{Chunk, chunks};
use crate::{
    app::{Command, CommandResult, SessionState},
    features::session::{
        hints::{Deed, deed, seconds_text},
        plain_words::useful_line,
        words::clock,
    },
    paths::short_path,
};

/// Stands in the output where the backend cut out the middle.
pub const LEFT_OUT: &str = "··· rows left out ···";
/// A card shows only the end of a longer output, until the user asks for all of it.
pub const SHORT_LINES: usize = 12;
/// Characters of the folder in the first line.
const LONGEST_PATH: usize = 44;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Terminal,
    Files,
}

/// All commands of a session, each one a card. The cards are cut into rows, because the list draws only
/// the rows on screen: so a card with very long output stays fast.
#[derive(Default)]
pub struct Log {
    pub rows: Vec<Row>,
    cards: Vec<Card>,
    session: Option<String>,
    /// The calls of the cards of which only the command is shown.
    folded: HashSet<String>,
    /// The calls of the cards that show every line.
    whole: HashSet<String>,
}

/// One row of the terminal. `card` is the place of its command.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Folder(SharedString),
    /// The command, at the top of its card. `is_open` is `None` if there is nothing to fold.
    Head {
        card: usize,
        command: SharedString,
        is_open: Option<bool>,
    },
    /// A button that shows every line.
    More {
        card: usize,
        label: SharedString,
    },
    Lines {
        card: usize,
        place: usize,
        lines: Chunk<Mark>,
    },
    /// Where a running command prints next.
    Cursor {
        card: usize,
    },
    /// The bottom edge of an open card.
    Foot {
        card: usize,
    },
}

/// The rows that changed: `old` were replaced by `count` others.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub old: Range<usize>,
    pub count: usize,
}

struct Card {
    source: Source,
    rows: Vec<Row>,
}

/// What a card was made from. If it changes, the card is made again.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    call_id: String,
    bytes: usize,
    has_lost_start: bool,
    has_full_output: bool,
    /// It runs, and long enough to show where it prints next.
    has_cursor: bool,
    is_folded: bool,
    is_whole: bool,
}

/// A part of the output with its own colour. Everything else is quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Path,
    Good,
    Bad,
}

impl Log {
    pub fn is_of(&self, session: &str) -> bool {
        self.session.as_deref() == Some(session)
    }

    /// Takes over what is new, and tells which rows changed. Cards that did not change stay as they are.
    pub fn update(&mut self, session: &SessionState) -> Option<Change> {
        let is_other = !self.is_of(&session.info.id);
        if is_other {
            *self = Self { session: Some(session.info.id.clone()), ..Self::default() };
        }
        let pairs = self.cards.iter().zip(session.commands());
        let same = pairs.take_while(|(card, command)| card.source == self.source(command)).count();
        if !is_other && same == self.cards.len() && same == session.commands().count() {
            return None;
        }
        self.cards.truncate(same);
        for (place, command) in session.commands().enumerate().skip(same) {
            let source = self.source(command);
            self.cards.push(Card { rows: rows_of(place, command, &source), source });
        }
        let folder = Row::Folder(short_path(&session.info.folder, LONGEST_PATH).into());
        let rows = once(folder).chain(self.cards.iter().flat_map(|card| card.rows.iter().cloned())).collect();
        let old = std::mem::replace(&mut self.rows, rows);
        Some(change(&old, &self.rows))
    }

    /// Folds these cards, or opens them again. [`Self::update`] changes the rows.
    pub fn fold(&mut self, places: Range<usize>, is_folded: bool) {
        for card in self.cards.get(places).unwrap_or_default() {
            let call = &card.source.call_id;
            match is_folded {
                true => self.folded.insert(call.clone()),
                false => self.folded.remove(call),
            };
        }
    }

    /// Shows every line of this card. [`Self::update`] changes the rows.
    pub fn show_all(&mut self, place: usize) {
        self.whole.extend(self.cards.get(place).map(|card| card.source.call_id.clone()));
    }

    pub fn card_count(&self) -> usize {
        self.cards.len()
    }

    pub fn is_folded(&self, place: usize) -> bool {
        self.cards.get(place).is_some_and(|card| card.source.is_folded)
    }

    pub fn is_all_folded(&self) -> bool {
        !self.cards.is_empty() && self.cards.iter().all(|card| card.source.is_folded)
    }

    /// The row at which a card starts.
    pub fn row_of(&self, place: usize) -> Option<usize> {
        self.rows.iter().position(|row| matches!(row, Row::Head { card, .. } if *card == place))
    }

    fn source(&self, command: &Command) -> Source {
        Source {
            call_id: command.call_id.clone(),
            bytes: command.shown_output().len(),
            has_lost_start: command.has_lost_start,
            has_full_output: command.full_output.is_some(),
            has_cursor: command.result.is_none() && !command.is_quick(),
            is_folded: self.folded.contains(&command.call_id),
            is_whole: self.whole.contains(&command.call_id),
        }
    }
}

/// What lies between the rows that are the same at the start and at the end.
fn change(old: &[Row], new: &[Row]) -> Change {
    let start = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let rest = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = rest.take_while(|(old, new)| old == new).count();
    Change { old: start..old.len() - end, count: new.len() - end - start }
}

fn rows_of(card: usize, command: &Command, source: &Source) -> Vec<Row> {
    let (shown, note) = shown_command(command);
    // A tab has no width in a list of lines.
    let output = output_of(command, note).replace('\t', "    ");
    let has_body = source.has_cursor || !output.is_empty();
    let is_open = has_body.then_some(!source.is_folded);
    let title = if source.is_folded { useful_line(&command.text).replace('\t', " ") } else { shown };
    let mut rows = vec![Row::Head { card, command: title.into(), is_open }];
    if is_open != Some(true) {
        return rows;
    }
    let line_count = output.lines().count();
    let is_cut = command.cut().is_some();
    let mut lines = output.as_str();
    if !source.is_whole && (line_count > SHORT_LINES || is_cut) {
        let label =
            if is_cut { "Show all lines".into() } else { format!("Show all {}", lines_text(line_count)) };
        rows.push(Row::More { card, label: label.into() });
        lines = last_lines(&output, SHORT_LINES);
    }
    let marks: Vec<_> = marks_in(lines).collect();
    let parts = chunks(lines, &marks).into_iter().enumerate();
    rows.extend(parts.map(|(place, lines)| Row::Lines { card, place, lines }));
    if source.has_cursor {
        rows.push(Row::Cursor { card });
    }
    rows.push(Row::Foot { card });
    rows
}

fn last_lines(text: &str, count: usize) -> &str {
    let start = text.rmatch_indices('\n').nth(count - 1).map_or(0, |(at, _)| at + 1);
    &text[start..]
}

/// Everything in the terminal, also what is folded.
pub fn whole_text(session: &SessionState) -> String {
    let folder = short_path(&session.info.folder, LONGEST_PATH);
    once(folder).chain(session.commands().map(card_text)).collect::<Vec<_>>().join("\n\n")
}

/// A command with its output, for the clipboard.
pub fn card_text(command: &Command) -> String {
    let (shown, note) = shown_command(command);
    match output_of(command, note) {
        output if output.is_empty() => format!("❯ {shown}"),
        output => format!("❯ {shown}\n{output}"),
    }
}

fn output_of(command: &Command, note: Option<String>) -> String {
    let output = text_of(command);
    match note {
        Some(note) if output.is_empty() => note,
        Some(note) => format!("{note}\n{output}"),
        None => output,
    }
}

/// The command as it was typed. The text of a file that it writes is left out: the Files tab has it.
fn shown_command(command: &Command) -> (String, Option<String>) {
    let text = command.text.trim().replace('\t', "    ");
    let content = deed(command).and_then(|words| words.content);
    let lines = content.and_then(|content| command.text.get(content)).map(|content| content.lines().count());
    match lines {
        Some(lines) if lines > 1 => {
            let first = text.lines().next().unwrap_or_default().to_owned();
            (first, Some(format!("… {}", lines_text(lines))))
        }
        _ => (text, None),
    }
}

/// The output as the panel shows it and copies it.
fn text_of(command: &Command) -> String {
    let output = command.shown_output();
    let text = match command.cut() {
        Some(cut) => format!("{}{LEFT_OUT}{}", &output[..cut.start], &output[cut.end..]),
        None => output.to_owned(),
    };
    // A progress bar goes back to the start of its line. Here each step gets its own.
    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text };
    text.trim_end().to_owned()
}

/// `64 lines`, `1,284 lines`.
pub fn lines_text(lines: usize) -> String {
    match lines {
        1 => "1 line".into(),
        lines => format!("{} lines", thousands(lines)),
    }
}

/// `1,284`
fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().filter_map(|part| str::from_utf8(part).ok()).collect();
    parts.join(",")
}

/// What stands at the end of a command's line: `0.2s`, `exit 1 · 0.3s`, or `0:14` while it runs.
pub fn result_text(command: &Command) -> String {
    match &command.result {
        None => clock(command.started.map_or(0.0, |started| (Instant::now() - started).as_secs_f64())),
        Some(CommandResult::Exit { code: 0, seconds }) => seconds_text(*seconds),
        Some(CommandResult::Exit { code, seconds }) => format!("exit {code} · {}", seconds_text(*seconds)),
        Some(CommandResult::TimedOut { seconds }) => format!("timed out · {}", seconds_text(*seconds)),
        Some(CommandResult::Stopped) => "stopped".into(),
        Some(CommandResult::Failed) => "did not run".into(),
    }
}

/// Every verdict and every place in a file, such as `src/a.rs:12`.
fn marks_in(text: &str) -> impl Iterator<Item = (Range<usize>, Mark)> {
    let mut start = 0;
    text.split_inclusive('\n').flat_map(move |line| {
        let line_start = start;
        start += line.len();
        let line = line.trim_end_matches('\n');
        let marks = verdict(line).map_or_else(|| place(line), |mark| vec![mark]);
        marks.into_iter().map(move |(word, mark)| (line_start + word.start..line_start + word.end, mark))
    })
}

/// Finds `... ok` and `... FAILED` at the end of a line, and `error` at its start.
pub fn verdict(line: &str) -> Option<(Range<usize>, Mark)> {
    let end = line.len();
    if line.ends_with(" ok") {
        Some((end - "ok".len()..end, Mark::Good))
    } else if line.ends_with(" FAILED") {
        Some((end - "FAILED".len()..end, Mark::Bad))
    } else {
        line.starts_with("error").then_some((0.."error".len(), Mark::Bad))
    }
}

/// The file name and the line number at the start of `src/a.rs:12: text`.
fn place(line: &str) -> Vec<(Range<usize>, Mark)> {
    let Some((file, rest)) = line.split_once(':') else { return Vec::new() };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let is_file = file.contains('.') && !file.contains(char::is_whitespace);
    if digits == 0 || !is_file {
        return Vec::new();
    }
    let number = file.len() + 1;
    vec![(0..file.len(), Mark::Path), (number..number + digits, Mark::Good)]
}

/// A file that Codez wrote or changed in this session.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenFile {
    /// As it is in the command.
    pub name: String,
    pub path: PathBuf,
    /// Codez wrote all of it.
    pub is_new: bool,
    /// The place of the last command that changed it.
    pub command: usize,
    /// What that command wrote, for a file that cannot be read.
    pub content: Option<String>,
}

/// The files of a session. The one that changed last is the last.
pub fn written_files(session: &SessionState) -> Vec<WrittenFile> {
    let mut files: Vec<WrittenFile> = Vec::new();
    for (place, command) in session.commands().enumerate() {
        let Some(words) = deed(command).filter(|words| Deed::of(words).is_file()) else { continue };
        let content = words.content.clone().and_then(|content| command.text.get(content));
        for name in &words.what {
            let path = session.info.folder.join(name);
            let known = files.iter().position(|file| file.path == path).map(|known| files.remove(known));
            let is_new = known.map_or(Deed::of(&words) == Deed::Created, |known| known.is_new);
            let content = content.map(str::to_owned);
            files.push(WrittenFile { name: name.clone(), path, is_new, command: place, content });
        }
    }
    files
}
