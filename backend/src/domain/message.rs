use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One entry of the transcript. This is also its format in `transcript.json`, which the AI edits, so
/// it stays small and readable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Message {
    User {
        text: String,
    },
    Assistant(AssistantMessage),
    /// The result of a tool call.
    Output {
        call_id: String,
        text: String,
    },
}

/// A reply from the AI.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AssistantMessage {
    pub model: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// The provider's own record of the AI's thinking. We only store it and send it back. It is
    /// valid for the same model and an unchanged transcript.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning: Vec<Value>,
}

/// A request from the AI to run a tool. `bash` is the only tool for now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub tool: String,
    pub input: Value,
    /// Like `reasoning`, for providers that sign each call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signatures: Vec<String>,
}

/// A message without the lines that Codez added at its end for the AI, such as the usage.
pub fn without_notes(text: &str) -> &str {
    let mut text = text.trim_end();
    loop {
        let start = text.rfind('\n').map_or(0, |end| end + 1);
        if !text[start..].starts_with("[codez]") {
            return text;
        }
        text = text[..start].trim_end();
    }
}
