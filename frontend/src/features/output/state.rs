//! What the side panel shows: the commands of a session, grouped by the message that ran them, and the files
//! that Codez wrote.

use std::{
    collections::{HashMap, HashSet},
    iter::once,
    ops::Range,
    path::{Component, Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use gpui_kit::SharedString;

use super::text::{Chunk, chunks};
use crate::{
    app::{Command, CommandResult, SessionState},
    features::session::{
        hints::{Deed, deed, seconds_text, step_title, written},
        plain_words::{PlainWords, useful_line},
        state::Entry,
        words::clock,
    },
    numbers::thousands,
    paths::short_path,
    platform::utc_offset_s,
};

/// Stands in the output where the backend cut out the middle.
pub const LEFT_OUT: &str = "··· rows left out ···";
/// An open command shows only the end of a longer output, until the user asks for all of it.
pub const SHORT_LINES: usize = 12;
/// Characters of the folder in the copied text.
const LONGEST_PATH: usize = 44;
/// A command longer than this is shown whole in its box, because its own line may cut it.
const LONG_COMMAND: usize = 40;
/// Characters of the message at the top of a turn.
const LONGEST_TITLE: usize = 160;
/// The programs that the line of a turn names.
const MOST_TOOLS: usize = 4;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Terminal,
    Files,
}

/// The commands of a session, grouped by turn. Each turn, command and extra is a block of rows, because the
/// list draws only the rows on screen: so a command with very long output stays fast.
#[derive(Default)]
pub struct Log {
    pub rows: Vec<Row>,
    blocks: Vec<Block>,
    turns: Vec<Turn>,
    extras: Vec<Placed>,
    session: Option<String>,
    /// What the user opened or closed, by the entry where the turn starts. The others follow the rule: only
    /// the last turn is open.
    turns_open: HashMap<usize, bool>,
    /// What the user opened or closed. The others follow the rule: a command that failed or runs is open.
    /// Some providers use a call id again, so the place is part of the key.
    cards_open: HashMap<CardKey, bool>,
    extras_open: HashMap<Extra, bool>,
    /// The commands that show every line.
    whole: HashSet<CardKey>,
    /// Of the session when the rows were made. `None` after the user changed what is shown.
    revision: Option<u64>,
}

/// The call id and the place of a command.
type CardKey = (String, usize);

/// The commands that one message of the user started.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// The entry where it starts: the message, or the first command if no message is before it.
    pub entry: usize,
    /// The first line of the message. `None` for commands before the first message.
    pub message: Option<String>,
    /// The places of its commands.
    pub cards: Range<usize>,
}

/// What ran outside of the transcript: a command that the user ran with ▶, or a background process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Extra {
    Run(usize),
    Process(usize),
}

/// An extra, and where it goes: it started after `after` commands of the session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub extra: Extra,
    pub after: usize,
    pub is_running: bool,
    pub has_failed: bool,
}

/// One row of the terminal. `card` is the place of its command, `turn` the place of its turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// The message that started a turn. Its commands are below it while it is open.
    Turn {
        turn: usize,
        title: SharedString,
        is_open: bool,
    },
    /// A command in plain words, with the command on one line below. `is_open` is `None` if there is
    /// nothing more to show.
    Head {
        card: usize,
        title: SharedString,
        command: SharedString,
        is_open: Option<bool>,
    },
    /// The upper edge of the box of an open command.
    Top {
        card: usize,
    },
    /// The whole command, when its line is too short for it.
    Command {
        card: usize,
        text: SharedString,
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
    /// A button below the output that shows every line.
    More {
        card: usize,
        label: SharedString,
    },
    /// The lower edge of the box.
    Foot {
        card: usize,
    },
    /// A command the user ran, or a background process.
    Extra {
        extra: Extra,
        is_open: bool,
    },
    /// The end of its output.
    ExtraOutput {
        extra: Extra,
    },
}

/// The rows that changed: `old` were replaced by `count` others.
#[derive(Debug, PartialEq)]
pub struct Change {
    pub old: Range<usize>,
    pub count: usize,
}

struct Block {
    kind: Kind,
    rows: Vec<Row>,
}

