//! What the AI can do on this computer. Each tool is one file.
//!
//! To add a tool: write its file, then add it to [`Tools::specs`] and [`Tools::run`].

pub mod ask;
pub mod background;
pub mod bash;
pub mod output;
pub mod read_only;
pub mod remember;
pub mod search;
pub mod team;

use std::{path::Path, sync::Arc, time::Instant};

use anyhow::Result;
use serde_json::Value;

use crate::{
    domain::{Question, Settings, ToolCall},
    project::Project,
};
use background::Background;
use bash::{Bash, Control};
use team::Team;

/// How a tool is described to the AI.
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the input.
    pub input: Value,
}

pub struct Tools {
    bash: Bash,
    project: Arc<Project>,
    background: Arc<Background>,
    output_limit: usize,
    /// The subchats this agent manages. `None` in a subchat: only the parent manages.
    team: Option<Team>,
}

impl Tools {
    /// `background` holds the background processes of the session, which outlive this task.
    pub fn new(
        folder: &Path,
        settings: &Settings,
        project: Arc<Project>,
        background: Arc<Background>,
    ) -> Result<Self> {
        let bash = Bash::new(folder, settings, background.clone())?;
        Ok(Self { bash, project, background, output_limit: settings.output_limit, team: None })
    }

    /// The index of the project folder.
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// Gives the agent the `agent` tool, to start and manage subchats.
    pub fn with_team(self, team: Team) -> Self {
        Self { team: Some(team), ..self }
    }

    pub fn has_team(&self) -> bool {
        self.team.is_some()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![bash::spec(), search::spec(), remember::spec(), background::spec()];
        // Only the agent that the user talks to asks them.
        if self.team.is_some() {
            specs.extend([team::spec(), ask::spec()]);
        }
        specs
    }

    /// Whether a call only reads, so that it can run at the same time as others that only read.
    pub fn is_read_only(call: &ToolCall) -> bool {
        read_only::is_read_only(call)
    }

    /// Runs a tool and returns the text for the AI. A problem is also text, so the AI can react to it.
    pub async fn run(&self, call: &ToolCall, output_file: &Path, control: &Control<'_>) -> String {
        let started = Instant::now();
        let result = match call.tool.as_str() {
            "bash" => {
                let result = self.bash.call(&call.input, output_file, control).await;
                return result.unwrap_or_else(|error| format!("The tool could not run: {error:#}"));
            }
            "search" => search::call(&self.project, &call.input).await,
            "remember" => remember::call(&self.project, &call.input).await,
            "process" => background::call(&self.background, &call.input, self.output_limit),
            Question::TOOL if let Some(team) = &self.team => {
                team.check_all_ended().and_then(|()| ask::call(call))
            }
            "agent" if let Some(team) = &self.team => team.call(&call.input).await,
            other => {
                return format!("There is no tool named {other:?}. Use bash, search, remember or process.");
            }
        };
        // The same last line as bash, so that the app and the AI read every tool the same way.
        let (text, code) = match result {
            Ok(text) => (text, 0),
            Err(error) => (format!("The tool could not run: {error:#}"), 1),
        };
        format!("{}\n[exit {code}, {:.1}s]", text.trim_end(), started.elapsed().as_secs_f64())
    }
}
