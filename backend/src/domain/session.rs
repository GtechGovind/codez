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
    pub created_at: u64,
    pub updated_at: u64,
    pub usage: Usage,
}

/// Everything needed to show one session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetails {
    pub info: SessionInfo,
    pub messages: Vec<Message>,
}
