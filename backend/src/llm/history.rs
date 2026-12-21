//! Story 15: what is sent of a long history.
//!
//! Every request sends the whole conversation again, so a task of many steps pays for each old output once
//! per step. Here the older part of the history is sent shortened: long outputs and long call inputs keep
//! their start and end, with a note in between. The transcript on disk and the app keep everything.
//!
//! The part that is sent whole grows until it passes [`WHOLE_MOST`], and then shrinks in one step to about
//! [`WHOLE_LEAST`]. Between two steps every request starts with the same bytes, so the provider's cache holds,
//! and the step costs one cache miss. Where the step falls depends only on the messages, so the same history
//! gives the same request, also after a restart.
//!
//! Anthropic's models bind their thinking to everything before it, and a changed earlier message makes it
//! invalid. Their history is sent whole: their cache makes old messages cheap to read again.

use std::borrow::Cow;

use serde_json::Value;

use crate::domain::{AssistantMessage, Attached, Message};

/// When the newest messages that are sent whole pass this many bytes, about 37,000 tokens...
const WHOLE_MOST: usize = 130_000;
/// ...the older ones are shortened, so that about this many stay whole, about 14,000 tokens.
const WHOLE_LEAST: usize = 50_000;
/// An older output or call input longer than this is shortened...
const LONG: usize = 2_000;
/// ...to its start and its end.
const KEPT_START: usize = 1_000;
const KEPT_END: usize = 500;

/// The messages as they are sent. Borrowed when nothing is shortened.
pub fn shortened(messages: &[Message]) -> Cow<'_, [Message]> {
    let whole_from = whole_from(messages);
    if !messages[..whole_from].iter().any(is_long) {
        return Cow::Borrowed(messages);
    }
    let older = messages[..whole_from].iter().map(short);
    Cow::Owned(older.chain(messages[whole_from..].iter().cloned()).collect())
}

/// The first message that is sent whole. It only moves forward as messages are added.
fn whole_from(messages: &[Message]) -> usize {
    let sizes: Vec<usize> = messages.iter().map(size).collect();
    let (mut start, mut whole) = (0, 0);
    for (end, size) in sizes.iter().enumerate() {
        whole += size;
        if whole > WHOLE_MOST {
            // The newest message stays whole, however long it is.
            while whole > WHOLE_LEAST && start < end {
                whole -= sizes[start];
                start += 1;
            }
        }
    }
    start
}

/// About how many bytes a message adds to a request.
fn size(message: &Message) -> usize {
    match message {
        Message::User { text, attached } => text.len() + attached.iter().map(attached_size).sum::<usize>(),
        Message::Output { text, .. } => text.len(),
        Message::Assistant(message) => {
            message.text.len()
                + message.tool_calls.iter().map(|call| call.input.to_string().len()).sum::<usize>()
        }
    }
}

fn attached_size(attached: &Attached) -> usize {
    match attached {
        Attached::File { text, .. } | Attached::Paste { text } | Attached::Page { text, .. } => text.len(),
        Attached::Folder { tree, .. } => tree.len(),
        Attached::Picture { .. } | Attached::Pdf { .. } => 0,
    }
}

fn is_long(message: &Message) -> bool {
    match message {
        Message::Output { text, .. } => text.len() > LONG,
        Message::Assistant(message) => {
            can_shorten_calls(message)
                && message.tool_calls.iter().any(|call| long_texts(&call.input).next().is_some())
        }
        Message::User { .. } => false,
    }
}

/// A provider that signs its thinking can check the calls after it, so a signed reply is kept as it was.
fn can_shorten_calls(message: &AssistantMessage) -> bool {
    message.reasoning.is_empty() && message.tool_calls.iter().all(|call| call.signatures.is_empty())
}

fn long_texts(input: &Value) -> impl Iterator<Item = &str> {
    let values = input.as_object().into_iter().flat_map(|input| input.values());
    values.filter_map(Value::as_str).filter(|text| text.len() > LONG)
}

fn short(message: &Message) -> Message {
    match message {
        Message::Output { call_id, text } if text.len() > LONG => Message::Output {
            call_id: call_id.clone(),
            text: cut(text, &format!("the output of call {call_id}")),
        },
        Message::Assistant(assistant) if can_shorten_calls(assistant) => {
            let mut assistant = assistant.clone();
            for call in &mut assistant.tool_calls {
                let place = format!("call {}", call.id);
                if let Some(input) = call.input.as_object_mut() {
                    for value in input.values_mut() {
                        if let Value::String(text) = value
                            && text.len() > LONG
                        {
                            *text = cut(text, &place);
                        }
                    }
                }
            }
            Message::Assistant(assistant)
        }
        message => message.clone(),
    }
}

