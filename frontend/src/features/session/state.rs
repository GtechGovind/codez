//! What one open session shows. Plain data: events go in, rows come out.

use std::{
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

use codez_backend::domain::{Event, Message, SessionDetails, SessionInfo, ToolCall, Usage, title_of};

use super::follow_ups::follow_ups;

pub struct SessionState {
    pub info: SessionInfo,
    pub entries: Vec<Entry>,
    /// Set while a task runs.
    pub task: Option<RunningTask>,
    /// The messages of the transcript, as of the last time the session was opened.
    pub messages: Vec<Message>,
    /// What the user may want next, after a finished task.
    follow_ups: Vec<&'static str>,
}

/// One row in a session.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    User(String),
    /// Markdown from the AI.
    Reply(String),
    Command(Command),
    Ending(Ending),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub call_id: String,
    pub text: String,
    /// What it printed. Grows while it runs; the final text replaces it.
    pub output: String,
    /// `None` while it runs.
    pub result: Option<CommandResult>,
    /// `None` for a command of an earlier time.
    pub started: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommandResult {
    Exit {
        code: i32,
        seconds: f64,
    },
    /// It hit the time limit, and the agent was told.
    TimedOut {
        seconds: f64,
    },
    /// Stopped by the user, or killed from outside.
    Stopped,
    /// It did not run at all. The output says why.
    Failed,
}

/// How a task ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Ending {
    Done { seconds: f64, commands: usize, tokens: u64, cost_usd: Option<f64> },
    Stopped { seconds: f64 },
    Failed { message: String },
}

pub struct RunningTask {
    pub started: Instant,
    /// The session's usage before this task, to know what the task alone cost.
    usage_before: Usage,
    /// Where this task's entries start.
    first_entry: usize,
    /// Where the text of this turn starts, to discard it on a retry.
    turn_start: usize,
    /// Set while the provider is not answering and the request will be sent again.
    pub retry: Option<Retry>,
    /// Since when we wait for the AI, if nothing else is going on.
    pub waiting_since: Instant,
    /// How many characters of the next command the AI has written. 0 if it is not writing one.
    pub command_characters: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Retry {
    pub reason: String,
    pub at: Instant,
}

/// What the sidebar dot shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Working { since: Instant },
    Done,
    Failed,
    Idle,
}

/// One line of the message list. Finished commands in a row fold into one line.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Entry(usize),
    /// At least two finished commands.
    Commands(Range<usize>),
    /// The task runs, but there is nothing to show yet.
    Thinking,
}

impl SessionState {
    pub fn new(details: SessionDetails) -> Self {
        Self {
            entries: entries_of(&details.messages),
            info: details.info,
            task: None,
            messages: details.messages,
            follow_ups: Vec::new(),
        }
    }

    /// The user sent a message. Shown at once, before the backend answers.
    pub fn start(&mut self, text: &str, now: Instant) {
        let text = text.trim();
        if self.info.title.is_empty() {
            self.info.title = title_of(text);
        }
        self.task = Some(RunningTask {
            started: now,
            usage_before: self.info.usage.clone(),
            first_entry: self.entries.len(),
            turn_start: self.entries.len() + 1,
            retry: None,
            waiting_since: now,
            command_characters: 0,
        });
        self.entries.push(Entry::User(text.into()));
        self.follow_ups.clear();
    }

    pub fn apply(&mut self, event: Event, now: Instant) {
        let Some(task) = &mut self.task else { return };
        if !matches!(event, Event::Retrying { .. }) {
            task.retry = None;
        }
        if !matches!(event, Event::WritingCommand { .. }) {
            task.command_characters = 0;
        }
        match event {
            // Each turn has its own reply, so that a retry can discard it.
            Event::Text { text } => match self.entries[task.turn_start..].last_mut() {
                Some(Entry::Reply(reply)) => reply.push_str(&text),
                _ => self.entries.push(Entry::Reply(text)),
            },
            Event::Retrying { reason, wait_s } => {
                task.retry = Some(Retry { reason, at: now + Duration::from_secs(wait_s) });
                task.waiting_since = now;
                self.entries.truncate(task.turn_start);
            }
            Event::WritingCommand { characters } => task.command_characters = characters,
            Event::ToolOutput { call_id, text } => {
                if let Some(command) = unfinished_command(&mut self.entries, &call_id) {
                    command.output.push_str(&text);
                }
            }
            Event::ToolStarted { call } => self.entries.push(Entry::Command(Command::started(&call, now))),
            Event::ToolFinished { call_id, output } => {
                task.waiting_since = now;
                if let Some(command) = unfinished_command(&mut self.entries, &call_id) {
                    command.finish(&output);
                }
            }
            Event::UsageUpdated { usage } => {
                self.info.usage = usage;
                task.turn_start = self.entries.len();
            }
            Event::Done { .. } => {
                let ending = self.done(now);
                let first = self.task.as_ref().map_or(0, |task| task.first_entry);
                self.follow_ups = follow_ups(&self.entries[first..], is_in_git(&self.info.folder));
                self.end(ending);
            }
            Event::Stopped => {
                let seconds = self.seconds(now);
                self.end(Ending::Stopped { seconds });
            }
            Event::Failed { message } => self.end(Ending::Failed { message }),
        }
    }

