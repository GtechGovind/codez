//! Which command the output pane shows, and its output as lines.

use std::{ops::Range, sync::Arc};

use crate::app::{Command, CommandResult, SessionState};

/// How many of the other commands stand below the output.
const OTHER_COMMANDS: usize = 2;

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
    pick: Option<Pick>,
    source: Option<Source>,
    pub lines: Vec<Arc<str>>,
}

/// The command the user clicked.
struct Pick {
    session: String,
    command: usize,
    /// The command that ran at that time. The next one that runs is shown instead.
    running: Option<usize>,
}

/// Where the lines came from.
#[derive(PartialEq)]
struct Source {
    session: String,
    command: usize,
    bytes: usize,
}

impl OutputState {
    pub fn pick(&mut self, session: &SessionState, command: usize) {
        let running = running(session);
        self.pick = Some(Pick { session: session.info.id.clone(), command, running });
        self.tab = Tab::Output;
    }

    /// The running command, else the one the user picked, else the last.
    pub fn shown(&self, session: &SessionState) -> Option<usize> {
        let count = session.commands().count();
        let running = running(session);
        let is_valid = |pick: &&Pick| {
            let is_newer_running = running.is_some() && running != pick.running;
            pick.session == session.info.id && pick.command < count && !is_newer_running
        };
        let picked = self.pick.as_ref().filter(is_valid).map(|pick| pick.command);
        picked.or(running).or(count.checked_sub(1))
    }

    /// Splits the output of the shown command into lines, once. True if they are new.
    pub fn read_lines(&mut self, session: &SessionState) -> bool {
        let shown = self.shown(session).and_then(|index| Some((index, session.commands().nth(index)?)));
        let source = shown.map(|(command, shown)| Source {
            session: session.info.id.clone(),
            command,
            bytes: shown.output.len(),
        });
        if source == self.source {
            return false;
        }
        self.source = source;
        self.lines = shown.map(|(_, command)| lines_of(&command.output)).unwrap_or_default();
        true
    }

    /// The longest line decides how far the output scrolls to the side.
    pub fn longest_line(&self) -> Option<usize> {
        (0..self.lines.len()).max_by_key(|index| self.lines[*index].len())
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

fn running(session: &SessionState) -> Option<usize> {
    let running = session.running_command()?;
    session.commands().position(|command| std::ptr::eq(command, running))
}

fn lines_of(output: &str) -> Vec<Arc<str>> {
    output.lines().map(|line| line.replace('\t', "    ").into()).collect()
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
