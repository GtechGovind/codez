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

/// A request from the AI to run a tool: `bash`, `search`, `remember` or `process`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub tool: String,
    pub input: Value,
    /// Like `reasoning`, for providers that sign each call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signatures: Vec<String>,
}

impl ToolCall {
    /// One line for the app: the command, the queries, or the folder.
    pub fn label(&self) -> String {
        let text = |key: &str| self.input.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
        match self.tool.as_str() {
            "bash" => text("command"),
            "search" => {
                let queries = self.input.get("queries").and_then(Value::as_array).into_iter().flatten();
                let queries: Vec<&str> = queries.filter_map(Value::as_str).collect();
                format!("search: {}", queries.join(" | "))
            }
            "remember" => format!("remember: {}", text("folder")),
            "process" => {
                let id = self.input.get("id").and_then(Value::as_u64);
                let stop = self.input.get("stop").and_then(Value::as_bool).unwrap_or(false);
                match id {
                    Some(id) if stop => format!("process: stop {id}"),
                    Some(id) => format!("process: read {id}"),
                    None => "process: list".into(),
                }
            }
            other => other.to_owned(),
        }
    }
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