    fn done(&self, now: Instant) -> Ending {
        let Some(task) = &self.task else { return Ending::Stopped { seconds: 0.0 } };
        let (before, after) = (&task.usage_before, &self.info.usage);
        let is_command = |entry: &&Entry| matches!(entry, Entry::Command(_));
        Ending::Done {
            seconds: self.seconds(now),
            commands: self.entries[task.first_entry..].iter().filter(is_command).count(),
            tokens: (after.input_tokens + after.output_tokens)
                .saturating_sub(before.input_tokens + before.output_tokens),
            cost_usd: after.cost_usd.zip(before.cost_usd).map(|(after, before)| after - before),
        }
    }

    fn end(&mut self, ending: Ending) {
        stop_unfinished(&mut self.entries);
        self.entries.push(Entry::Ending(ending));
        self.task = None;
    }

    fn seconds(&self, now: Instant) -> f64 {
        self.task.as_ref().map_or(0.0, |task| (now - task.started).as_secs_f64())
    }

    pub fn is_working(&self) -> bool {
        self.task.is_some()
    }

    pub fn status(&self) -> Status {
        if let Some(task) = &self.task {
            return Status::Working { since: task.started };
        }
        match self.entries.last() {
            Some(Entry::Ending(Ending::Done { .. })) => Status::Done,
            Some(Entry::Ending(Ending::Failed { .. })) => Status::Failed,
            _ => Status::Idle,
        }
    }

    pub fn commands(&self) -> impl DoubleEndedIterator<Item = &Command> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Command(command) => Some(command),
            _ => None,
        })
    }

    pub fn running_command(&self) -> Option<&Command> {
        self.commands().rev().find(|command| command.result.is_none())
    }

    /// The last message of the user, to send it again.
    pub fn last_message(&self) -> Option<&str> {
        self.sent_message(0)
    }

    /// A message of the user, counted from the last one, which is 0.
    pub fn sent_message(&self, back: usize) -> Option<&str> {
        let mut sent = self.entries.iter().rev().filter_map(|entry| match entry {
            Entry::User(text) => Some(text.as_str()),
            _ => None,
        });
        sent.nth(back)
    }

    /// The last reply before an entry. This is what the copy button of an ending copies.
    pub fn reply_before(&self, entry: usize) -> Option<&str> {
        self.entries[..entry].iter().rev().find_map(|entry| match entry {
            Entry::Reply(text) => Some(text.as_str()),
            _ => None,
        })
    }

    /// What the user may want next. Empty unless a task has just finished.
    pub fn follow_ups(&self) -> &[&'static str] {
        &self.follow_ups
    }

    pub fn rows(&self) -> Vec<Row> {
        let is_finished = |entry: &Entry| matches!(entry, Entry::Command(command) if command.can_fold());
        let mut rows = Vec::new();
        let mut next = 0;
        while next < self.entries.len() {
            let finished = self.entries[next..].iter().take_while(|entry| is_finished(entry)).count();
            rows.push(match finished {
                0 | 1 => Row::Entry(next),
                _ => Row::Commands(next..next + finished),
            });
            next += finished.max(1);
        }
        let shows_progress = match self.entries.last() {
            // While a request is sent again, the last reply is of an earlier turn.
            Some(Entry::Reply(_)) => self.task.as_ref().is_some_and(|task| task.retry.is_none()),
            Some(Entry::Command(command)) => command.result.is_none(),
            _ => false,
        };
        if self.is_working() && !shows_progress {
            rows.push(Row::Thinking);
        }
        rows
    }
}

impl Command {
    fn started(call: &ToolCall, now: Instant) -> Self {
        Self { started: Some(now), ..Self::of(call) }
    }

