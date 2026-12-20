use serde::{Deserialize, Serialize};

use super::{Message, ToolCall};

/// A question of the AI that only the user can answer. It is the input of the `ask` tool, so it stays in
/// the transcript, and the user's next message is the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    /// The first one is what the AI recommends.
    pub choices: Vec<Choice>,
    /// Why the first choice fits best.
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// What the user answers with it.
    pub answer: String,
    /// What it means, if the answer alone does not say it.
    #[serde(default)]
    pub detail: String,
}

impl Question {
    /// The tool that asks.
    pub const TOOL: &str = "ask";
    /// The output of a call that the user now sees.
    pub const SHOWN: &str = "The user sees the question now. Their next message is the answer.";
    const CHOICES: std::ops::RangeInclusive<usize> = 2..=4;

    /// The question of an `ask` call, or what is wrong with it, for the AI.
    pub fn of(call: &ToolCall) -> Result<Self, String> {
        let mut question: Self =
            serde_json::from_value(call.input.clone()).map_err(|error| error.to_string())?;
        let trim = |text: &mut String| *text = text.trim().to_owned();
        trim(&mut question.question);
        trim(&mut question.why);
        for choice in &mut question.choices {
            trim(&mut choice.answer);
            trim(&mut choice.detail);
        }
        if question.question.is_empty() {
            return Err("write the question".into());
        }
        if !Self::CHOICES.contains(&question.choices.len()) {
            return Err("give 2 to 4 choices, the one you recommend first".into());
        }
        if question.choices.iter().any(|choice| choice.answer.is_empty()) {
            return Err("every choice needs an answer".into());
        }
        if question.why.is_empty() {
            return Err("say in `why` why the first choice fits best".into());
        }
        Ok(question)
    }

    /// The question that the conversation ends with, if the user has not answered it yet.
    pub fn open_in(messages: &[Message]) -> Option<Self> {
        let start = messages.iter().rposition(|message| !matches!(message, Message::Output { .. }))?;
        let Message::Assistant(reply) = &messages[start] else { return None };
        let is_shown = |id: &str| {
            messages[start + 1..].iter().any(|message| {
                matches!(message, Message::Output { call_id, text }
                    if call_id == id && text.starts_with(Self::SHOWN))
            })
        };
        let mut calls = reply.tool_calls.iter().rev();
        let call = calls.find(|call| call.tool == Self::TOOL && is_shown(&call.id))?;
        Self::of(call).ok()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::domain::AssistantMessage;

    fn ask(input: Value) -> ToolCall {
        ToolCall { id: "a".into(), tool: Question::TOOL.into(), input, signatures: Vec::new() }
    }

    fn currency() -> Value {
        json!({
            "question": "Which currency?",
            "choices": [{ "answer": " Rupee " }, { "answer": "Dollar", "detail": "As in the old shop" }],
            "why": "The shop sells in India."
        })
    }

    #[test]
    fn a_question_needs_choices_and_a_reason() {
        let question = Question::of(&ask(currency())).unwrap();
        assert_eq!(question.choices[0].answer, "Rupee");
        let without = |key: &str, value: Value| {
            let mut input = currency();
            input[key] = value;
            Question::of(&ask(input)).unwrap_err()
        };
        assert!(without("choices", json!([{ "answer": "Rupee" }])).contains("2 to 4 choices"));
        assert!(
            without("choices", json!([{ "answer": "Rupee" }, { "answer": " " }])).contains("every choice")
        );
        assert!(without("why", json!(" ")).contains("`why`"));
        assert!(without("question", json!("")).contains("question"));
    }

    #[test]
    fn a_question_is_open_until_the_next_message() {
        let reply = AssistantMessage { tool_calls: vec![ask(currency())], ..Default::default() };
        let output = |text: &str| Message::Output { call_id: "a".into(), text: text.into() };
        let shown = output(&format!("{}\n[exit 0, 0.0s]", Question::SHOWN));
        let mut messages = vec![Message::user("Go"), Message::Assistant(reply.clone()), shown];
        assert_eq!(Question::open_in(&messages).unwrap().question, "Which currency?");
        messages.push(Message::user("Rupee"));
        assert_eq!(Question::open_in(&messages), None);

        let not_run = [Message::Assistant(reply), output("[stopped by the user before this command ran]")];
        assert_eq!(Question::open_in(&not_run), None, "the user never saw it");
    }
}
