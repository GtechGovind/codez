//! Searches the project index. See [`crate::project::search`].

use std::sync::Arc;

use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolSpec;
use crate::project::{BUSY, Project, search};

/// The most queries in one call, as the spec says.
const MAX_QUERIES: usize = 5;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "search",
        description: "Find the place in this project without reading it all. Searches the index of its files, and of \
            its documents: PDF, Word, PowerPoint and spreadsheets are read as text, and files of library \
            folders are named @folder/…. Give 1 to 5 short queries, one for each part of what you look for: \
            names, words or paths. Returns path:START-END refs grouped by folder, best first, with a quote \
            of the matching line for documents, and related code (imports, callers, documents that name the \
            file) when there are few hits. Begin here when you look for something, then read the lines it \
            points to with bash: that costs far less than whole files.",
        input: json!({
            "type": "object",
            "properties": {
                "queries": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MAX_QUERIES },
                "budget": { "type": "integer", "description": "Most refs to return: 12 if not given, at most 40" }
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
    ensure!((1..=MAX_QUERIES).contains(&input.queries.len()), "give 1 to {MAX_QUERIES} queries");
    let project = project.clone();
    let found = tokio::task::spawn_blocking(move || {
        project.with_fresh(|index| search::search(index, &input.queries, input.budget))
    })
    .await??;
    Ok(found.unwrap_or_else(|| BUSY.into()))
}