    fn of(call: &ToolCall) -> Self {
        let text = call.input.get("command").and_then(|command| command.as_str());
        Self {
            call_id: call.id.clone(),
            text: text.unwrap_or(&call.tool).into(),
            output: String::new(),
            result: None,
            started: None,
        }
    }

    /// A command that hit the time limit keeps its own line, because the user should notice it.
    fn can_fold(&self) -> bool {
        self.result.as_ref().is_some_and(|result| !matches!(result, CommandResult::TimedOut { .. }))
    }

    /// Splits the text the AI sees into the output and how the command ended.
    pub fn finish(&mut self, text: &str) {
        let text = without_notes(text);
        let (output, last_line) = text.rsplit_once('\n').unwrap_or(("", text));
        (self.output, self.result) = match parse_result(last_line) {
            Some(result) => (output.into(), Some(result)),
            None => (text.into(), Some(CommandResult::Failed)),
        };
    }
}

/// Reads the line the bash tool ends with: `[exit 0, 1.2s]`.
fn parse_result(line: &str) -> Option<CommandResult> {
    let line = line.strip_prefix('[')?.strip_suffix(']')?;
    if let Some(rest) = line.strip_prefix("exit ") {
        let (code, seconds) = rest.split_once(", ")?;
        return Some(CommandResult::Exit { code: code.parse().ok()?, seconds: parse_seconds(seconds)? });
    }
    if let Some(rest) = line.strip_prefix("killed after ") {
        return Some(CommandResult::TimedOut { seconds: parse_seconds(rest.strip_suffix(" timeout")?)? });
    }
    let was_stopped = line.starts_with("killed by a signal") || line.starts_with("stopped ");
    was_stopped.then_some(CommandResult::Stopped)
}

fn parse_seconds(text: &str) -> Option<f64> {
    text.strip_suffix('s')?.parse().ok()
}

/// Removes the lines the backend adds for the AI at the end of a message, such as its usage.
fn without_notes(text: &str) -> &str {
    let mut text = text.trim_end();
    loop {
        let start = text.rfind('\n').map_or(0, |end| end + 1);
        if !text[start..].starts_with("[codez]") {
            return text;
        }
        text = text[..start].trim_end();
    }
}

fn is_in_git(folder: &Path) -> bool {
    folder.ancestors().any(|folder| folder.join(".git").exists())
}

fn entries_of(messages: &[Message]) -> Vec<Entry> {
    let mut entries = Vec::new();
    for message in messages {
        match message {
            Message::User { text } => {
                let text = without_notes(text);
                if !text.is_empty() {
                    entries.push(Entry::User(text.into()));
                }
            }
            Message::Assistant(reply) => {
                if !reply.text.trim().is_empty() {
                    entries.push(Entry::Reply(reply.text.clone()));
                }
                entries.extend(reply.tool_calls.iter().map(|call| Entry::Command(Command::of(call))));
            }
            Message::Output { call_id, text } => {
                if let Some(command) = unfinished_command(&mut entries, call_id) {
                    command.finish(text);
                }
            }
        }
    }
    stop_unfinished(&mut entries);
    entries
}

/// The last command with this id that still runs. Some providers use an id more than once.
fn unfinished_command<'a>(entries: &'a mut [Entry], call_id: &str) -> Option<&'a mut Command> {
    entries.iter_mut().rev().find_map(|entry| match entry {
        Entry::Command(command) if command.call_id == call_id && command.result.is_none() => Some(command),
        _ => None,
    })
}

/// A command without an output did not finish.
fn stop_unfinished(entries: &mut [Entry]) {
    for entry in entries {
        if let Entry::Command(command) = entry
            && command.result.is_none()
        {
            command.result = Some(CommandResult::Stopped);
        }
    }
}

/// Why a task failed, as far as it decides what the user can do about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Failure {
    NoKey,
    KeyRejected,
    /// The provider, or Ollama, does not answer.
    Unreachable,
    Other,
}

impl Failure {
    /// From the backend's message, such as `HTTP 401 Unauthorized: ...`.
    pub fn of(message: &str) -> Self {
        let starts = |starts: &[&str]| starts.iter().any(|start| message.starts_with(start));
        if starts(&["no API key"]) {
            Self::NoKey
        } else if starts(&["HTTP 401", "HTTP 403"]) {
            Self::KeyRejected
        } else if starts(&["connection problem", "HTTP 5", "Web call failed"]) {
            Self::Unreachable
        } else {
            Self::Other
        }
    }
}