/// What a block was made from. If it changes, the block is made again.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Turn { place: usize, entry: usize, is_open: bool },
    Card(Source),
    Extra { placed: Placed, is_open: bool },
}

/// What the rows of a command were made from. [`Log::is_made_from`] compares each field.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    call_id: String,
    place: usize,
    bytes: usize,
    has_lost_start: bool,
    has_full_output: bool,
    /// It runs, and long enough to show where it prints next.
    has_cursor: bool,
    is_open: bool,
    is_whole: bool,
    /// The title and the box change with how it ended and with the plain words.
    result: Option<CommandResult>,
    plain_words: Option<Box<PlainWords>>,
}

/// What the log should show, in order.
#[derive(Clone, Copy)]
enum Want {
    Turn(usize),
    Card(usize),
    Extra(usize),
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

    /// The commands that the user ran and the background processes, in the order in which they started.
    /// [`Self::update`] puts them in the rows.
    pub fn set_extras(&mut self, mut extras: Vec<Placed>) {
        extras.sort_by_key(|placed| placed.after);
        if extras != self.extras {
            self.extras = extras;
            self.revision = None;
        }
    }

    /// Takes over what is new, and tells which rows changed. Blocks that did not change stay as they are.
    pub fn update(&mut self, session: &SessionState) -> Option<Change> {
        let is_other = !self.is_of(&session.info.id);
        let revision = Some(session.revision());
        // Without news, only time changes a command: a running command shows its cursor once it is not
        // quick. Only that is checked, so that a frame of a running task does not compare every command.
        if !is_other && self.revision == revision && !self.gets_cursor(session) {
            return None;
        }
        self.revision = revision;
        if is_other {
            let (rows, extras) = (std::mem::take(&mut self.rows), std::mem::take(&mut self.extras));
            *self =
                Self { session: Some(session.info.id.clone()), revision, rows, extras, ..Self::default() };
        }
        self.turns = turns_of(session);
        let commands: Vec<&Command> = session.commands().collect();
        let wants = self.wants();
        let pairs = self.blocks.iter().zip(&wants);
        let same = pairs.take_while(|(block, want)| self.is_same(&block.kind, **want, &commands)).count();
        if !is_other && same == self.blocks.len() && same == wants.len() {
            return None;
        }
        let kept = self.blocks[..same].iter().map(|block| block.rows.len()).sum::<usize>();
        self.blocks.truncate(same);
        for want in &wants[same..] {
            let block = self.block(*want, &commands);
            self.blocks.push(block);
        }
        // Only the rows after those that stayed are made and compared again, because a running command
        // changes them on every frame and the others can hold much output.
        let old = self.rows.split_off(kept.min(self.rows.len()));
        self.rows.extend(self.blocks[same..].iter().flat_map(|block| block.rows.iter().cloned()));
        let Change { old: changed, count } = change(&old, &self.rows[kept..]);
        Some(Change { old: changed.start + kept..changed.end + kept, count })
    }

    /// The turns, then their commands while they are open, and the extras after the turn in which they
    /// started.
    fn wants(&self) -> Vec<Want> {
        let mut wants = Vec::new();
        let mut extras = self.extras.iter().enumerate().peekable();
        for (place, turn) in self.turns.iter().enumerate() {
            while let Some((index, _)) = extras.next_if(|(_, placed)| placed.after <= turn.cards.start) {
                wants.push(Want::Extra(index));
            }
            wants.push(Want::Turn(place));
            if self.is_turn_open(place) {
                wants.extend(turn.cards.clone().map(Want::Card));
            }
        }
        wants.extend(extras.map(|(index, _)| Want::Extra(index)));
        wants
    }

    fn is_same(&self, kind: &Kind, want: Want, commands: &[&Command]) -> bool {
        match (kind, want) {
            (Kind::Turn { place, entry, is_open }, Want::Turn(turn)) => {
                *place == turn && *entry == self.turns[turn].entry && *is_open == self.is_turn_open(turn)
            }
            (Kind::Card(source), Want::Card(card)) => self.is_made_from(source, card, commands[card]),
            (Kind::Extra { placed, is_open }, Want::Extra(index)) => {
                let now = &self.extras[index];
                placed == now && *is_open == self.is_extra_open(now)
            }
            _ => false,
        }
    }

