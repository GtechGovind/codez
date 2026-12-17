//! Which command the output pane shows, and its output as text.

use std::{ops::Range, time::Instant};

use crate::app::{Command, CommandResult, SessionState};

/// How many of the other commands stand below the output.
const OTHER_COMMANDS: usize = 2;
/// Stands in the output where the backend cut out the middle.
pub const LEFT_OUT: &str = "··· rows left out ···";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Output,
    AllCommands,
}

/// Commands are known by their place in the session: ids can repeat.
#[derive(Default)]
pub struct OutputState {
    pub tab: Tab,
    /// `None` follows the newest command.
    pick: Option<Pick>,
    source: Option<Source>,
}

/// An older command the user clicked.
struct Pick {
    session: String,
    command: usize,
    /// How many commands there were at that time.
    count: usize,
    /// When the task that ran at that time started.
    task: Option<Instant>,
}

/// Where the text in the pane came from. If it changes, the text is read again.
#[derive(Debug, Clone, PartialEq)]
struct Source {
    session: String,
    command: usize,
    bytes: usize,
    has_lost_start: bool,
    is_running: bool,
}

/// What is new in the pane since the last time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Nothing,
    /// The same command, with more output.
    Output,
    Command,
}

impl Pick {
    /// A pick holds during the task it was made in, so that the user can read in peace. The first command
    /// of a later task ends it.
    fn holds(&self, session: &SessionState) -> bool {
        let task = session.task.as_ref().map(|task| task.started);
        let count = session.commands().count();
        let is_later_task = task.is_some() && task != self.task && count > self.count;
        self.session == session.info.id && self.command < count && !is_later_task
    }
}

impl OutputState {
    pub fn pick(&mut self, session: &SessionState, command: usize) {
        self.tab = Tab::Output;
        let count = session.commands().count();
        let task = session.task.as_ref().map(|task| task.started);
        let pick = Pick { session: session.info.id.clone(), command, count, task };
        self.pick = (Some(command) != newest(session)).then_some(pick);
    }

    pub fn follow_newest(&mut self) {
        self.pick = None;
    }

    /// The command the user picked, else the running one, else the last.
    pub fn shown(&self, session: &SessionState) -> Option<usize> {
        let picked = self.pick.as_ref().filter(|pick| pick.holds(session)).map(|pick| pick.command);
        picked.or_else(|| newest(session))
    }

    pub fn is_newest(&self, session: &SessionState) -> bool {
        self.shown(session) == newest(session)
    }

    /// Tells what has to be drawn again, and forgets a pick that no longer holds.
    pub fn update(&mut self, session: &SessionState) -> Change {
        self.pick = self.pick.take().filter(|pick| pick.holds(session));
        let shown = self.shown(session).and_then(|index| Some((index, session.commands().nth(index)?)));
        let source = shown.map(|(command, shown)| Source {
            session: session.info.id.clone(),
            command,
            bytes: shown.shown_output().len(),
            has_lost_start: shown.has_lost_start,
            is_running: shown.result.is_none(),
        });
        let place =
            |source: &Option<Source>| source.as_ref().map(|from| (from.session.clone(), from.command));
        let change = match (&self.source, &source) {
            (old, new) if old == new => Change::Nothing,
            (old, new) if place(old) == place(new) => Change::Output,
            _ => Change::Command,
        };
        self.source = source;
        change
    }

    /// The last commands besides the shown one, the newest last.
    pub fn others(&self, session: &SessionState) -> Vec<usize> {
        let shown = self.shown(session);
        let others = (0..session.commands().count()).rev().filter(|index| Some(*index) != shown);
        let mut others: Vec<usize> = others.take(OTHER_COMMANDS).collect();
        others.reverse();
        others
    }
}

/// The running command, else the last.
fn newest(session: &SessionState) -> Option<usize> {
    let last = || session.commands().count().checked_sub(1);
    session.commands().position(|command| command.result.is_none()).or_else(last)
}

/// The output as the pane shows it and copies it.
pub fn text_of(command: &Command) -> String {
    let output = command.shown_output();
    let text = match command.cut() {
        Some(cut) => format!("{}{LEFT_OUT}{}", &output[..cut.start], &output[cut.end..]),
        None => output.to_owned(),
    };
    // A progress bar goes back to the start of its line. Here each step gets its own.
    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text };
    text.trim_end().to_owned()
}

/// What the pane says above the output: how many lines, or what is missing.
pub fn size_note(command: &Command, lines: usize) -> String {
    if command.cut().is_some() {
        return "Rows in the middle are left out".into();
    }
    if command.has_lost_start {
        return "Only the last part is shown".into();
    }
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

/// Every verdict in the text, with its place.
pub fn verdicts(text: &str) -> Vec<(Range<usize>, Verdict)> {
    let mut start = 0;
    let found = text.split_inclusive('\n').filter_map(|line| {
        let line_start = start;
        start += line.len();
        let (word, verdict) = verdict(line.trim_end_matches('\n'))?;
        Some((line_start + word.start..line_start + word.end, verdict))
    });
    found.collect()
}

/// `exit 0 · 0.2s`. `None` while it runs.
pub fn result_text(command: &Command) -> Option<String> {
    Some(match command.result.as_ref()? {
        CommandResult::Exit { code, seconds } => format!("exit {code} · {seconds:.1}s"),
        CommandResult::TimedOut { seconds } => format!("timed out · {seconds:.1}s"),
        CommandResult::Stopped => "stopped".into(),
        CommandResult::Failed => "did not run".into(),
    })
}

/// A word that says how something went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Bad,
}

/// Finds `... ok` and `... FAILED` at the end of a line, and `error` at its start.
pub fn verdict(line: &str) -> Option<(Range<usize>, Verdict)> {
    let end = line.len();
    if line.ends_with(" ok") {
        Some((end - "ok".len()..end, Verdict::Good))
    } else if line.ends_with(" FAILED") {
        Some((end - "FAILED".len()..end, Verdict::Bad))
    } else {
        line.starts_with("error").then_some((0.."error".len(), Verdict::Bad))
    }
}
