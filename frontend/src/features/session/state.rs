//! What one open session shows. Plain data: events go in, rows come out.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use codez_backend::{
    domain::{
        Event, Message, OpenQuestion, Plan, SessionDetails, SessionInfo, TaskEnd, ToolCall, Usage, title_of,
    },
    run::{Preflight, Run},
};

/// After this time without new text, the chat says that we wait.
const QUIET_TIME: Duration = Duration::from_secs(2);

use super::attachments::{Draft, Shown, shown_of};
use super::follow_ups::follow_ups;
use super::pipeline::{self, PlanCard, QuestionCard};
use super::plain_words::{PlainWords, names_an_error, plain_words};

/// While a command runs, at least this much of the end of its output is kept, in bytes.
pub const LIVE_OUTPUT: usize = 200_000;

pub struct SessionState {
    pub info: SessionInfo,
    pub entries: Vec<Entry>,
    /// Set while a task runs.
    pub task: Option<RunningTask>,
    /// The messages of the transcript, as of the last time the session was opened.
    pub messages: Vec<Message>,
    /// What the user may want next, after a finished task.
    follow_ups: Vec<&'static str>,
    /// Messages sent while the task runs, which the AI has not read yet, in order.
    pub waiting: Vec<Waiting>,
    /// Messages that the AI read before the app knew their ids.
    read_early: Vec<u64>,
    /// Where the pictures of the user's messages are stored.
    pub attachments: PathBuf,
    /// The plan of the session, if its agent made one. Kept up to date by [`Event::PlanUpdated`]; the app
    /// also sets it after the user approves, because no task may run then.
    pub plan: Option<Plan>,
    /// Questions that wait for an answer, of this session and its subchats, oldest first.
    pub questions: Vec<OpenQuestion>,
    /// The run of the approved plan, on its own branch. `None` before approval, and without git.
    pub run: Option<Run>,
    /// Whether a run can start in the folder, as of the last plan or approval.
    pub preflight: Option<Preflight>,
    /// Changes with every change of `entries` or `task`. See [`Self::revision`].
    revision: u64,
}

/// The last revision given to any session, so that no two states share one.
static LAST_REVISION: AtomicU64 = AtomicU64::new(0);

fn next_revision() -> u64 {
    LAST_REVISION.fetch_add(1, Ordering::Relaxed) + 1
}

/// A message sent while the task runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    /// Ours, to find it again.
    pub key: u64,
    /// The backend's, once it took the message. `None` before that, or if the task was ending.
    pub id: Option<u64>,
    /// The backend has not answered yet.
    pub is_pending: bool,
    pub draft: Draft,
}

