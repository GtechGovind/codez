//! The messages of a transcript as rows: searched, filtered, and with the old turns folded.

use codez_backend::domain::Message;

use crate::app::{Command, CommandResult};

/// A longer transcript shows its old turns as one row.
const FOLD_OVER: usize = 50;
/// The messages that stay below that row, at least.
const KEPT: usize = 10;
/// An output with more characters is big.
const BIG_OUTPUT: usize = 4_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    /// Empty until the backend can save edits.
    Edited,
    BigOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    You,
    Codez,
    Command,
}

/// A message, or a command with its output.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub speaker: Speaker,
    /// The message or the command.
    pub text: String,
    pub output: Option<Output>,
    /// The place of its message in the transcript.
    message: usize,
}

/// The output of a command, exactly as the AI sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub text: String,
    /// Without the line about how it ended.
    pub lines: usize,
    pub result: Option<CommandResult>,
    is_big: bool,
}

/// The old turns, as one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fold {
    pub turns: usize,
    pub messages: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Fold(Fold),
    Item(usize),
    /// "Remove everything after this point".
    End,
}

#[derive(Default)]
pub struct TranscriptState {
    pub items: Vec<Item>,
    /// How many messages the AI sees.
    pub messages: usize,
    pub big_outputs: usize,
    pub search: String,
    pub filter: Filter,
    pub is_unfolded: bool,
    fold: Option<Fold>,
}

impl TranscriptState {
    /// Takes in what the AI sees now. Search and filter stay.
    pub fn read(&mut self, messages: &[Message]) {
        self.items = items_of(messages);
        self.messages = messages.len();
        self.big_outputs = self.items.iter().filter(|item| item.has_big_output()).count();
        self.fold = fold_of(messages);
    }

    /// A search or a filter looks in the folded turns too.
    pub fn rows(&self) -> Vec<Row> {
        let search = self.search.trim().to_lowercase();
        let fold = self.fold.filter(|_| search.is_empty() && self.filter == Filter::All);
        let first_message = fold.filter(|_| !self.is_unfolded).map_or(0, |fold| fold.messages);

        let is_shown = |item: &Item| {
            item.message >= first_message && self.filter.accepts(item) && item.contains(&search)
        };
        let shown = self.items.iter().enumerate().filter(|(_, item)| is_shown(item));
        let mut rows: Vec<Row> = fold.map(Row::Fold).into_iter().collect();
        rows.extend(shown.map(|(index, _)| Row::Item(index)));
        if matches!(rows.last(), Some(Row::Item(_))) {
            rows.push(Row::End);
        }
        rows
    }
}

impl Filter {
    fn accepts(self, item: &Item) -> bool {
        match self {
            Self::All => true,
            Self::Edited => false,
            Self::BigOutput => item.has_big_output(),
        }
    }
}

impl Item {
    fn has_big_output(&self) -> bool {
        self.output.as_ref().is_some_and(|output| output.is_big)
    }

    /// `search` is in lower case.
    fn contains(&self, search: &str) -> bool {
        let output = self.output.as_ref().map(|output| &output.text);
        search.is_empty()
            || [Some(&self.text), output]
                .into_iter()
                .flatten()
                .any(|text| text.to_lowercase().contains(search))
    }
}

impl Output {
    fn of(text: &str) -> Self {
        // The session already knows how to read the line a command ends with.
        let mut command = Command {
            call_id: String::new(),
            text: String::new(),
            output: String::new(),
            result: None,
            started: None,
        };
        command.finish(text);
        Self {
            text: text.into(),
            lines: command.output.lines().count(),
            result: command.result,
            is_big: command.output.chars().nth(BIG_OUTPUT).is_some(),
        }
    }

    /// `1,284 lines of output · exit 0`.
    pub fn summary(&self) -> String {
        let lines = match self.lines {
            0 => "no output".into(),
            1 => "1 line of output".into(),
            lines => format!("{} lines of output", thousands(lines)),
        };
        let end = match &self.result {
            Some(CommandResult::Exit { code, .. }) => format!("exit {code}"),
            Some(CommandResult::TimedOut { .. }) => "timed out".into(),
            Some(CommandResult::Stopped) => "stopped".into(),
            Some(CommandResult::Failed) | None => "did not run".into(),
        };
        format!("{lines} · {end}")
    }
}

fn items_of(messages: &[Message]) -> Vec<Item> {
    let mut items = Vec::new();
    for (place, message) in messages.iter().enumerate() {
        let mut add = |speaker, text: &str, output| {
            items.push(Item { speaker, text: text.into(), output, message: place });
        };
        match message {
            Message::User { text } => add(Speaker::You, text, None),
            Message::Assistant(reply) => {
                if !reply.text.trim().is_empty() {
                    add(Speaker::Codez, &reply.text, None);
                }
                for call in &reply.tool_calls {
                    let command = call.input.get("command").and_then(|command| command.as_str());
                    let output = output_of(&call.id, &messages[place + 1..]).map(Output::of);
                    add(Speaker::Command, command.unwrap_or(&call.tool), output);
                }
            }
            Message::Output { .. } => {}
        }
    }
    items
}

/// The output of a call. It is right after the reply with the call, and other turns can use the same id.
fn output_of<'a>(call: &str, next: &'a [Message]) -> Option<&'a str> {
    let mut outputs = next.iter().map_while(|message| match message {
        Message::Output { call_id, text } => Some((call_id, text)),
        _ => None,
    });
    outputs.find(|(call_id, _)| *call_id == call).map(|(_, text)| text.as_str())
}

/// Folds whole turns: a reply stays with the output of its commands.
fn fold_of(messages: &[Message]) -> Option<Fold> {
    if messages.len() <= FOLD_OVER {
        return None;
    }
    let mut end = messages.len() - KEPT;
    while end > 0 && matches!(messages[end], Message::Output { .. }) {
        end -= 1;
    }
    let is_reply = |message: &&Message| matches!(message, Message::Assistant(_));
    let turns = messages[..end].iter().filter(is_reply).count();
    (turns > 0).then_some(Fold { turns, messages: end })
}

/// `1284` -> `1,284`.
pub fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().filter_map(|part| str::from_utf8(part).ok()).collect();
    parts.join(",")
}
