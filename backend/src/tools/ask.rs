//! Asks the user a question with choices. The task ends with it, and the user's answer starts the next one.

use anyhow::{Result, anyhow};
use serde_json::json;

use super::ToolSpec;
use crate::domain::{Question, ToolCall};

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: Question::TOOL,
        description: "Ask the user to decide something. They see a card with your choices, so that a click is \
            enough, and can always write an own answer. Use it for every question, as one in plain text is easily \
            missed.\n\
            It is for decisions that belong to the user: a critical addition or feature change that they did not \
            request or approve, the start of a plan, or a point where a wrong guess would cost them much. Each \
            question stops the work, so look in the plan and the project first, and decide small details yourself.\n\
            - `choices`: 2 to 4 that really differ, each with a short `answer` (1 to 5 words) and a `detail` if it \
            needs one. Leave out \"Other\", as the card has it.\n\
            - Put the one you recommend first: the best fit for this task, its plan and this project. `why` gives \
            the reason in one sentence, from what you found there.\n\
            - Ask one question, as the last call of your reply. The task ends with it, and the user's next message \
            is the answer.",
        input: json!({
            "type": "object",
            "properties": {
                "question": { "type": "string" },
                "choices": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "answer": { "type": "string" },
                            "detail": { "type": "string" }
                        },
                        "required": ["answer"],
                        "additionalProperties": false
                    }
                },
                "why": { "type": "string" }
            },
            "required": ["question", "choices", "why"],
            "additionalProperties": false
        }),
    }
}

/// The app shows the question itself, from the call.
pub fn call(call: &ToolCall) -> Result<String> {
    Question::of(call).map_err(|problem| anyhow!(problem))?;
    Ok(Question::SHOWN.into())
}