/// One row in a session.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    User(String),
    /// What the user added to the message after it, such as pictures.
    Attached(Vec<Shown>),
    /// Markdown from the AI.
    Reply(String),
    Command(Command),
    /// A question of the `ask` tool, on its card.
    Question(QuestionCard),
    /// A plan of `plan submit`, on its card.
    Plan(PlanCard),
    Ending(Ending),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Command {
    pub call_id: String,
    pub text: String,
    /// What it printed. Grows while it runs; the final text replaces it.
    pub output: String,
    /// `None` while it runs.
    pub result: Option<CommandResult>,
    /// `None` for a command of an earlier time.
    pub started: Option<Instant>,
    /// When we saw it end, so that the signs that it ran can fade out.
    pub ended: Option<Instant>,
    /// The start of `output` was dropped while it ran.
    pub has_lost_start: bool,
    /// All it printed, once the user asked for it. `output` then has a cut in the middle.
    pub full_output: Option<Arc<str>>,
    /// What it did, if it went well and we are sure.
    pub plain_words: Option<PlainWords>,
    /// A `search` or `remember` call of the project index, not a shell command. `text` is its label, so the
    /// guesses about shell commands skip it.
    pub is_lookup: bool,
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

impl From<TaskEnd> for Ending {
    fn from(end: TaskEnd) -> Self {
        match end {
            TaskEnd::Done { seconds, commands, tokens, cost_usd } => {
                Self::Done { seconds, commands, tokens, cost_usd }
            }
            TaskEnd::Stopped { seconds } => Self::Stopped { seconds },
            TaskEnd::Failed { message } => Self::Failed { message },
        }
    }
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
    /// The user pressed Stop, and the task has not ended yet.
    pub is_stopping: bool,
    /// The failure card that Try again took away, to show it again if the task cannot start.
    taken_ending: Option<Ending>,
    /// The title before the first message gave one, for the same reason.
    title_before: String,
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
    /// The task runs, but nothing else on screen moves: we wait, or the AI writes a command.
    Thinking,
}

impl SessionState {
    /// `attachments` is the folder of the session's pictures.
    pub fn new(details: SessionDetails, attachments: PathBuf) -> Self {
        let mut entries = entries_of(&details.messages, &attachments);
        let ending = last_ending(&details.info, &entries);
        let follow_ups = match ending {
            Some(Ending::Done { .. }) => {
                // A last message of only pictures counts too.
                let question =
                    entries.iter().rposition(|entry| matches!(entry, Entry::User(_) | Entry::Attached(_)));
                follow_ups(&entries[question.unwrap_or(0)..], is_in_git(&details.info.folder))
            }
            _ => Vec::new(),
        };
        entries.extend(ending.map(Entry::Ending));
        Self {
            entries,
            info: details.info,
            task: None,
            messages: details.messages,
            follow_ups,
            waiting: Vec::new(),
            read_early: Vec::new(),
            attachments,
            plan: None,
            questions: Vec::new(),
            run: None,
            preflight: None,
            revision: next_revision(),
        }
    }

    /// Another number after every change to the entries or the task, and in every other session. So the
    /// screen can skip its work when it is the same. While a task runs, [`Self::rows`] also change with
    /// time alone.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn changed(&mut self) {
        self.revision = next_revision();
    }

    /// The user sent a message. Shown at once, before the backend answers.
    pub fn start(&mut self, draft: &Draft, now: Instant) {
        self.changed();
        // Try again goes on from the failure, so its card makes way for what comes now.
        let mut taken_ending = None;
        if draft.is_empty() && matches!(self.entries.last(), Some(Entry::Ending(Ending::Failed { .. }))) {
            taken_ending = match self.entries.pop() {
                Some(Entry::Ending(ending)) => Some(ending),
                _ => None,
            };
        }
        let title_before = self.info.title.clone();
        if self.info.title.is_empty() {
            self.info.title = title_of(&draft.title_text());
        }
        self.task = Some(RunningTask {
            started: now,
            usage_before: self.info.usage.clone(),
            first_entry: self.entries.len(),
            turn_start: self.entries.len(),
            retry: None,
            waiting_since: now,
            command_characters: 0,
            is_stopping: false,
            taken_ending,
            title_before,
        });
        self.push_message(draft);
        if let Some(task) = &mut self.task {
            // Try again sends no new message, so the reply starts right here.
            task.turn_start = self.entries.len();
        }
        self.follow_ups.clear();
    }

    /// The task could not start, so the message it showed is taken out again, and the failure card and the
    /// title are as before.
    pub fn undo_start(&mut self) {
        self.changed();
        if let Some(task) = self.task.take() {
            self.entries.truncate(task.first_entry);
            self.entries.extend(task.taken_ending.map(Entry::Ending));
            self.info.title = task.title_before;
        }
    }

    fn push_message(&mut self, draft: &Draft) {
        if !draft.items.is_empty() {
            self.entries.push(Entry::Attached(draft.shown()));
        }
        let text = draft.text.trim();
        if !text.is_empty() {
            self.entries.push(Entry::User(text.into()));
        }
    }

    /// The backend took a waiting message.
    pub fn set_waiting_id(&mut self, key: u64, id: u64) {
        self.changed();
        if let Some(position) = self.read_early.iter().position(|early| *early == id) {
            self.read_early.remove(position);
            if let Some(index) = self.waiting.iter().position(|waiting| waiting.key == key) {
                let waiting = self.waiting.remove(index);
                self.read(&waiting.draft);
            }
            return;
        }
        if let Some(waiting) = self.waiting.iter_mut().find(|waiting| waiting.key == key) {
            waiting.id = Some(id);
            waiting.is_pending = false;
        }
    }

    /// Keeps the plan and the open questions, also those of subchats. True if the event is only that.
    fn take_pipeline_event(&mut self, event: &Event) -> bool {
        match event {
            Event::PlanUpdated { plan } => self.plan = Some((**plan).clone()),
            Event::QuestionAsked { question } => {
                self.questions.retain(|open| open.id != question.id);
                self.questions.push((**question).clone());
            }
            Event::QuestionAnswered { id, answer } => {
                self.questions.retain(|open| open.id != *id);
                if let Some(Entry::Question(card)) = pipeline::waiting_card(&mut self.entries, id) {
                    card.answer = Some(answer.clone());
                }
            }
            Event::Subchat { event, .. } => match &**event {
                Event::QuestionAsked { .. } | Event::QuestionAnswered { .. } => {
                    return self.take_pipeline_event(event);
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// A message the AI has read now: it goes into the chat, and the reply after it is a new one.
    fn read(&mut self, draft: &Draft) {
        self.push_message(draft);
        if let Some(task) = &mut self.task {
            task.turn_start = self.entries.len();
        }
    }

    pub fn apply(&mut self, event: Event, now: Instant) {
        self.changed();
        if self.take_pipeline_event(&event) {
            return;
        }
        let Some(task) = &mut self.task else { return };
        if !matches!(event, Event::Retrying { .. }) {
            task.retry = None;
        }
        if !matches!(event, Event::WritingCommand { .. }) {
            task.command_characters = 0;
        }
        match event {
            // Each turn has its own reply, so that a retry can discard it.
            Event::Text { text } => {
                task.waiting_since = now;
                match self.entries[task.turn_start..].last_mut() {
                    Some(Entry::Reply(reply)) => reply.push_str(&text),
                    _ => self.entries.push(Entry::Reply(text)),
                }
            }
            Event::Retrying { reason, wait_s } => {
                task.retry = Some(Retry { reason, at: now + Duration::from_secs(wait_s) });
                task.waiting_since = now;
                self.entries.truncate(task.turn_start);
            }
            Event::WritingCommand { characters } => task.command_characters = characters,
            Event::ToolStarted { call } => {
                let card = pipeline::card_of(&call);
                self.entries.push(card.unwrap_or_else(|| Entry::Command(Command::started(&call, now))));
                pipeline::number_plans(&mut self.entries);
            }
            Event::ToolOutput { call_id, text } => {
                if let Some(command) = unfinished_command(&mut self.entries, &call_id) {
                    command.print(&text);
                }
            }
            Event::ToolFinished { call_id, output } => {
                task.waiting_since = now;
                if !pipeline::finish_card(&mut self.entries, &call_id, &output)
                    && let Some(command) = unfinished_command(&mut self.entries, &call_id)
                {
                    command.finish(&output);
                }
            }
            Event::UsageUpdated { usage } => {
                self.info.usage = usage;
                task.waiting_since = now;
                task.turn_start = self.entries.len();
            }
            Event::MessagesRead { ids } => {
                for id in ids {
                    match self.waiting.iter().position(|waiting| waiting.id == Some(id)) {
                        Some(index) => {
                            let waiting = self.waiting.remove(index);
                            self.read(&waiting.draft);
                        }
                        None => self.read_early.push(id),
                    }
                }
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
            // The app gives these to the subchat itself.
            Event::SubchatStarted { .. } | Event::Subchat { .. } => {}
            // Taken by `take_pipeline_event`.
            Event::PlanUpdated { .. } | Event::QuestionAsked { .. } | Event::QuestionAnswered { .. } => {}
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
        self.read_early.clear();
    }

    fn seconds(&self, now: Instant) -> f64 {
        self.task.as_ref().map_or(0.0, |task| (now - task.started).as_secs_f64())
    }

    pub fn is_working(&self) -> bool {
        self.task.is_some()
    }

    pub fn is_stopping(&self) -> bool {
        self.task.as_ref().is_some_and(|task| task.is_stopping)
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

    /// The place among the commands of the command at this entry.
    pub fn place_of_command(&self, entry: usize) -> Option<usize> {
        let is_command = |entry: &&Entry| matches!(entry, Entry::Command(_));
        self.entries.get(entry).filter(is_command)?;
        Some(self.entries[..entry].iter().filter(is_command).count())
    }

    /// The command at this place among the commands.
    pub fn command_mut(&mut self, place: usize) -> Option<&mut Command> {
        self.changed();
        let mut commands = self.entries.iter_mut().filter_map(|entry| match entry {
            Entry::Command(command) => Some(command),
            _ => None,
        });
        commands.nth(place)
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

    /// What the user may want next. Empty unless a task has just finished.
    pub fn follow_ups(&self) -> &[&'static str] {
        &self.follow_ups
    }

    pub fn rows(&self) -> Vec<Row> {
        self.rows_from(0)
    }

    /// The rows from this entry on. It must be the first entry of a row of [`Self::rows`].
    pub fn rows_from(&self, first: usize) -> Vec<Row> {
        let is_finished = |entry: &Entry| matches!(entry, Entry::Command(command) if command.can_fold());
        // A quick command after another one would show for a moment, and then go into the line of the
        // commands. So the chat goes on thinking, and the line only counts it when it is done.
        let is_last_hidden = match self.entries.as_slice() {
            [.., before, Entry::Command(last)] => last.is_quick() && is_finished(before),
            _ => false,
        };
        let entries = &self.entries[..self.entries.len() - usize::from(is_last_hidden)];
        let mut rows = Vec::new();
        let mut next = first;
        while next < entries.len() {
            let finished = entries[next..].iter().take_while(|entry| is_finished(entry)).count();
            rows.push(match finished {
                0 | 1 => Row::Entry(next),
                _ => Row::Commands(next..next + finished),
            });
            next += finished.max(1);
        }
        if self.task.as_ref().is_some_and(|task| is_last_hidden || !self.shows_progress(task)) {
            rows.push(Row::Thinking);
        }
        rows
    }

    /// Whether the last entry itself shows that the task goes on.
    fn shows_progress(&self, task: &RunningTask) -> bool {
        if task.command_characters > 0 {
            return false;
        }
        match self.entries.last() {
            // A reply before `turn_start` is finished.
            Some(Entry::Reply(_)) => {
                task.turn_start < self.entries.len() && task.waiting_since.elapsed() < QUIET_TIME
            }
            Some(Entry::Command(command)) => command.result.is_none(),
            // The card says that it waits for the user.
            Some(entry) => pipeline::is_waiting_card(entry),
            None => false,
        }
    }

    /// Whether a question card waits for the user's answer.
    pub fn waits_for_answer(&self) -> bool {
        self.entries.iter().any(|entry| matches!(entry, Entry::Question(card) if card.is_waiting()))
    }

    /// The question card of this call.
    pub fn question_card(&self, call_id: &str) -> Option<&QuestionCard> {
        self.entries.iter().find_map(|entry| match entry {
            Entry::Question(card) if card.call_id == call_id => Some(card),
            _ => None,
        })
    }

    /// The plan card of this version.
    pub fn plan_card(&self, version: u32) -> Option<&PlanCard> {
        self.entries.iter().find_map(|entry| match entry {
            Entry::Plan(card) if card.version() == version => Some(card),
            _ => None,
        })
    }

    /// The user answered a question on its card. Shown at once; the tool's output says the same later.
    pub fn answer_card(&mut self, call_id: &str, answer: &str) {
        self.changed();
        if let Some(Entry::Question(card)) = pipeline::waiting_card(&mut self.entries, call_id) {
            card.answer = Some(answer.to_owned());
        }
        self.questions.retain(|open| open.id != call_id);
    }

    /// The user approved this version of the plan on its card.
    pub fn approve_card(&mut self, version: u32) {
        self.changed();
        for entry in &mut self.entries {
            if let Entry::Plan(card) = entry
                && card.version() == version
            {
                card.is_approved = true;
            }
        }
        if let Some(plan) = self.plan.as_mut().filter(|plan| plan.version == version) {
            plan.approved = Some(version);
        }
    }

    /// The plan and the open questions, as the backend has them now.
    pub fn set_pipeline(&mut self, plan: Option<Plan>, questions: Option<Vec<OpenQuestion>>) {
        self.changed();
        if plan.is_some() {
            self.plan = plan;
        }
        if let Some(questions) = questions {
            self.questions = questions;
        }
    }

    /// The run of the session and whether one can start, as the backend has them now.
    pub fn set_run(&mut self, run: Option<Run>, preflight: Option<Preflight>) {
        self.changed();
        self.run = run;
        self.preflight = preflight;
    }

    /// The newest version among the plan cards.
    pub fn newest_plan(&self) -> u32 {
        pipeline::newest_plan(&self.entries)
    }
}

/// Most commands take less. Until then nothing says that one runs, because it would only flash.
pub const NOTICE_TIME: Duration = Duration::from_millis(400);

impl Command {
    /// It runs, but not long enough to show it.
    pub fn is_quick(&self) -> bool {
        self.result.is_none() && self.started.is_some_and(|started| started.elapsed() < NOTICE_TIME)
    }

    fn started(call: &ToolCall, now: Instant) -> Self {
        Self { started: Some(now), ..Self::of(call) }
    }

    fn of(call: &ToolCall) -> Self {
        Self {
            call_id: call.id.clone(),
            text: pipeline::lookup_text(call).unwrap_or_else(|| call.label()),
            is_lookup: call.tool != "bash",
            ..Self::default()
        }
    }

    /// A command that hit the time limit keeps its own line, because the user should notice it.
    fn can_fold(&self) -> bool {
        self.result.as_ref().is_some_and(|result| !matches!(result, CommandResult::TimedOut { .. }))
    }

    /// More output while it runs. Only the end is kept, so that a command can print for hours.
    fn print(&mut self, text: &str) {
        self.output.push_str(text);
        if self.output.len() <= 2 * LIVE_OUTPUT {
            return;
        }
        let from = self.output.len() - LIVE_OUTPUT;
        let line = self.output.as_bytes()[from..].iter().position(|byte| *byte == b'\n');
        let start = line.map_or_else(|| self.output.ceil_char_boundary(from), |line| from + line + 1);
        self.output.drain(..start);
        self.has_lost_start = true;
    }

    /// The longest output we have.
    pub fn shown_output(&self) -> &str {
        self.full_output.as_deref().unwrap_or(&self.output)
    }

    /// Where the line stands that the backend puts in place of the middle of a long output:
    /// `...[5 bytes cut; full output: FILE]...`. `None` if nothing is missing in the middle.
    pub fn cut(&self) -> Option<Range<usize>> {
        if self.full_output.is_some() || self.result.is_none() {
            return None;
        }
        let mut start = 0;
        self.output.split_inclusive('\n').find_map(|line| {
            let place = start..start + line.trim_end().len();
            start += line.len();
            let (bytes, _) = line.strip_prefix("...[")?.split_once(" bytes cut; full output: ")?;
            let is_cut = bytes.parse::<u64>().is_ok() && line.trim_end().ends_with("]...");
            is_cut.then_some(place)
        })
    }

    /// Splits the text the AI sees into the output and how the command ended.
    pub fn finish(&mut self, text: &str) {
        let text = without_notes(text);
        let (output, last_line) = text.rsplit_once('\n').unwrap_or(("", text));
        (self.output, self.result) = match parse_result(last_line) {
            Some(result) => (output.into(), Some(result)),
            None => (text.into(), Some(CommandResult::Failed)),
        };
        self.has_lost_start = false;
        self.ended = self.started.map(|_| Instant::now());
        let went_well = matches!(self.result, Some(CommandResult::Exit { code: 0, .. }));
        let is_sure = went_well && !names_an_error(&self.output);
        self.plain_words = if is_sure && !self.is_lookup { plain_words(&self.text) } else { None };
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

/// How the last task ended, for a session from disk. If a message follows it, the app was closed before
/// that one was answered, and "Done" would be wrong.
fn last_ending(info: &SessionInfo, entries: &[Entry]) -> Option<Ending> {
    let ending = Ending::from(info.last_task.clone()?);
    let is_unanswered = matches!(entries.last(), None | Some(Entry::User(_) | Entry::Attached(_)));
    (!is_unanswered || !matches!(ending, Ending::Done { .. })).then_some(ending)
}

fn entries_of(messages: &[Message], attachments: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for message in messages {
        match message {
            Message::User { text, attached } => {
                if !attached.is_empty() {
                    entries.push(Entry::Attached(shown_of(attached, attachments)));
                }
                let text = without_notes(text);
                if !text.is_empty() {
                    entries.push(Entry::User(text.into()));
                }
            }
            Message::Assistant(reply) => {
                if !reply.text.trim().is_empty() {
                    entries.push(Entry::Reply(reply.text.clone()));
                }
                let entry =
                    |call| pipeline::card_of(call).unwrap_or_else(|| Entry::Command(Command::of(call)));
                entries.extend(reply.tool_calls.iter().map(entry));
            }
            Message::Output { call_id, text } => {
                if pipeline::finish_card(&mut entries, call_id, text) {
                    continue;
                }
                if let Some(command) = unfinished_command(&mut entries, call_id) {
                    command.finish(text);
                }
            }
        }
    }
    stop_unfinished(&mut entries);
    pipeline::number_plans(&mut entries);
    pipeline::close_passed(&mut entries);
    entries
}

/// The first command with this id that still runs. Some providers use an id more than once, also in one
/// reply, and the outputs come in the order of the calls.
fn unfinished_command<'a>(entries: &'a mut [Entry], call_id: &str) -> Option<&'a mut Command> {
    entries.iter_mut().find_map(|entry| match entry {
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
            command.ended = command.started.map(|_| Instant::now());
        }
    }
}

/// Why a task failed, as far as it decides what the user can do about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Failure {
    NoKey,
    KeyRejected,
    NoSuchModel,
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
        } else if message.starts_with("The model ") && message.contains(" does not exist") {
            // The backend writes this only when the provider names the model. Any other 404, such as a
            // wrong address, stays `Other`.
            Self::NoSuchModel
        } else if starts(&["connection problem", "HTTP 5", "Web call failed"]) {
            Self::Unreachable
        } else {
            Self::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened() -> SessionState {
        let info = SessionInfo {
            id: "1".into(),
            folder: "F:/AI/Codez".into(),
            title: String::new(),
            model: None,
            last_task: None,
            is_pinned: false,
            is_archived: false,
            parent: None,
            created_at: 0,
            updated_at: 0,
            usage: Usage::default(),
        };
        SessionState::new(SessionDetails { info, messages: Vec::new() }, PathBuf::new())
    }

    #[test]
    fn a_send_that_cannot_start_keeps_the_title() {
        let mut session = opened();
        session.start(&"Add retry to the client".into(), Instant::now());
        assert!(!session.info.title.is_empty());
        session.undo_start();
        assert!(session.info.title.is_empty());
        assert!(session.entries.is_empty());
    }

    #[test]
    fn a_retry_that_cannot_start_keeps_the_failure() {
        let mut session = opened();
        let now = Instant::now();
        session.start(&"Add retry to the client".into(), now);
        session.apply(Event::Failed { message: "the network is down".into() }, now);
        let before = session.entries.clone();
        session.start(&Draft::default(), now);
        assert_ne!(session.entries, before);
        session.undo_start();
        assert_eq!(session.entries, before);
    }
}