/// The start and end of a long text, with a note that says where the whole text is.
fn cut(text: &str, place: &str) -> String {
    let start = &text[..boundary(text, KEPT_START, -1)];
    let end = &text[boundary(text, text.len() - KEPT_END, 1)..];
    let left_out = text.len() - start.len() - end.len();
    format!(
        "{start}\n[codez] {left_out} bytes of this older text are left out, to keep the request small. Your \
         transcript has it whole, in {place}.\n{end}"
    )
}

/// The nearest place at or around `at` where no letter is cut in two, going in `direction`.
fn boundary(text: &str, mut at: usize, direction: isize) -> usize {
    while !text.is_char_boundary(at) {
        at = at.wrapping_add_signed(direction);
    }
    at
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::ToolCall;

    fn call(id: &str, command: &str) -> Message {
        Message::Assistant(AssistantMessage {
            model: "m".into(),
            tool_calls: vec![ToolCall {
                id: id.into(),
                tool: "bash".into(),
                input: json!({ "command": command }),
                signatures: Vec::new(),
            }],
            ..Default::default()
        })
    }

    fn output(id: &str, bytes: usize) -> Message {
        Message::Output { call_id: id.into(), text: format!("start {}end", "x".repeat(bytes)) }
    }

    /// A task of `steps` commands, each with an output of `bytes`.
    fn task(steps: usize, bytes: usize) -> Vec<Message> {
        let mut messages = vec![Message::user("Do it")];
        for step in 0..steps {
            let id = format!("c{step}");
            messages.push(call(&id, "cat file"));
            messages.push(output(&id, bytes));
        }
        messages
    }

    fn text(message: &Message) -> &str {
        match message {
            Message::Output { text, .. } | Message::User { text, .. } => text,
            Message::Assistant(message) => &message.text,
        }
    }

    #[test]
    fn a_short_history_is_sent_as_it_is() {
        let messages = task(10, 5_000);
        assert!(matches!(shortened(&messages), Cow::Borrowed(_)));
    }

    #[test]
    fn old_outputs_are_sent_shortened_and_the_last_ones_whole() {
        // TC1: 20 commands of 50 KB.
        let messages = task(20, 50_000);
        let sent = shortened(&messages);
        assert_eq!(sent.len(), messages.len());
        assert_eq!(sent.last(), messages.last(), "the newest output is whole");
        let old = text(&sent[2]);
        assert!(old.len() < 2_000, "{}", old.len());
        assert!(old.starts_with("start ") && old.ends_with("end"));
        assert!(old.contains("[codez] 48509 bytes of this older text are left out"), "{old}");
        assert!(old.contains("in the output of call c0."), "{old}");
        let sent_bytes: usize = sent.iter().map(size).sum();
        assert!(sent_bytes < 200_000, "{sent_bytes}");
    }

    #[test]
    fn the_same_history_gives_the_same_request() {
        // TC4
        let messages = task(30, 20_000);
        assert_eq!(shortened(&messages), shortened(&messages));
    }

    #[test]
    fn between_two_steps_a_request_starts_like_the_one_before() {
        // AC5: the provider's cache holds, and what was shortened is never sent whole again.
        let messages = task(60, 8_000);
        let mut steps = 0;
        for end in 2..messages.len() {
            let (before, now) = (shortened(&messages[..end - 1]), shortened(&messages[..end]));
            let kept = before.iter().zip(now.iter()).take_while(|(a, b)| a == b).count();
            if kept < before.len() {
                steps += 1;
            }
            assert!(whole_from(&messages[..end - 1]) <= whole_from(&messages[..end]));
        }
        // 60 outputs of 8 KB pass 130 KB about every 10 steps.
        assert!((3..=8).contains(&steps), "{steps} steps");
    }

    #[test]
    fn a_signed_call_keeps_its_input() {
        let mut messages = task(20, 20_000);
        let long = "y".repeat(10_000);
        let Message::Assistant(first) = &mut messages[1] else { unreachable!() };
        first.tool_calls[0].input = json!({ "command": long });
        first.tool_calls[0].signatures = vec!["signed".into()];
        let sent = shortened(&messages);
        assert_eq!(sent[1], messages[1]);
        assert_ne!(sent[2], messages[2], "its output is still shortened");
    }

    #[test]
    fn a_long_old_call_input_is_shortened() {
        let mut messages = task(20, 20_000);
        messages[1] = call("c0", &format!("cat > f <<'EOF'\n{}\nEOF", "z".repeat(30_000)));
        let sent = shortened(&messages);
        let Message::Assistant(first) = &sent[1] else { unreachable!() };
        let command = first.tool_calls[0].input["command"].as_str().unwrap();
        assert!(command.starts_with("cat > f <<'EOF'") && command.ends_with("EOF"));
        assert!(command.contains("in call c0."), "{command}");
    }

    #[test]
    fn letters_are_not_cut_in_two() {
        let text = "é".repeat(3_000);
        let short = cut(&text, "here");
        assert!(short.contains("[codez]"));
    }
}
