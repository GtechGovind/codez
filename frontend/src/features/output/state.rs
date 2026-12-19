//! What the side panel shows: a card for every command, and the files that Codez wrote.

use std::{
    collections::HashSet,
    iter::once,
    ops::Range,
    path::{Component, Path, PathBuf},
    time::Instant,
};

use gpui_kit::SharedString;

use super::text::{Chunk, chunks};
use crate::{
    app::{Command, CommandResult, SessionState},
    features::session::{
        hints::{Deed, deed, seconds_text},
        plain_words::{PlainWords, useful_line},
        words::clock,
    },
    numbers::thousands,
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
    /// The cards of which only the command is shown. Some providers use a call id again, so the place is
    /// part of the key.
    folded: HashSet<CardKey>,
    /// The cards that show every line.
    whole: HashSet<CardKey>,
    /// Of the session when the rows were made. `None` after the user changed how cards are shown.
    revision: Option<u64>,
}

/// The call id and the place of a card.
type CardKey = (String, usize);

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

/// What a card was made from. If it changes, the card is made again. [`Log::is_made_from`] compares each field.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    call_id: String,
    place: usize,
    bytes: usize,
    has_lost_start: bool,
    has_full_output: bool,
    /// It runs, and long enough to show where it prints next.
    has_cursor: bool,
    is_folded: bool,
    is_whole: bool,
    /// The head shows how it ended, and the plain words change what the card shows of the command.
    result: Option<CommandResult>,
    plain_words: Option<PlainWords>,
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
        let revision = Some(session.revision());
        // While a command runs, its card changes with time too.
        if !is_other && self.revision == revision && !session.is_working() {
            return None;
        }
        self.revision = revision;
        if is_other {
            *self = Self { session: Some(session.info.id.clone()), revision, ..Self::default() };
        }
        let pairs = self.cards.iter().zip(session.commands().enumerate());
        let same =
            pairs.take_while(|(card, (place, command))| self.is_made_from(&card.source, *place, command));
        let same = same.count();
        if !is_other && same == self.cards.len() && same == session.commands().count() {
            return None;
        }
        // The folder and the rows of the cards that stayed.
        let kept = 1 + self.cards[..same].iter().map(|card| card.rows.len()).sum::<usize>();
        self.cards.truncate(same);
        for (place, command) in session.commands().enumerate().skip(same) {
            let source = self.source(place, command);
            self.cards.push(Card { rows: rows_of(place, command, &source), source });
        }
        if self.rows.len() < kept {
            let folder = Row::Folder(short_path(&session.info.folder, LONGEST_PATH).into());
            let rows = self.cards.iter().flat_map(|card| card.rows.iter().cloned());
            let old = std::mem::replace(&mut self.rows, once(folder).chain(rows).collect());
            return Some(change(&old, &self.rows));
        }
        // Only the rows after those that stayed are made and compared again, because a running command
        // changes them on every frame and the others can hold much output.
        let old = self.rows.split_off(kept);
        self.rows.extend(self.cards[same..].iter().flat_map(|card| card.rows.iter().cloned()));
        let Change { old: changed, count } = change(&old, &self.rows[kept..]);
        Some(Change { old: changed.start + kept..changed.end + kept, count })
    }

    /// Folds these cards, or opens them again. [`Self::update`] changes the rows.
    pub fn fold(&mut self, places: Range<usize>, is_folded: bool) {
        self.revision = None;
        for card in self.cards.get(places).unwrap_or_default() {
            let key = card.source.key();
            match is_folded {
                true => self.folded.insert(key),
                false => self.folded.remove(&key),
            };
        }
    }

    /// Shows every line of this card. [`Self::update`] changes the rows.
    pub fn show_all(&mut self, place: usize) {
        self.revision = None;
        self.whole.extend(self.cards.get(place).map(|card| card.source.key()));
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

    fn source(&self, place: usize, command: &Command) -> Source {
        let key = (command.call_id.clone(), place);
        Source {
            is_folded: self.folded.contains(&key),
            is_whole: self.whole.contains(&key),
            call_id: key.0,
            place,
            bytes: command.shown_output().len(),
            has_lost_start: command.has_lost_start,
            has_full_output: command.full_output.is_some(),
            has_cursor: command.result.is_none() && !command.is_quick(),
            result: command.result.clone(),
            plain_words: command.plain_words.clone(),
        }
    }
}

impl Log {
    /// Whether this source is still the one of the command. Like comparing with [`Self::source`], without
    /// copying the result and the plain words on every render.
    fn is_made_from(&self, source: &Source, place: usize, command: &Command) -> bool {
        let key = source.key();
        source.call_id == command.call_id
            && source.place == place
            && source.is_folded == self.folded.contains(&key)
            && source.is_whole == self.whole.contains(&key)
            && source.bytes == command.shown_output().len()
            && source.has_lost_start == command.has_lost_start
            && source.has_full_output == command.full_output.is_some()
            && source.has_cursor == (command.result.is_none() && !command.is_quick())
            && source.result == command.result
            && source.plain_words == command.plain_words
    }
}

impl Source {
    fn key(&self) -> CardKey {
        (self.call_id.clone(), self.place)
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
        lines => format!("{} lines", thousands(lines as u64)),
    }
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
    /// The path from the folder of the session, or the full path if it is outside.
    pub name: String,
    pub path: PathBuf,
    /// Codez wrote all of it.
    pub is_new: bool,
    /// The place of the last command that changed it.
    pub command: usize,
    /// What that command wrote, for a file that cannot be read.
    pub content: Option<String>,
}

