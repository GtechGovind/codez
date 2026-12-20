//! The cards of the pipeline in the chat, as plain data: a question of the `ask` tool, and a plan of
//! `plan submit`. The other `plan` actions stay lines about commands, with words of their own.
//! See `.context/pipeline.md`, "Phase 1".

use codez_backend::{
    domain::{Check, Plan, PlanInput, PlanTask, Question, Size, TaskStatus, ToolCall},
    run::{BeforeRun, Preflight},
};
use serde_json::Value;

use super::state::{Command, CommandResult, Entry};

/// The composer's placeholder while a question card waits: a message answers it too.
pub const ANSWER_PLACEHOLDER: &str = "Reply, or pick an answer above…";

/// What the ask tool's output starts with.
const ANSWER: &str = "Answer: ";

/// A question an agent asked, on its card.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionCard {
    /// The id of the `ask` call, which is also the id of the question.
    pub call_id: String,
    pub question: Question,
    /// `None` while it waits. Empty if the chat went on without an answer.
    pub answer: Option<String>,
}

impl QuestionCard {
    pub fn is_waiting(&self) -> bool {
        self.answer.is_none()
    }

    /// The option picked when the card shows: the suggested one, or else the first. A risky question
    /// without a suggestion starts with nothing picked, so that one Enter cannot choose for the user.
    pub fn first_pick(&self) -> Option<usize> {
        let count = self.question.options.len();
        let suggested = self.question.suggested.filter(|index| *index < count);
        match self.question.risky {
            true => suggested,
            false => suggested.or((count > 0).then_some(0)),
        }
    }

    /// The keys under the card. Esc skips only where a suggested answer can be used.
    pub fn key_hint(&self) -> &'static str {
        match self.suggested_answer() {
            Some(_) => "↑↓ move · Enter answers · Esc skips (the suggested answer is used)",
            None => "↑↓ move · Enter answers",
        }
    }

    /// The text of the answer when these options are picked.
    pub fn answer_of(&self, picked: &[usize]) -> String {
        let labels: Vec<&str> = picked
            .iter()
            .filter_map(|index| self.question.options.get(*index))
            .map(|choice| choice.label.as_str())
            .collect();
        labels.join("; ")
    }

    /// The answer of Esc: the suggested option, if there is one.
    pub fn suggested_answer(&self) -> Option<String> {
        let index = self.question.suggested?;
        self.question.options.get(index).map(|choice| choice.label.clone())
    }

    /// The right end of the card's header.
    pub fn safety(&self) -> Option<&'static str> {
        if self.question.risky {
            return Some("Risky · waits for you");
        }
        self.question.fallback().map(|_| "safe · suggested answer used in 30 min if you're away")
    }

    /// `From SDE · T3 picker → via Lead`, for a question the lead passes on.
    pub fn relayed_from(&self) -> Option<String> {
        let from = self.question.from.trim();
        (!from.is_empty()).then(|| format!("From {from} → via Lead"))
    }

    /// The message that answers it when no agent waits for the answer any more.
    pub fn answer_message(&self, answer: &str) -> String {
        format!("Answer to “{}”: {answer}", self.question.question.trim())
    }
}

/// A plan the lead submitted, on its card.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanCard {
    /// The id of the `plan submit` call.
    pub call_id: String,
    /// As submitted. Its `version` counts the submits of the session.
    pub plan: Plan,
    /// What the tool returned. `None` while it waits. Empty if the chat went on without an answer.
    pub answer: Option<String>,
    /// The user approved it here, or the tool said so.
    pub is_approved: bool,
}

impl PlanCard {
    pub fn version(&self) -> u32 {
        self.plan.version
    }

    pub fn is_waiting(&self) -> bool {
        self.answer.is_none() && !self.is_approved
    }

    /// The message that approves it when no agent waits for the answer any more.
    pub fn approve_message(&self) -> String {
        format!("Approved plan v{}. Start.", self.version())
    }
}

/// How a plan card shows.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanLook {
    /// The whole card, with Approve. `is_fix`: an earlier version was approved.
    Waiting { is_fix: bool },
    /// One line with a bar: this version is the approved one.
    Approved { done: usize, total: usize },
    /// One line: a newer version took its place.
    Replaced { by: u32 },
    /// One line: the user answered with a change request.
    Answered,
}

