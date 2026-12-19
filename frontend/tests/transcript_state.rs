//! Story F9: the messages of a transcript as rows.

use codez_app::{
    features::transcript::state::{Filter, Fold, Row, Speaker, TranscriptState},
    numbers::thousands,
};
use codez_backend::domain::{AssistantMessage, Message, ToolCall};
use serde_json::json;

fn user(text: &str) -> Message {
    Message::User { text: text.into(), attached: Vec::new() }
}

fn reply(text: &str) -> Message {
    Message::Assistant(AssistantMessage { text: text.into(), ..AssistantMessage::default() })
}

/// A reply that runs a command, and its output.
fn command(command: &str, output: &str) -> [Message; 2] {
    let input = json!({ "command": command });
    let call = ToolCall { id: "same".into(), tool: "bash".into(), input, signatures: Vec::new() };
    let reply = AssistantMessage { tool_calls: vec![call], ..AssistantMessage::default() };
    [Message::Assistant(reply), Message::Output { call_id: "same".into(), text: output.into() }]
}

fn state(messages: &[Message]) -> TranscriptState {
    let mut state = TranscriptState::default();
    state.read(messages);
    state
}

#[test]
fn search_filters_the_transcript() {
    let mut messages = vec![user("Add Retry to the client"), reply("It lives in client.rs")];
    messages.extend(command("cat src/retry.rs", "fn main() {}\n[exit 0, 0.1s]"));
    messages.extend(command("cargo test", "test retries ... ok\nretry works\n[exit 0, 2.0s]"));
    messages.extend(command("ls", "src\n[exit 0, 0.1s]"));
    let mut state = state(&messages);
    assert_eq!(state.rows().len(), 5, "every message or command");

    state.search = " retry ".into();
    assert_eq!(state.rows(), [Row::Item(0), Row::Item(2), Row::Item(3)]);

    state.search = "nowhere".into();
    assert_eq!(state.rows(), []);
}

#[test]
fn commands_show_their_own_output() {
    let mut messages = Vec::from(command("cargo build", "one\ntwo\n[exit 101, 3.0s]"));
    messages.extend(command("true", "[exit 0, 0.1s]\n[codez] turn 2"));
    let state = state(&messages);

    let commands: Vec<_> = state.items.iter().map(|item| (item.speaker, item.text.as_str())).collect();
    assert_eq!(commands, [(Speaker::Command, "cargo build"), (Speaker::Command, "true")]);
    let outputs: Vec<_> = state.items.iter().filter_map(|item| item.output.as_ref()).collect();
    assert_eq!(outputs[0].summary(), "2 lines of output · exit 101");
    assert_eq!(outputs[1].summary(), "no output · exit 0");
    assert_eq!(outputs[1].text, "[exit 0, 0.1s]\n[codez] turn 2", "exactly what the AI sees");
}

#[test]
fn old_turns_fold_into_one_row() {
    let mut messages = vec![user("start")];
    messages.extend((0..20).flat_map(|_| command("ls", "src\n[exit 0, 0.1s]")));
    assert!(matches!(state(&messages).rows()[0], Row::Item(0)), "41 messages do not fold");

    messages.extend((0..10).flat_map(|_| command("ls", "needle\n[exit 0, 0.1s]")));
    let mut state = state(&messages);
    // 61 messages: the last 10 stay, which are 5 turns.
    let fold = Row::Fold(Fold { turns: 25, messages: 51 });
    assert_eq!(state.rows()[..2], [fold, Row::Item(26)]);
    assert_eq!(state.rows().len(), 1 + 5);

    state.search = "needle".into();
    assert_eq!(state.rows().len(), 10, "a search looks in the folded turns");
    state.search.clear();

    state.is_unfolded = true;
    assert_eq!(state.rows()[..2], [fold, Row::Item(0)]);
}

#[test]
fn big_output_filter_shows_only_long_outputs() {
    let mut messages = vec![user(&"long message ".repeat(1_000))];
    messages.extend(command("small", &format!("{}\n[exit 0, 0.1s]", "x".repeat(4_000))));
    messages.extend(command("big", &format!("{}\n[exit 0, 0.1s]", "x".repeat(4_001))));
    let mut state = state(&messages);
    assert_eq!(state.big_outputs, 1);

    state.filter = Filter::BigOutput;
    assert_eq!(state.rows(), [Row::Item(2)]);
}

#[test]
fn the_same_messages_are_not_news() {
    let mut messages = vec![user("start")];
    let mut state = state(&messages);
    assert!(!state.read(&messages), "the list keeps its place");
    messages.push(reply("edited in the file"));
    assert!(state.read(&messages));
    assert_eq!(state.rows(), [Row::Item(0), Row::Item(1)]);
}

#[test]
fn big_numbers_have_commas() {
    assert_eq!([7, 1_284, 1_000_000].map(thousands), ["7", "1,284", "1,000,000"]);
}

#[test]
fn calls_with_the_same_id_in_one_reply_keep_their_own_output() {
    let call = |command: &str| ToolCall {
        id: "same".into(),
        tool: "bash".into(),
        input: json!({ "command": command }),
        signatures: Vec::new(),
    };
    let reply = AssistantMessage { tool_calls: vec![call("ls"), call("pwd")], ..AssistantMessage::default() };
    let output = |text: &str| Message::Output { call_id: "same".into(), text: text.into() };
    let state =
        state(&[Message::Assistant(reply), output("a\n[exit 0, 0.1s]"), output("/w\n[exit 0, 0.1s]")]);

    let outputs: Vec<_> =
        state.items.iter().filter_map(|item| item.output.as_ref()).map(|out| out.text.as_str()).collect();
    assert_eq!(outputs, ["a\n[exit 0, 0.1s]", "/w\n[exit 0, 0.1s]"]);
}
