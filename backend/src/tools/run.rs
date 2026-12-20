//! The `run` tool of the lead: the run branch and the task worktrees. It does what the lead asks and refuses
//! nothing that git allows: the lead decides when a task gets its own worktree and when it is merged.

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolSpec;
use crate::run::{Merged, Runs};

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "run",
        description: include_str!("../../prompts/run_tool.md"),
        input: json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["status", "worktree", "merge"] },
                "task": { "type": "string" },
                "title": { "type": "string" }
            },
            "required": ["action"],
            "additionalProperties": false
        }),
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Input {
    Status,
    Worktree {
        task: String,
    },
    Merge {
        task: String,
        #[serde(default)]
        title: String,
    },
}

pub async fn call(runs: &Runs, input: &Value) -> Result<String> {
    let input: Input = serde_json::from_value(input.clone()).context("the input is not valid")?;
    let runs = runs.clone();
    // git can take a moment on a large repository: not on the threads that run the tasks.
    tokio::task::spawn_blocking(move || match input {
        Input::Status => status(&runs),
        Input::Worktree { task } => {
            let work = runs.task_worktree(&task, None)?;
            Ok(format!(
                "{task} has its worktree at {} (from {}).",
                work.worktree.display(),
                short(&work.base)
            ))
        }
        Input::Merge { task, title } => merge(&runs, &task, &title),
    })
    .await?
}

fn status(runs: &Runs) -> Result<String> {
    let Some(run) = runs.load()? else {
        return Ok(
            "No run yet: it starts when the user approves the plan. Commands run in the user's folder \
                   until then."
                .into(),
        );
    };
    let (files, lines) = runs.size().unwrap_or_default();
    let target = run.target.as_deref().unwrap_or("a detached head");
    let mut text = format!(
        "Run branch {} from {} (the user's {target}), in {}.\nChanged so far: {files} files, {lines} lines.",
        run.branch,
        short(&run.start_commit),
        run.worktree.display(),
    );
    for work in &run.tasks {
        let state = match &work.merged {
            Some(merge) => format!("merged as {}", short(merge)),
            None => format!("worktree {}", work.worktree.display()),
        };
        let owner = work.owner.as_deref().map(|owner| format!(", helper {owner}")).unwrap_or_default();
        text.push_str(&format!("\n{}: {state}{owner}", work.id));
    }
    Ok(text)
}

fn merge(runs: &Runs, task: &str, title: &str) -> Result<String> {
    Ok(match runs.merge_task(task, title)? {
        Merged::Done(commit) => format!("Merged {task} into the run branch as {}.", short(&commit)),
        Merged::Nothing => format!("{task} had nothing new to merge."),
        Merged::Conflict(files) => format!(
            "Merging {task} stopped with conflicts in: {}. They wait in the run worktree: resolve them and \
             commit there, then merge {task} again; or `git merge --abort` there.",
            files.join(", ")
        ),
    })
}

fn short(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}