/// How the card shows, given the session's plan now and the newest version among the cards.
pub fn plan_look(card: &PlanCard, current: Option<&Plan>, newest: u32) -> PlanLook {
    let version = card.version();
    if let Some(current) = current {
        if current.approved == Some(version) || (card.is_approved && current.version == version) {
            let (done, total) = current.progress();
            return PlanLook::Approved { done, total };
        }
        let newer = current.version.max(newest);
        if version < newer {
            return PlanLook::Replaced { by: newer };
        }
        if card.answer.is_some() {
            return PlanLook::Answered;
        }
        let is_fix = current.approved.is_some_and(|approved| approved < version);
        return PlanLook::Waiting { is_fix };
    }
    if card.is_approved {
        let (done, total) = card.plan.progress();
        return PlanLook::Approved { done, total };
    }
    if version < newest {
        return PlanLook::Replaced { by: newest };
    }
    match card.answer {
        Some(_) => PlanLook::Answered,
        None => PlanLook::Waiting { is_fix: false },
    }
}

/// The card of an `ask` or a `plan submit` call. `None` for any other call, or one whose input is wrong:
/// that stays a command line.
pub fn card_of(call: &ToolCall) -> Option<Entry> {
    match call.tool.as_str() {
        "ask" => {
            let question = Question::from_input(&call.input).ok()?;
            Some(Entry::Question(QuestionCard { call_id: call.id.clone(), question, answer: None }))
        }
        "plan" => match PlanInput::from_input(&call.input).ok()? {
            PlanInput::Submit { size, sees, risks, not_included, tasks, baseline } => {
                let plan = Plan {
                    version: 0,
                    size,
                    sees,
                    risks,
                    not_included,
                    tasks,
                    decisions: Vec::new(),
                    baseline,
                    approved: None,
                    is_finished: false,
                };
                Some(Entry::Plan(PlanCard {
                    call_id: call.id.clone(),
                    plan,
                    answer: None,
                    is_approved: false,
                }))
            }
            _ => None,
        },
        _ => None,
    }
}

/// What the command line says for a call that has no card: `plan: Moved T3 to review`. `None` for the
/// usual tools.
pub fn lookup_text(call: &ToolCall) -> Option<String> {
    match call.tool.as_str() {
        "plan" => Some(format!("plan: {}", plan_label(&call.input))),
        "ask" => Some("ask: Asked a question".into()),
        "run" => Some(format!("run: {}", run_label(&call.input))),
        "agent" => Some(format!("agent: {}", agent_label(&call.input))),
        _ => None,
    }
}

/// A `run` action in plain words: `Merged T1`.
pub fn run_label(input: &Value) -> String {
    let task = input.get("task").and_then(Value::as_str).unwrap_or("a task");
    match input.get("action").and_then(Value::as_str) {
        Some("merge") => format!("Merged {task}"),
        Some("worktree") => format!("Made a worktree for {task}"),
        _ => "Checked the run".into(),
    }
}

/// An `agent` action in plain words: `Started helper Cache for T2`.
pub fn agent_label(input: &Value) -> String {
    let text = |key| input.get(key).and_then(Value::as_str).unwrap_or_default().trim();
    match input.get("action").and_then(Value::as_str) {
        Some("start") => match text("task") {
            "" => format!("Started helper {}", text("name")),
            task => format!("Started helper {} for {task}", text("name")),
        },
        Some("wait") => "Waited for helpers".into(),
        Some("message") => "Sent a helper a message".into(),
        Some("answer") => "Answered a helper".into(),
        Some("stop") => "Stopped a helper".into(),
        _ => "Listed the helpers".into(),
    }
}