/// The path from the folder, with `/` as in the commands that wrote it, also on Windows. A file outside the
/// folder keeps its full path.
fn name_of(start: &Path, path: &Path) -> String {
    match path.strip_prefix(start) {
        Ok(rest) => {
            rest.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
        }
        Err(_) => path.display().to_string(),
    }
}

/// The files of a session. The one that changed last is the last.
pub fn written_files(session: &SessionState) -> Vec<WrittenFile> {
    let start = &session.info.folder;
    let mut files: Vec<WrittenFile> = Vec::new();
    for (place, command) in session.commands().enumerate() {
        let Some(words) = deed(command).filter(|words| Deed::of(words).is_file()) else { continue };
        let content = words.content.clone().and_then(|content| command.text.get(content));
        for path in paths_of(start, &words) {
            let known = files.iter().position(|file| file.path == path).map(|known| files.remove(known));
            let is_new = known.map_or(Deed::of(&words) == Deed::Created, |known| known.is_new);
            let name = name_of(start, &path);
            let content = content.map(str::to_owned);
            files.push(WrittenFile { name, path, is_new, command: place, content });
        }
    }
    files
}

/// The full paths of the files that a command names, from the folder of the session `start`. After
/// `cd frontend && sed -i ... src/main.rs`, the names are in that folder.
pub fn paths_of(start: &Path, words: &PlainWords) -> Vec<PathBuf> {
    let folder = words.folder.as_deref().map_or_else(|| start.to_owned(), |folder| in_folder(start, folder));
    words.what.iter().map(|name| plain_path(&folder.join(name))).collect()
}

/// Where `cd folder` leads from `start`. Also `cd ~` and `cd ~/code`. A folder that only the shell
/// knows, such as `cd -` or `cd $HOME`, counts as `start`.
fn in_folder(start: &Path, folder: &str) -> PathBuf {
    let home = std::env::home_dir();
    let rest = folder.strip_prefix("~/").or_else(|| folder.strip_prefix("~\\"));
    match (folder, rest, home) {
        ("~", _, Some(home)) => home,
        (_, Some(rest), Some(home)) => home.join(rest),
        _ if folder == "-" || folder.starts_with(['~', '$', '%']) => start.to_owned(),
        // A full path replaces the start.
        _ => start.join(folder),
    }
}

/// The path without `.` and `..`, so that `src/../a.rs` and `a.rs` are the same file. Links are not
/// followed.
fn plain_path(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(plain.components().next_back(), Some(Component::Normal(_))) => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use codez_backend::domain::{AssistantMessage, Message, SessionDetails, SessionInfo, ToolCall, Usage};

    use super::*;

    /// A session of commands, each with some lines of output.
    fn session_of(commands: usize) -> SessionState {
        let mut messages = vec![Message::user("Look around")];
        for place in 0..commands {
            let call_id = format!("c{place}");
            let input = serde_json::json!({ "command": format!("ls {place}") });
            let call = ToolCall { id: call_id.clone(), tool: "bash".into(), input, signatures: Vec::new() };
            messages.push(Message::Assistant(AssistantMessage {
                tool_calls: vec![call],
                ..AssistantMessage::default()
            }));
            messages.push(Message::Output { call_id, text: format!("line {place}\n").repeat(3) });
        }
        let info = SessionInfo {
            id: "1".into(),
            folder: "/code".into(),
            title: "Look".into(),
            model: None,
            last_task: None,
            is_pinned: false,
            is_archived: false,
            parent: None,
            created_at: 0,
            updated_at: 0,
            usage: Usage::default(),
        };
        SessionState::new(SessionDetails { info, messages }, PathBuf::new())
    }

    /// What a log that sees the session for the first time shows.
    fn fresh_rows(session: &SessionState) -> Vec<Row> {
        let mut log = Log::default();
        log.update(session);
        log.rows
    }

    #[test]
    fn a_change_of_one_card_makes_the_same_rows_as_a_new_log() {
        let mut session = session_of(4);
        let mut log = Log::default();
        log.update(&session);
        assert_eq!(log.rows, fresh_rows(&session));

        // The last card gets more output.
        session.command_mut(3).unwrap().output.push_str("one more line\n");
        let before = log.rows.clone();
        let change = log.update(&session).expect("the card changed");
        assert_eq!(log.rows, fresh_rows(&session));
        let mut spliced = before;
        spliced
            .splice(change.old.clone(), log.rows[change.old.start..change.old.start + change.count].to_vec());
        assert_eq!(spliced, log.rows, "the change says which rows are others");
        assert!(change.old.start > 1 + 3 * 2, "the rows of the cards before it stay: {change:?}");

        // A card in the middle folds.
        log.fold(1..2, true);
        let before = log.rows.clone();
        let change = log.update(&session).expect("the card folded");
        let mut spliced = before;
        spliced
            .splice(change.old.clone(), log.rows[change.old.start..change.old.start + change.count].to_vec());
        assert_eq!(spliced, log.rows);
        assert!(log.is_folded(1));
        assert_eq!(log.update(&session).map(|change| change.old), None, "nothing new");
    }
}
