use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Message, Usage};

/// What a list of sessions shows. Dates are in milliseconds since 1970.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    /// The project folder the AI works in.
    pub folder: PathBuf,
    /// The start of the first message. Empty until there is one.
    pub title: String,
    /// The model of this session. `None` in a session from before this was kept: it uses the one in the
    /// settings.
    #[serde(default)]
    pub model: Option<String>,
    /// How the last task ended. `None` before the first one, and while one runs.
    #[serde(default)]
    pub last_task: Option<TaskEnd>,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub is_archived: bool,
    pub created_at: u64,
    pub updated_at: u64,
    pub usage: Usage,
}

/// The title a session gets from its first message.
pub fn title_of(message: &str) -> String {
    const LONGEST: usize = 60;
    message.trim().lines().next().unwrap_or_default().chars().take(LONGEST).collect()
}

/// How a task ended, and what it took.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskEnd {
    Done { seconds: f64, commands: usize, tokens: u64, cost_usd: Option<f64> },
    Stopped { seconds: f64 },
    Failed { message: String },
}

/// A session that has the text the user searched for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub session_id: String,
    /// The words around the match, on one line. Empty if only the title matches.
    pub snippet: String,
}

/// Everything needed to show one session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetails {
    pub info: SessionInfo,
    pub messages: Vec<Message>,
}
