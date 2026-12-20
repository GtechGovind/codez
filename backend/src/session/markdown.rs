//! Writes a conversation as Markdown.

use crate::domain::{Message, Question, ToolCall, without_notes};

/// The most characters of one output. Who reads the text wants to follow the work, not every line.
const LONGEST_OUTPUT: usize = 2_000;

pub fn to_markdown(title: &str, messages: &[Message]) -> String {
    let mut parts = Vec::new();
    if !title.is_empty() {
        parts.push(format!("# {title}"));
    }
    let mut last_writer = "";
    for message in messages {
        let writer = if matches!(message, Message::User { .. }) { "User" } else { "Codez" };
        let content = match message {
            Message::User { text, attached } => {
                let names = attached.iter().map(|attached| format!("*Attached: {}*", attached.label()));
                [without_notes(text).trim().to_owned()].into_iter().chain(names).collect()
            }
            Message::Assistant(reply) => {
                let command = |call: &ToolCall| match call.input["command"].as_str() {
                    Some(command) => block("bash", command),
                    None => match Question::of(call) {
                        Ok(question) if call.tool == Question::TOOL => asked(&question),
                        _ => block("json", &call.input.to_string()),
                    },
                };
                let commands = reply.tool_calls.iter().map(command);
                [reply.text.trim().to_owned()].into_iter().chain(commands).collect()
            }
            Message::Output { text, .. } => vec![block("text", &shorten(without_notes(text)))],
        };
        let content: Vec<String> = content.into_iter().filter(|part| !part.is_empty()).collect();
        if !content.is_empty() && writer != last_writer {
            parts.push(format!("## {writer}"));
            last_writer = writer;
        }
        parts.extend(content);
    }
    parts.join("\n\n") + "\n"
}

/// A question and its choices, as a list.
fn asked(question: &Question) -> String {
    let choices = question.choices.iter().enumerate().map(|(place, choice)| {
        let note = if place == 0 { format!(" (recommended: {})", question.why) } else { String::new() };
        format!("- {}{note}", choice.answer)
    });
    format!("**{}**\n\n{}", question.question, choices.collect::<Vec<_>>().join("\n"))
}

/// A code block. Its fence is longer than any row of backticks in the text, so the text cannot end it.
fn block(language: &str, text: &str) -> String {
    let longest = text.split(|sign| sign != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}{language}\n{}\n{fence}", text.trim_end())
}

/// Leaves out the middle of a long text.
fn shorten(text: &str) -> String {
    let count = text.chars().count();
    if count <= LONGEST_OUTPUT {
        return text.into();
    }
    let half = LONGEST_OUTPUT / 2;
    let start: String = text.chars().take(half).collect();
    let end: String = text.chars().skip(count - half).collect();
    format!("{start}\n...[{} characters left out]...\n{end}", count - 2 * half)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::AssistantMessage;

    #[test]
    fn a_conversation_reads_well() {
        let call = ToolCall {
            id: "1".into(),
            tool: "bash".into(),
            input: json!({ "command": "cat README.md" }),
            signatures: Vec::new(),
        };
        let messages = [
            Message::user("Look\n[codez] a note"),
            Message::Assistant(AssistantMessage {
                text: "Looking.".into(),
                tool_calls: vec![call],
                ..AssistantMessage::default()
            }),
            Message::Output {
                call_id: "1".into(),
                text: "```\ncode\n```\n[exit 0, 0.1s]\n[codez] turn 1".into(),
            },
            Message::Assistant(AssistantMessage { text: "Done.".into(), ..AssistantMessage::default() }),
        ];
        let expected = "# Title\n\n## User\n\nLook\n\n## Codez\n\nLooking.\n\n```bash\ncat README.md\n```\n\n\
                        ````text\n```\ncode\n```\n[exit 0, 0.1s]\n````\n\nDone.\n";
        assert_eq!(to_markdown("Title", &messages), expected);
    }

    #[test]
    fn a_question_reads_as_a_list() {
        let choices = json!([{ "answer": "Rupee" }, { "answer": "Dollar" }]);
        let input = json!({ "question": "Which currency?", "choices": choices, "why": "It sells in India." });
        let call = ToolCall { id: "1".into(), tool: "ask".into(), input, signatures: Vec::new() };
        let reply = AssistantMessage { tool_calls: vec![call], ..Default::default() };
        let text = to_markdown("", &[Message::Assistant(reply)]);
        assert!(text.contains("**Which currency?**\n\n- Rupee (recommended: It sells in India.)\n- Dollar"));
    }

    #[test]
    fn a_long_output_is_shortened() {
        let text = format!("{}end", "x".repeat(10_000));
        let short = shorten(&text);
        assert!(short.contains("[8003 characters left out]") && short.ends_with("end"));
    }
}