    fn block(&self, want: Want, commands: &[&Command]) -> Block {
        match want {
            Want::Turn(place) => {
                let turn = &self.turns[place];
                let is_open = self.is_turn_open(place);
                let title = match &turn.message {
                    Some(message) => format!("“{message}”"),
                    None => "Earlier commands".into(),
                };
                let row = Row::Turn { turn: place, title: title.into(), is_open };
                Block { kind: Kind::Turn { place, entry: turn.entry, is_open }, rows: vec![row] }
            }
            Want::Card(place) => {
                let source = self.source(place, commands[place]);
                Block { rows: rows_of(place, commands[place], &source), kind: Kind::Card(source) }
            }
            Want::Extra(index) => {
                let placed = self.extras[index];
                let is_open = self.is_extra_open(&placed);
                let extra = placed.extra;
                let mut rows = vec![Row::Extra { extra, is_open }];
                if is_open {
                    rows.push(Row::ExtraOutput { extra });
                }
                Block { kind: Kind::Extra { placed, is_open }, rows }
            }
        }
    }

    /// Whether a running command that is shown has no cursor yet, but should have one now.
    fn gets_cursor(&self, session: &SessionState) -> bool {
        session.is_working()
            && self.sources().filter(|source| !source.has_cursor && source.result.is_none()).any(|source| {
                let command = session.commands().nth(source.place);
                command.is_some_and(|command| command.result.is_none() && !command.is_quick())
            })
    }

    fn sources(&self) -> impl Iterator<Item = &Source> {
        self.blocks.iter().filter_map(|block| match &block.kind {
            Kind::Card(source) => Some(source),
            _ => None,
        })
    }

    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    /// The turn of a command.
    pub fn turn_of(&self, card: usize) -> Option<usize> {
        self.turns.iter().position(|turn| turn.cards.contains(&card))
    }

    pub fn is_turn_open(&self, turn: usize) -> bool {
        let Some(entry) = self.turns.get(turn).map(|turn| turn.entry) else { return false };
        self.turns_open.get(&entry).copied().unwrap_or(turn + 1 == self.turns.len())
    }

    /// Opens a turn, or folds it. [`Self::update`] changes the rows.
    pub fn toggle_turn(&mut self, turn: usize) {
        let is_open = self.is_turn_open(turn);
        if let Some(entry) = self.turns.get(turn).map(|turn| turn.entry) {
            self.turns_open.insert(entry, !is_open);
            self.revision = None;
        }
    }

    /// Folds all turns, or opens them all.
    pub fn fold_all(&mut self, is_folded: bool) {
        self.turns_open.extend(self.turns.iter().map(|turn| (turn.entry, !is_folded)));
        self.revision = None;
    }

    pub fn is_all_folded(&self) -> bool {
        !self.turns.is_empty() && (0..self.turns.len()).all(|turn| !self.is_turn_open(turn))
    }

    /// Shows the output of a command, or hides it.
    pub fn toggle_card(&mut self, card: usize) {
        let Some(source) = self.sources().find(|source| source.place == card) else { return };
        let (key, is_open) = (source.key(), source.is_open);
        self.cards_open.insert(key, !is_open);
        self.revision = None;
    }

    /// Opens these commands and their turns.
    pub fn show(&mut self, cards: Range<usize>, session: &SessionState) {
        self.revision = None;
        self.turns = turns_of(session);
        for (place, command) in session.commands().enumerate().skip(cards.start).take(cards.len()) {
            self.cards_open.insert((command.call_id.clone(), place), true);
            if let Some(turn) = self.turn_of(place) {
                self.turns_open.insert(self.turns[turn].entry, true);
            }
        }
    }

    pub fn is_open(&self, card: usize) -> bool {
        self.sources().any(|source| source.place == card && source.is_open)
    }

    pub fn is_extra_open(&self, placed: &Placed) -> bool {
        // A background process runs for long: its output opens only when asked.
        let rule = match placed.extra {
            Extra::Run(_) => placed.is_running || placed.has_failed,
            Extra::Process(_) => false,
        };
        self.extras_open.get(&placed.extra).copied().unwrap_or(rule)
    }

