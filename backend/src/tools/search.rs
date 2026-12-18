//! Searches the project index. See [`crate::project::search`].

use std::sync::Arc;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolSpec;
use crate::project::{BUSY, Project, search};

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "search",
        description: "Search the index of this project's files. Give 1 to 5 short queries, one for each part of \
            what you look for: names, words or paths. Returns path:START-END refs grouped by folder, best first, \
            with related code when there are few hits. Then read only the lines you need with bash.",
        input: json!({
            "type": "object",
            "properties": {
                "queries": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 5 },
                "budget": { "type": "integer", "description": "Most refs to return, 12 if not given" }
            },
            "required": ["queries"],
            "additionalProperties": false
        }),
    }
}

/// The input described in [`spec`].
#[derive(Deserialize)]
struct Input {
    queries: Vec<String>,
    budget: Option<usize>,
}

pub async fn call(project: &Arc<Project>, input: &Value) -> Result<String> {
    let input: Input = serde_json::from_value(input.clone())?;
    let project = project.clone();
    let found = tokio::task::spawn_blocking(move || {
        project.with_fresh(|index| search::search(index, &input.queries, input.budget))
    })
    .await??;
    Ok(found.unwrap_or_else(|| BUSY.into()))
}