/// A `plan` action in plain words: `Moved T3 to review`, `Recorded a decision`, `Plan: tiny change`.
pub fn plan_label(input: &Value) -> String {
    let Ok(action) = PlanInput::from_input(input) else {
        return match input.get("action").and_then(Value::as_str) {
            Some("submit") => "Wrote a plan".into(),
            _ => "Updated the plan".into(),
        };
    };
    match action {
        PlanInput::Submit { .. } => "Wrote a plan".into(),
        PlanInput::Tiny { .. } => "Plan: tiny change".into(),
        PlanInput::Task { id, status, .. } => match status {
            TaskStatus::Building => format!("Started {id}"),
            TaskStatus::Done => format!("Marked {id} done"),
            TaskStatus::Dropped => format!("Dropped {id}"),
            TaskStatus::Blocked => format!("Marked {id} blocked"),
            TaskStatus::Redo => format!("Sent {id} back to redo"),
            status => format!("Moved {id} to {}", status.name()),
        },
        PlanInput::Decide { .. } => "Recorded a decision".into(),
        PlanInput::Finish => "Finished the plan".into(),
        PlanInput::Show => "Read the plan".into(),
    }
}

/// What a tool printed, without the line of how it ended, and whether it went well.
pub fn read_output(text: &str) -> (String, bool) {
    let mut command = Command::default();
    command.finish(text);
    let went_well = match command.result {
        Some(CommandResult::Exit { code, .. }) => code == 0,
        // The tool printed no exit line: only a refusal says so.
        Some(CommandResult::Failed) => !command.output.starts_with("The tool could not run"),
        _ => false,
    };
    (command.output.trim().to_owned(), went_well)
}

/// The answer in the output of `ask`: `Answer: Yes` gives `Yes`.
pub fn answer_text(output: &str) -> String {
    let first = output.lines().next().unwrap_or_default();
    first.strip_prefix(ANSWER).unwrap_or(first).trim().to_owned()
}

/// Whether the output of `plan submit` says that the user approved it.
pub fn says_approved(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("approved") && !lower.contains("not approved")
}

/// `Big · 5 tasks · 2 waves`, or `Normal · 3 tasks`.
pub fn plan_chip(plan: &Plan) -> String {
    let size = match plan.size {
        Size::Tiny => "Tiny",
        Size::Normal => "Normal",
        Size::Big => "Big",
    };
    let tasks = match plan.tasks.len() {
        1 => "1 task".to_owned(),
        count => format!("{count} tasks"),
    };
    match plan.size {
        Size::Big => {
            let waves = waves(&plan.tasks);
            let waves = if waves == 1 { "1 wave".to_owned() } else { format!("{waves} waves") };
            format!("{size} · {tasks} · {waves}")
        }
        _ => format!("{size} · {tasks}"),
    }
}

/// How many waves the tasks need at least: the longest chain of `needs`.
pub fn waves(tasks: &[PlanTask]) -> usize {
    tasks.iter().map(|task| wave_of(tasks, task, 0)).max().unwrap_or(0)
}

fn wave_of(tasks: &[PlanTask], task: &PlanTask, depth: usize) -> usize {
    // A loop of needs is refused by the tool; this only keeps a wrong transcript from hanging.
    if depth > tasks.len() {
        return 1;
    }
    let needed = task.needs.iter().filter_map(|id| tasks.iter().find(|other| other.id == *id));
    1 + needed.map(|other| wave_of(tasks, other, depth + 1)).max().unwrap_or(0)
}

/// The small line below a task's title: `pricing.rs, usage/* · after T1`, or `· wave 1` in a big plan.
pub fn task_detail(task: &PlanTask, size: Size) -> String {
    let mut parts = Vec::new();
    if !task.files.is_empty() {
        parts.push(task.files.join(", "));
    }
    if !task.needs.is_empty() {
        parts.push(format!("after {}", task.needs.join(", ")));
    } else if size == Size::Big {
        parts.push("wave 1".into());
    }
    parts.join(" · ")
}

/// The words of a check.
pub fn check_label(check: Check) -> &'static str {
    match check {
        Check::NewTest => "new test",
        Check::StaysGreen => "stays green",
        Check::YouCheck => "you check",
    }
}

/// Gives the plan cards their versions, in the order of the submits.
pub fn number_plans(entries: &mut [Entry]) {
    let mut version = 0;
    for entry in entries {
        if let Entry::Plan(card) = entry {
            version += 1;
            card.plan.version = version;
        }
    }
}