    pub fn toggle_extra(&mut self, extra: Extra) {
        let Some(placed) = self.extras.iter().find(|placed| placed.extra == extra) else { return };
        let is_open = self.is_extra_open(placed);
        self.extras_open.insert(extra, !is_open);
        self.revision = None;
    }

    /// Shows every line of this command. [`Self::update`] changes the rows.
    pub fn show_all(&mut self, card: usize) {
        self.revision = None;
        let key = self.sources().find(|source| source.place == card).map(Source::key);
        self.whole.extend(key);
    }

    pub fn card_count(&self) -> usize {
        self.turns.last().map_or(0, |turn| turn.cards.end)
    }

    /// The row of a command.
    pub fn row_of(&self, card: usize) -> Option<usize> {
        let is_it = |row: &Row| matches!(row, Row::Head { card: place, .. } if *place == card);
        self.rows.iter().position(is_it)
    }

    fn source(&self, place: usize, command: &Command) -> Source {
        let key = (command.call_id.clone(), place);
        Source {
            is_open: self.is_card_open(&key, command),
            is_whole: self.whole.contains(&key),
            call_id: key.0,
            place,
            bytes: command.shown_output().len(),
            has_lost_start: command.has_lost_start,
            has_full_output: command.full_output.is_some(),
            has_cursor: has_cursor(command),
            result: command.result.clone(),
            plain_words: command.plain_words.clone(),
        }
    }

    fn is_card_open(&self, key: &CardKey, command: &Command) -> bool {
        self.cards_open.get(key).copied().unwrap_or_else(|| has_cursor(command) || has_failed(command))
    }

    /// Whether this source is still the one of the command. Like comparing with [`Self::source`], without
    /// copying the result and the plain words on every render.
    fn is_made_from(&self, source: &Source, place: usize, command: &Command) -> bool {
        let key = source.key();
        source.call_id == command.call_id
            && source.place == place
            && source.is_open == self.is_card_open(&key, command)
            && source.is_whole == self.whole.contains(&key)
            && source.bytes == command.shown_output().len()
            && source.has_lost_start == command.has_lost_start
            && source.has_full_output == command.full_output.is_some()
            && source.has_cursor == has_cursor(command)
            && source.result == command.result
            && source.plain_words == command.plain_words
    }
}

impl Source {
    fn key(&self) -> CardKey {
        (self.call_id.clone(), self.place)
    }
}

/// It runs, and long enough to show where it prints next.
fn has_cursor(command: &Command) -> bool {
    command.result.is_none() && !command.is_quick()
}

/// It ended, and not well.
pub fn has_failed(command: &Command) -> bool {
    !matches!(command.result, None | Some(CommandResult::Exit { code: 0, .. }))
}

/// The turns of a session that ran commands.
pub fn turns_of(session: &SessionState) -> Vec<Turn> {
    let mut turns = Vec::new();
    let mut current: Option<Turn> = None;
    let mut place = 0;
    for (entry, item) in session.entries.iter().enumerate() {
        match item {
            Entry::User(text) => {
                turns.extend(current.take().filter(|turn| !turn.cards.is_empty()));
                let line: String = useful_line(text).chars().take(LONGEST_TITLE).collect();
                current = Some(Turn { entry, message: Some(line), cards: place..place });
            }
            Entry::Command(_) => {
                let turn = current.get_or_insert(Turn { entry, message: None, cards: place..place });
                place += 1;
                turn.cards.end = place;
            }
            _ => {}
        }
    }
    turns.extend(current.filter(|turn| !turn.cards.is_empty()));
    turns
}

/// Text in parts, each with whether it is bad news, which is red.
pub type Parts = Vec<(String, bool)>;

/// At the top of the panel: `9 ran · 1 failed`. Nothing without commands.
pub fn ran_parts<'a>(commands: impl IntoIterator<Item = &'a Command>) -> Parts {
    let (mut count, mut failed) = (0, 0);
    for command in commands {
        count += 1;
        failed += usize::from(has_failed(command));
    }
    match (count, failed) {
        (0, _) => Vec::new(),
        (count, 0) => vec![(format!("{count} ran"), false)],
        (count, failed) => vec![(format!("{count} ran · "), false), (format!("{failed} failed"), true)],
    }
}

