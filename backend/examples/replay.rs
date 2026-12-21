//! Measures real sessions instead of a made-up task: what their requests sent, and what they send with story
//! 15, where older outputs go shortened. It reads the sessions on this computer and sends nothing.
//!
//! `cargo run --release -p codez-backend --example replay [sessions folder]`
//!
//! The folder is `~/.codez/sessions` when none is given. A session's subchats are sessions of their own there,
//! and count for the total.

use std::{env, fs, path::Path};

use codez_backend::{domain::Message, llm::shortened};
use serde_json::Value;

/// About this many bytes make a token, for code and English.
const BYTES_PER_TOKEN: f64 = 3.3;

fn main() {
    let folder = env::args().nth(1).map(Into::into).unwrap_or_else(|| {
        env::home_dir().expect("the home folder was not found").join(".codez").join("sessions")
    });
    let mut sessions: Vec<_> = fs::read_dir(&folder).expect("no sessions folder").flatten().collect();
    sessions.sort_by_key(|entry| entry.file_name());

    println!(
        "Bytes are of the messages, without the prompt and the tools. Reported tokens are the provider's.\n"
    );
    println!(
        "{:<16} {:>8} {:>12} {:>12} {:>9} {:>9} {:>14}",
        "session", "requests", "sent now", "shortened", "most now", "most then", "reported in"
    );
    let mut total = Replay::default();
    for session in sessions {
        let Some(replay) = replay(&session.path()) else { continue };
        println!(
            "{:<16} {:>8} {:>12} {:>12} {:>9} {:>9} {:>14}",
            session.file_name().to_string_lossy(),
            replay.requests,
            tokens(replay.sent),
            tokens(replay.sent_shortened),
            tokens(replay.largest),
            tokens(replay.largest_shortened),
            replay.reported_input,
        );
        total.add(&replay);
    }
    println!(
        "\nIn all: {} requests sent {} of messages; shortened, {} ({:.0}% less). The provider counted {} tokens in.",
        total.requests,
        tokens(total.sent),
        tokens(total.sent_shortened),
        100.0 * (1.0 - total.sent_shortened as f64 / total.sent.max(1) as f64),
        total.reported_input,
    );
}

#[derive(Default)]
struct Replay {
    requests: usize,
    sent: usize,
    sent_shortened: usize,
    largest: usize,
    largest_shortened: usize,
    reported_input: u64,
}

impl Replay {
    fn add(&mut self, other: &Self) {
        self.requests += other.requests;
        self.sent += other.sent;
        self.sent_shortened += other.sent_shortened;
        self.largest = self.largest.max(other.largest);
        self.largest_shortened = self.largest_shortened.max(other.largest_shortened);
        self.reported_input += other.reported_input;
    }
}

/// Builds every request of the session again: one before each reply of the AI.
fn replay(session: &Path) -> Option<Replay> {
    let transcript: Value =
        serde_json::from_str(&fs::read_to_string(session.join("transcript.json")).ok()?).ok()?;
    let messages: Vec<Message> = serde_json::from_value(transcript["messages"].clone()).ok()?;
    let info: Value = serde_json::from_str(&fs::read_to_string(session.join("session.json")).ok()?).ok()?;
    let mut replay =
        Replay { reported_input: info["usage"]["input_tokens"].as_u64().unwrap_or(0), ..Default::default() };
    for (index, message) in messages.iter().enumerate() {
        if !matches!(message, Message::Assistant(_)) {
            continue;
        }
        let before = &messages[..index];
        let (now, then) = (bytes(before), bytes(&shortened(before)));
        replay.requests += 1;
        replay.sent += now;
        replay.sent_shortened += then;
        replay.largest = replay.largest.max(now);
        replay.largest_shortened = replay.largest_shortened.max(then);
    }
    Some(replay)
}

/// What the messages weigh in a request, without the thinking that a provider keeps.
fn bytes(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|message| match message {
            Message::User { text, .. } | Message::Output { text, .. } => text.len(),
            Message::Assistant(message) => {
                message.text.len()
                    + message.tool_calls.iter().map(|call| call.input.to_string().len()).sum::<usize>()
            }
        })
        .sum()
}

fn tokens(bytes: usize) -> String {
    let tokens = bytes as f64 / BYTES_PER_TOKEN;
    if tokens >= 1e6 { format!("{:.1}M tok", tokens / 1e6) } else { format!("{:.0}k tok", tokens / 1e3) }
}