/// The newest version among the plan cards.
pub fn newest_plan(entries: &[Entry]) -> u32 {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Plan(card) => Some(card.version()),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// The card of this call that still waits for its output.
pub fn waiting_card<'a>(entries: &'a mut [Entry], call_id: &str) -> Option<&'a mut Entry> {
    entries.iter_mut().find(|entry| match entry {
        Entry::Question(card) => card.call_id == call_id && card.answer.is_none(),
        Entry::Plan(card) => card.call_id == call_id && card.answer.is_none(),
        _ => false,
    })
}

/// The tool ended with this output. A card whose call was refused becomes a failed command line, as the
/// agent then has to try again. True if it was a card.
pub fn finish_card(entries: &mut [Entry], call_id: &str, text: &str) -> bool {
    let Some(entry) = waiting_card(entries, call_id) else { return false };
    let (output, went_well) = read_output(text);
    if !went_well {
        let label = match entry {
            Entry::Question(_) => "ask: Asked a question",
            _ => "plan: Wrote a plan",
        };
        let mut command =
            Command { call_id: call_id.into(), text: label.into(), is_lookup: true, ..Command::default() };
        command.finish(text);
        *entry = Entry::Command(command);
        number_plans(entries);
        return true;
    }
    match entry {
        Entry::Question(card) => card.answer = Some(answer_text(&output)),
        Entry::Plan(card) => {
            card.is_approved |= says_approved(&output);
            card.answer = Some(output);
        }
        _ => {}
    }
    true
}

/// In a transcript, a card that never got its output but that the chat went past is closed: a message
/// of the user came after it. That message may be the answer the app sent for it.
pub fn close_passed(entries: &mut [Entry]) {
    let messages: Vec<(usize, String)> = (0..)
        .zip(entries.iter())
        .filter_map(|(index, entry)| match entry {
            Entry::User(text) => Some((index, text.clone())),
            _ => None,
        })
        .collect();
    for (index, entry) in entries.iter_mut().enumerate() {
        let mut later =
            messages.iter().filter(|(at, _)| *at > index).map(|(_, text)| text.as_str()).peekable();
        if later.peek().is_none() {
            continue;
        }
        match entry {
            Entry::Question(card) if card.answer.is_none() => {
                let start = card.answer_message("");
                let answer = later.find_map(|text| text.strip_prefix(start.as_str()));
                card.answer = Some(answer.unwrap_or_default().trim().to_owned());
            }
            Entry::Plan(card) if card.is_waiting() => {
                let approval = card.approve_message();
                card.is_approved = later.any(|text| text.trim() == approval);
                card.answer = Some(String::new());
            }
            _ => {}
        }
    }
}

/// Whether this entry is a card that waits for the user.
pub fn is_waiting_card(entry: &Entry) -> bool {
    match entry {
        Entry::Question(card) => card.is_waiting(),
        Entry::Plan(card) => card.is_waiting(),
        _ => false,
    }
}

/// Where the question at this entry stands among the questions of its turn from the same asker:
/// `(n, m)`, counted from 1. A turn ends at a message of the user.
pub fn question_number(entries: &[Entry], entry: usize) -> Option<(usize, usize)> {
    let Some(Entry::Question(card)) = entries.get(entry) else { return None };
    let start =
        entries[..entry].iter().rposition(|other| matches!(other, Entry::User(_))).map_or(0, |at| at + 1);
    let end = entries[entry..]
        .iter()
        .position(|other| matches!(other, Entry::User(_)))
        .map_or(entries.len(), |at| entry + at);
    let same_asker =
        |other: &Entry| matches!(other, Entry::Question(other) if other.question.from == card.question.from);
    let n = entries[start..=entry].iter().filter(|other| same_asker(other)).count();
    let m = entries[start..end].iter().filter(|other| same_asker(other)).count();
    Some((n, m))
}

/// The words of the number of a waiting question: `Question 2 of 3`, `Question 2` for the newest of several,
/// since the asker does not say how many follow, and nothing for the only one.
pub fn number_label((n, m): (usize, usize)) -> Option<String> {
    match (n, m) {
        (_, 0 | 1) => None,
        (n, m) if n == m => Some(format!("Question {n}")),
        (n, m) => Some(format!("Question {n} of {m}")),
    }
}