/// The line below the message of a turn: `running · 1 command`, `3 commands · 1 failed · 2:58 pm`, or
/// when it is folded and all went well, the programs it ran: `git, cargo, find · 2:41 pm`.
pub fn turn_parts(commands: &[&Command], is_open: bool, time: Option<String>) -> Parts {
    let count = commands.len();
    let failed = commands.iter().filter(|command| has_failed(command)).count();
    let counted = match count {
        1 => "1 command".to_owned(),
        count => format!("{count} commands"),
    };
    if commands.iter().any(|command| command.result.is_none()) {
        return vec![(format!("running · {counted}"), false)];
    }
    let mut parts = match (is_open, failed) {
        (false, 0) => vec![(tools_of(commands).join(", "), false)],
        (_, 0) => vec![(counted, false)],
        (_, failed) => vec![(format!("{counted} · "), false), (format!("{failed} failed"), true)],
    };
    parts.extend(time.map(|time| (format!(" · {time}"), false)));
    parts
}

/// At the right of a folded turn: `6 ✓ · 20.0s`, `✕ 1 · 3.5s`, or `running`.
pub fn turn_result(commands: &[&Command]) -> String {
    if commands.iter().any(|command| command.result.is_none()) {
        return "running".into();
    }
    let failed = commands.iter().filter(|command| has_failed(command)).count();
    let seconds: f64 = commands.iter().map(|command| seconds_of(command)).sum();
    match failed {
        0 => format!("{} ✓ · {}", commands.len(), seconds_text(seconds)),
        failed => format!("✕ {failed} · {}", seconds_text(seconds)),
    }
}

fn seconds_of(command: &Command) -> f64 {
    match command.result {
        Some(CommandResult::Exit { seconds, .. } | CommandResult::TimedOut { seconds }) => seconds,
        _ => 0.0,
    }
}

/// The programs that the commands ran, each once: `git`, `cargo`, and `search` for the index.
fn tools_of(commands: &[&Command]) -> Vec<String> {
    let mut tools: Vec<String> = Vec::new();
    for command in commands {
        let tool = match command.is_lookup {
            true => command.text.split(':').next().unwrap_or_default().trim().to_owned(),
            false => program_of(&command.text),
        };
        if !tool.is_empty() && !tools.contains(&tool) && tools.len() < MOST_TOOLS {
            tools.push(tool);
        }
    }
    tools
}

/// The first program of a command, without its folder and the variables before it.
fn program_of(command: &str) -> String {
    const BEFORE: [&str; 5] = ["sudo", "time", "nohup", "exec", "env"];
    let line = useful_line(command);
    let mut words = line.split_whitespace().skip_while(|word| word.contains('=') || BEFORE.contains(word));
    let word = words.next().unwrap_or_default();
    word.rsplit('/').next().unwrap_or(word).to_owned()
}

/// The time of day when a command started, such as `2:58 pm`.
pub fn time_of(started: Instant) -> Option<String> {
    let at = SystemTime::now().checked_sub(started.elapsed())?;
    let seconds = at.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(time_text(seconds + utc_offset_s()))
}

