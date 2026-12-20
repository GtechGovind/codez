//! How full the context is, what fills it, and when to warn.

use std::collections::HashSet;

use codez_backend::domain::Usage;

use crate::{app::Entry, features::session::attachments::Shown, models};

/// Past this share the ring turns amber.
const HIGH: f32 = 0.80;
/// Past this share the warning shows.
const NEARLY_FULL: f32 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextFill {
    pub tokens: u64,
    /// How many tokens fit. `None` for a model we do not list.
    pub window: Option<u64>,
}

impl ContextFill {
    pub fn new(usage: &Usage, model: &str) -> Self {
        let window = models::find(model).map(|model| model.context_window);
        Self { tokens: usage.context_tokens, window }
    }

    /// From 0 to 1, or more after a change to a model with a smaller window.
    pub fn share(&self) -> Option<f32> {
        self.window.map(|window| self.tokens as f32 / window as f32)
    }

    pub fn percent(&self) -> Option<String> {
        self.share().map(percent_text)
    }
}

pub fn is_high(share: f32) -> bool {
    share > HIGH
}

/// The text beside the ring: `24% · $0.21`.
pub fn summary(fill: &ContextFill, cost_usd: Option<f64>) -> String {
    let used = fill.percent().unwrap_or_else(|| tokens_text(fill.tokens));
    // Nothing spent yet, or a free local model: the cost says nothing.
    match cost_usd.filter(|cost| *cost > 0.0) {
        Some(cost) => format!("{used} · {}", cost_text(cost)),
        None => used,
    }
}

/// How much of what was sent came from the cache: `64%`. `None` if nothing was sent yet.
pub fn cached_share(usage: &Usage) -> Option<String> {
    let has_sent = usage.input_tokens > 0;
    has_sent.then(|| percent_text(usage.cached_tokens as f32 / usage.input_tokens as f32))
}

pub fn percent_text(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}

/// The one way the app writes money: `$0`, `<$0.01`, `$0.34`.
pub fn cost_text(cost_usd: f64) -> String {
    crate::features::usage::state::dollars(cost_usd)
}

/// `950`, `48.2k`, `1.05M`.
pub fn tokens_text(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..999_950 => format!("{:.1}k", tokens as f64 / 1e3),
        _ => format!("{:.2}M", tokens as f64 / 1e6),
    }
}

/// `200k`, `1M`, `1.05M`.
pub fn window_text(window: u64) -> String {
    match window {
        0..1_000_000 => format!("{}k", window / 1_000),
        _ => format!("{}M", (window as f64 / 1e4).round() / 100.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SystemPrompt,
    UserMessages,
    Replies,
    CommandOutput,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::SystemPrompt => "System prompt",
            Self::UserMessages => "Your messages",
            Self::Replies => "Agent replies",
            Self::CommandOutput => "Command output",
        }
    }
}

/// Estimates how many of the `tokens` each kind takes, from the length of the texts. The parts add up
/// to `tokens` exactly.
pub fn split_by_kind(entries: &[Entry], tokens: u64) -> [(Kind, u64); 4] {
    /// About the length of the backend's `prompts/system_prompt.md` with its list of skills, its project map
    /// (up to 6,000) and the descriptions of its tools.
    const SYSTEM_PROMPT_LENGTH: usize = 13_000;

    let (mut user, mut replies, mut output) = (0, 0, 0);
    for entry in entries {
        match entry {
            Entry::User(text) => user += text.len(),
            Entry::Reply(text) => replies += text.len(),
            Entry::Command(command) => {
                // The agent wrote the command itself.
                replies += command.text.len();
                output += command.output.len();
            }
            Entry::Attached(shown) => user += shown.iter().map(attached_length).sum::<usize>(),
            // The agent wrote the input of the call.
            Entry::Question(card) => replies += card.question.question.len() + card.question.context.len(),
            Entry::Plan(card) => {
                let lines = card.plan.sees.iter().chain(&card.plan.risks).chain(&card.plan.not_included);
                let tasks = card.plan.tasks.iter().map(|task| task.title.len() + task.files.concat().len());
                replies += lines.map(String::len).sum::<usize>() + tasks.sum::<usize>();
            }
            Entry::Ending(_) => {}
        }
    }

    let total_length = (SYSTEM_PROMPT_LENGTH + user + replies + output) as u128;
    let (mut length_so_far, mut tokens_so_far) = (0, 0);
    // Rounds the sum so far, not the part, so that no token is lost.
    let mut part = |kind, length: usize| {
        length_so_far += length as u128;
        let end = (u128::from(tokens) * length_so_far / total_length) as u64;
        let part = end - tokens_so_far;
        tokens_so_far = end;
        (kind, part)
    };
    [
        part(Kind::SystemPrompt, SYSTEM_PROMPT_LENGTH),
        part(Kind::UserMessages, user),
        part(Kind::Replies, replies),
        part(Kind::CommandOutput, output),
    ]
}

/// About how many letters an attachment weighs in the context. A picture is counted from its size, the way
/// providers count it (a token is about 4 letters). Others are counted from their text, if it is known.
fn attached_length(shown: &Shown) -> usize {
    /// About 1,500 tokens: a picture of unknown size, or a file, folder, page or paste.
    const UNKNOWN: usize = 6_000;
    match shown {
        Shown::Picture(_, Some((width, height))) => (*width as usize * *height as usize / 750) * 4,
        Shown::Chip { letters: Some(letters), .. } => *letters,
        _ => UNKNOWN,
    }
}

/// Remembers in which sessions the user closed the warning.
#[derive(Debug, Default)]
pub struct Warnings {
    closed: HashSet<String>,
}

impl Warnings {
    /// A closed warning comes back only after the context was smaller in between.
    pub fn is_shown(&mut self, session: &str, share: f32) -> bool {
        if share <= NEARLY_FULL {
            self.closed.remove(session);
            return false;
        }
        !self.closed.contains(session)
    }

    pub fn close(&mut self, session: &str) {
        self.closed.insert(session.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::session::attachments::{Kind as AttachedKind, PictureSource};

    #[test]
    fn an_attachment_weighs_by_its_size() {
        let picture = |size| Shown::Picture(PictureSource::File("a.png".into()), size);
        assert_eq!(attached_length(&picture(Some((750, 100)))), 400);
        assert_eq!(attached_length(&picture(None)), 6_000);
        let chip = |letters| Shown::Chip {
            kind: AttachedKind::Paste,
            label: "Pasted text".into(),
            path: None,
            letters,
        };
        assert_eq!(attached_length(&chip(Some(2_400))), 2_400);
        assert_eq!(attached_length(&chip(None)), 6_000);
    }
}