/// How a task of a plan fix differs from the approved plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskChange {
    Added,
    /// Its title, files, needs or check changed.
    Changed,
    Same,
    /// In the approved plan, not in the fix.
    Removed,
}

impl TaskChange {
    /// `+`, `~`, `=` or `−`.
    pub fn mark(self) -> &'static str {
        match self {
            TaskChange::Added => "+",
            TaskChange::Changed => "~",
            TaskChange::Same => "=",
            TaskChange::Removed => "−",
        }
    }
}

/// How this task differs from the task with its id in the approved plan.
pub fn task_change(approved: &[PlanTask], task: &PlanTask) -> TaskChange {
    match approved.iter().find(|old| old.id == task.id) {
        None => TaskChange::Added,
        Some(old)
            if old.title.trim() == task.title.trim()
                && old.files == task.files
                && old.needs == task.needs
                && old.check == task.check =>
        {
            TaskChange::Same
        }
        Some(_) => TaskChange::Changed,
    }
}

/// The tasks of the approved plan that the fix leaves out.
pub fn removed_tasks<'a>(approved: &'a [PlanTask], fix: &[PlanTask]) -> Vec<&'a PlanTask> {
    approved.iter().filter(|old| fix.iter().all(|task| task.id != old.id)).collect()
}

/// `2 new · 1 changed · 1 removed · 3 the same`, for the header of a plan fix.
pub fn change_summary(approved: &[PlanTask], fix: &[PlanTask]) -> String {
    let count = |change| fix.iter().filter(|task| task_change(approved, task) == change).count();
    let parts = [
        (count(TaskChange::Added), "new"),
        (count(TaskChange::Changed), "changed"),
        (removed_tasks(approved, fix).len(), "removed"),
        (count(TaskChange::Same), "the same"),
    ];
    let parts: Vec<String> = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, words)| format!("{count} {words}"))
        .collect();
    parts.join(" · ")
}

/// The buttons of a waiting plan card, and what it says about where the work happens.
#[derive(Debug, Clone, PartialEq)]
pub struct StartChoices {
    /// Above the buttons: what the user has to choose about the folder.
    pub notice: Option<String>,
    /// The main button.
    pub approve: (String, BeforeRun),
    /// The other way to start, if there is a choice.
    pub other: Option<(String, BeforeRun)>,
    /// At the right of the buttons.
    pub note: &'static str,
}

/// What a waiting plan card offers. A fix, or a plan whose run started, is only approved. The first plan
/// starts a run: without git, or with changes not committed, the user chooses how.
pub fn start_choices(
    preflight: Option<&Preflight>,
    has_run: bool,
    is_fix: bool,
    version: u32,
) -> StartChoices {
    let plain = |label: String| StartChoices {
        notice: None,
        approve: (label, BeforeRun::Nothing),
        other: None,
        note: "the work happens on a branch of its own · your folder stays as it is",
    };
    if is_fix || has_run {
        return plain(format!("Approve v{version}"));
    }
    match preflight {
        Some(Preflight::NotGit) => StartChoices {
            notice: Some("This folder has no git, so the agents would change your files directly.".into()),
            approve: ("Set up git, then start".into(), BeforeRun::InitGit),
            other: Some(("Start without git".into(), BeforeRun::NoRun)),
            note: "git keeps your folder as it is until you accept",
        },
        Some(Preflight::Uncommitted { files }) => {
            let count = match files.len() {
                1 => format!("1 file ({})", files[0]),
                count => {
                    format!("{count} files ({}{})", files[..2].join(", "), if count > 2 { ", …" } else { "" })
                }
            };
            StartChoices {
                notice: Some(format!("You have changes in {count} that are not committed.")),
                approve: ("Commit them, then start".into(), BeforeRun::CommitChanges),
                other: Some(("Start without them".into(), BeforeRun::Nothing)),
                note: "your changes stay in your folder either way",
            }
        }
        Some(Preflight::Ready) | None => plain("Approve and start".into()),
    }
}