/// `2:58 pm` for seconds of the local day since 1970.
pub fn time_text(local_s: i64) -> String {
    let minutes = local_s.rem_euclid(24 * 3600) / 60;
    let (hour, minute) = (minutes / 60, minutes % 60);
    let half = if hour < 12 { "am" } else { "pm" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {half}")
}

/// What lies between the rows that are the same at the start and at the end.
fn change(old: &[Row], new: &[Row]) -> Change {
    let start = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let rest = old[start..].iter().rev().zip(new[start..].iter().rev());
    let end = rest.take_while(|(old, new)| old == new).count();
    Change { old: start..old.len() - end, count: new.len() - end - start }
}

/// The command on one line: its first line, and `…` if there is more.
pub fn one_line(command: &Command) -> String {
    let (shown, note) = shown_command(command);
    let first = shown.lines().next().unwrap_or_default();
    match note.is_some() || shown.lines().nth(1).is_some() {
        true => format!("{first} …"),
        false => first.to_owned(),
    }
}

fn rows_of(card: usize, command: &Command, source: &Source) -> Vec<Row> {
    let line = one_line(command);
    let (shown, note) = shown_command(command);
    // A tab has no width in a list of lines.
    let output = output_of(command, note).replace('\t', "    ");
    let shows_command = shown.contains('\n') || shown.chars().count() > LONG_COMMAND;
    let has_body = source.has_cursor || !output.is_empty() || shows_command;
    let is_open = has_body.then_some(source.is_open);
    let title = step_title(command).into();
    // An open box has the whole command in that place.
    let line = if is_open == Some(true) && shows_command { String::new() } else { line };
    let mut rows = vec![Row::Head { card, title, command: line.into(), is_open }];
    if is_open != Some(true) {
        return rows;
    }
    rows.push(Row::Top { card });
    if shows_command {
        rows.push(Row::Command { card, text: shown.into() });
    }
    let line_count = output.lines().count();
    let is_cut = command.cut().is_some();
    let mut lines = output.as_str();
    let mut more = None;
    if !source.is_whole && (line_count > SHORT_LINES || is_cut) {
        let label =
            if is_cut { "Show all lines".into() } else { format!("Show all {}", lines_text(line_count)) };
        more = Some(Row::More { card, label: label.into() });
        lines = last_lines(&output, SHORT_LINES);
    }
    let marks: Vec<_> = marks_in(lines).collect();
    let parts = chunks(lines, &marks).into_iter().enumerate();
    rows.extend(parts.map(|(place, lines)| Row::Lines { card, place, lines }));
    if source.has_cursor {
        rows.push(Row::Cursor { card });
    }
    rows.extend(more);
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
        for words in &written(command) {
            let content = words.content.clone().and_then(|content| command.text.get(content));
            for path in paths_of(start, words) {
                let known = files.iter().position(|file| file.path == path).map(|known| files.remove(known));
                let is_new = known.map_or(Deed::of(words) == Deed::Created, |known| known.is_new);
                let name = name_of(start, &path);
                let content = content.map(str::to_owned);
                files.push(WrittenFile { name, path, is_new, command: place, content });
            }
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

    /// What a log that sees the session for the first time, with the same commands open, shows.
    fn fresh_rows(session: &SessionState, open: Range<usize>) -> Vec<Row> {
        let mut log = Log::default();
        log.update(session);
        log.show(open, session);
        log.update(session);
        log.rows
    }

    fn spliced(before: Vec<Row>, change: &Change, log: &Log) -> Vec<Row> {
        let mut spliced = before;
        let new = log.rows[change.old.start..change.old.start + change.count].to_vec();
        spliced.splice(change.old.clone(), new);
        spliced
    }

    #[test]
    fn a_change_of_one_command_makes_the_same_rows_as_a_new_log() {
        let mut session = session_of(4);
        let mut log = Log::default();
        log.update(&session);
        log.show(0..4, &session);
        log.update(&session);
        assert_eq!(log.rows, fresh_rows(&session, 0..4));

        // The last command gets more output.
        session.command_mut(3).unwrap().output.push_str("one more line\n");
        let before = log.rows.clone();
        let change = log.update(&session).expect("the command changed");
        assert_eq!(log.rows, fresh_rows(&session, 0..4));
        assert_eq!(spliced(before, &change, &log), log.rows, "the change says which rows are others");
        assert!(change.old.start > 1 + 3 * 4, "the rows of the commands before it stay: {change:?}");

        // A command in the middle closes.
        log.toggle_card(1);
        let before = log.rows.clone();
        let change = log.update(&session).expect("the command closed");
        assert_eq!(spliced(before, &change, &log), log.rows);
        assert!(!log.is_open(1) && log.is_open(2));
        assert_eq!(log.update(&session).map(|change| change.old), None, "nothing new");
    }

    #[test]
    fn the_time_of_day_is_short() {
        assert_eq!(time_text(14 * 3600 + 58 * 60 + 30), "2:58 pm");
        assert_eq!(time_text(9 * 60), "12:09 am");
        assert_eq!(time_text(12 * 3600), "12:00 pm");
        assert_eq!(time_text(-60), "11:59 pm");
    }
}
