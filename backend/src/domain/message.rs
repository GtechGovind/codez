use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Question;

/// One entry of the transcript. This is also its format in `transcript.json`, which the AI edits, so
/// it stays small and readable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Message {
    User {
        text: String,
        /// What the user added to the message: pictures, files, pages.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attached: Vec<Attached>,
    },
    Assistant(AssistantMessage),
    /// The result of a tool call.
    Output {
        call_id: String,
        text: String,
    },
}

/// Something the user added to a message, as it was sent. Pictures and PDFs are files in the session's
/// `attachments` folder, so that the transcript stays small. The rest is kept as the text the AI saw.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Attached {
    Picture {
        file: String,
    },
    Pdf {
        name: String,
        file: String,
    },
    /// `path` is from the project folder, or a full one outside it.
    File {
        path: String,
        text: String,
    },
    Folder {
        path: String,
        tree: String,
    },
    Paste {
        text: String,
    },
    Page {
        url: String,
        text: String,
    },
}

impl Attached {
    /// A short name for the app and the Markdown of a session.
    pub fn label(&self) -> String {
        match self {
            Self::Picture { .. } => "Picture".into(),
            Self::Pdf { name, .. } => name.clone(),
            Self::File { path, .. } | Self::Folder { path, .. } => path.clone(),
            Self::Paste { text } => format!("Pasted text · {} lines", text.lines().count()),
            Self::Page { url, .. } => url.clone(),
        }
    }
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

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Self::User { text: text.into(), attached: Vec::new() }
    }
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
            Question::TOOL => format!("ask: {}", text("question")),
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
