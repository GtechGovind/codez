//! Keeps what the agent learned about a folder for the project map of later sessions.

use std::sync::Arc;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolSpec;
use crate::project::{BUSY, PROJECT_NOTE, Project};

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "remember",
        description: "Keep one line about a folder of this project, after you have read it: what it does, where \
            the main parts are, what to watch for. Use the folder path, or \"project\" for the whole project. It \
            replaces the line before, is shown in the project map of new sessions, and is dropped when a file \
            is added to the folder or removed from it.",
        input: json!({
            "type": "object",
            "properties": {
                "folder": { "type": "string" },
                "summary": { "type": "string" }
            },
            "required": ["folder", "summary"],
            "additionalProperties": false
        }),
    }
}

/// The input described in [`spec`].
#[derive(Deserialize)]
struct Input {
    folder: String,
    summary: String,
}

pub async fn call(project: &Arc<Project>, input: &Value) -> Result<String> {
    let input: Input = serde_json::from_value(input.clone())?;
    let project = project.clone();
    let done = tokio::task::spawn_blocking(move || project.remember(&input.folder, &input.summary)).await??;
    Ok(match done {
        Some(folder) => {
            let shown = if folder == PROJECT_NOTE { "the project".to_owned() } else { format!("{folder}/") };
            format!("Kept for {shown}. New sessions will see it in the project map.")
        }
        None => BUSY.into(),
    })
}
