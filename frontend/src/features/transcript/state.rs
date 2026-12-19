//! The messages of a transcript as rows: searched, filtered, and with the old turns folded.

use codez_backend::domain::Message;

use crate::{
    app::{Command, CommandResult},
    numbers::thousands,
};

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
    /// The text of each item with its output, in lower case, so that a search does not make it again on
    /// each key.
    lower: Vec<String>,
}

impl TranscriptState {
    /// Takes in what the AI sees now. Search and filter stay. False if nothing is new.
    pub fn read(&mut self, messages: &[Message]) -> bool {
        let items = items_of(messages);
        if items == self.items && messages.len() == self.messages {
            return false;
        }
        self.lower = items.iter().map(Item::lower_text).collect();
        self.items = items;
        self.messages = messages.len();
        self.big_outputs = self.items.iter().filter(|item| item.has_big_output()).count();
        self.fold = fold_of(messages);
        true
    }

    /// A search or a filter looks in the folded turns too.
    pub fn rows(&self) -> Vec<Row> {
        let search = self.search.trim().to_lowercase();
        let fold = self.fold.filter(|_| search.is_empty() && self.filter == Filter::All);
        let first_message = fold.filter(|_| !self.is_unfolded).map_or(0, |fold| fold.messages);

        let is_shown = |index: usize, item: &Item| {
            let has_search =
                search.is_empty() || self.lower.get(index).is_some_and(|text| text.contains(&search));
            item.message >= first_message && self.filter.accepts(item) && has_search
        };
        let shown = self.items.iter().enumerate().filter(|(index, item)| is_shown(*index, item));
        let mut rows: Vec<Row> = fold.map(Row::Fold).into_iter().collect();
        rows.extend(shown.map(|(index, _)| Row::Item(index)));
        rows
    }
}

impl Filter {
    fn accepts(self, item: &Item) -> bool {
        match self {
            Self::All => true,
            Self::BigOutput => item.has_big_output(),
        }
    }
}

impl Item {
    fn has_big_output(&self) -> bool {
        self.output.as_ref().is_some_and(|output| output.is_big)
    }

    /// The text and the output in lower case, for the search. A line between them keeps a search from
    /// matching across the two.
    fn lower_text(&self) -> String {
        let output = self.output.as_ref().map_or("", |output| output.text.as_str());
        format!("{}\n\u{0}\n{}", self.text, output).to_lowercase()
    }
}

impl Output {
    fn of(text: &str) -> Self {
        // The session already knows how to read the line a command ends with.
        let mut command = Command::default();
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
            lines => format!("{} lines of output", thousands(lines as u64)),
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
            Message::User { text, attached } => {
                let names = attached.iter().map(|attached| format!("[{}]", attached.label()));
                let text = [text.clone()].into_iter().chain(names).collect::<Vec<_>>().join("\n");
                add(Speaker::You, text.trim(), None)
            }
            Message::Assistant(reply) => {
                if !reply.text.trim().is_empty() {
                    add(Speaker::Codez, &reply.text, None);
                }
                for (number, call) in reply.tool_calls.iter().enumerate() {
                    let same_id =
                        reply.tool_calls[..number].iter().filter(|other| other.id == call.id).count();
                    let output = output_of(&call.id, same_id, &messages[place + 1..]).map(Output::of);
                    add(Speaker::Command, &call.label(), output);
                }
            }
            Message::Output { .. } => {}
        }
    }
    items
}

/// The output of a call. It is right after the reply with the call, and other turns can use the same id.
/// `same_id` is how many calls before it in the reply have its id: their outputs come first.
fn output_of<'a>(call: &str, same_id: usize, next: &'a [Message]) -> Option<&'a str> {
    let outputs = next.iter().map_while(|message| match message {
        Message::Output { call_id, text } => Some((call_id, text)),
        _ => None,
    });
    outputs.filter(|(call_id, _)| *call_id == call).nth(same_id).map(|(_, text)| text.as_str())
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
