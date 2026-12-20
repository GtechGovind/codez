//! What the AI can do on this computer. Each tool is one file.
//!
//! To add a tool: write its file, then add it to [`Tools::specs`] and [`Tools::run`].

pub mod ask;
pub mod background;
pub mod bash;
pub mod output;
pub mod plan;
pub mod read_only;
pub mod remember;
pub mod run;
pub mod search;
pub mod team;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    domain::{Event, Settings, ToolCall},
    project::Project,
    questions::Questions,
    run::{Runs, Workdir},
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
    /// The session's plan and questions. `None` outside a session: then there are no `plan` and `ask`, and
    /// no plan to wait for.
    pipeline: Option<Pipeline>,
    /// Commands that write wait for an approved plan.
    plan_first: bool,
}

/// What the `plan` and `ask` tools need: the session, its plan, the questions, and the task's events.
#[derive(Clone)]
pub struct Pipeline {
    pub session_id: String,
    /// The plan this agent follows: its own, or its parent's in a subchat.
    pub plan_file: PathBuf,
    /// A subchat follows its parent's plan, and has no `plan` tool.
    pub is_subchat: bool,
    pub questions: Questions,
    /// The task's events. A subchat's reach the parent's app through the parent's team.
    pub events: UnboundedSender<Event>,
    /// How long a safe question waits before it takes its suggested answer.
    pub fallback_after: Duration,
    /// The run of the plan's session: the parent's in a subchat.
    pub runs: Runs,
    /// The user's folder, where a run starts from.
    pub folder: PathBuf,
}

impl Pipeline {
    /// Sending only fails when the app no longer listens.
    pub fn send(&self, event: Event) {
        drop(self.events.send(event));
    }
}

impl Tools {
    /// `background` holds the background processes of the session, which outlive this task.
    pub fn new(
        folder: impl Into<Workdir>,
        settings: &Settings,
        project: Arc<Project>,
        background: Arc<Background>,
    ) -> Result<Self> {
        let bash = Bash::new(folder, settings, background.clone())?;
        Ok(Self {
            bash,
            project,
            background,
            output_limit: settings.output_limit,
            team: None,
            pipeline: None,
            plan_first: settings.plan_first,
        })
    }

    /// The index of the project folder.
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// Gives the agent the `agent` tool, to start and manage subchats.
    pub fn with_team(self, team: Team) -> Self {
        Self { team: Some(team), ..self }
    }

    /// Gives the agent its session's plan and questions: the `ask` tool, and `plan` at the top level.
    pub fn with_pipeline(self, pipeline: Pipeline) -> Self {
        Self { pipeline: Some(pipeline), ..self }
    }

    pub fn has_team(&self) -> bool {
        self.team.is_some()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut specs = vec![bash::spec(), search::spec(), remember::spec(), background::spec()];
        specs.extend(self.pipeline.is_some().then(ask::spec));
        specs.extend(self.top_level().is_some().then(plan::spec));
        specs.extend(self.top_level().is_some().then(run::spec));
        specs.extend(self.team.is_some().then(team::spec));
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
                if let Some(refusal) = self.plan_refusal(call) {
                    return refusal;
                }
                let result = self.bash.call(&call.input, output_file, control).await;
                return result.unwrap_or_else(|error| format!("The tool could not run: {error:#}"));
            }
            "search" => search::call(&self.project, &call.input).await,
            "remember" => remember::call(&self.project, &call.input).await,
            "process" => background::call(&self.background, &call.input, self.output_limit),
            "agent" if let Some(team) = &self.team => team.call(&call.input).await,
            "ask" if let Some(pipeline) = &self.pipeline => {
                ask::call(pipeline, &call.id, &call.input, control.stop).await
            }
            "plan" if let Some(pipeline) = self.top_level() => {
                plan::call(pipeline, &call.id, &call.input, control.stop).await
            }
            "run" if let Some(pipeline) = self.top_level() => run::call(&pipeline.runs, &call.input).await,
            other => {
                let names: Vec<&str> = self.specs().iter().map(|spec| spec.name).collect();
                return format!("There is no tool named {other:?}. Use {}.", names.join(", "));
            }
        };
        // The same last line as bash, so that the app and the AI read every tool the same way.
        let (text, code) = match result {
            Ok(text) => (text, 0),
            Err(error) => (format!("The tool could not run: {error:#}"), 1),
        };
        format!("{}\n[exit {code}, {:.1}s]", text.trim_end(), started.elapsed().as_secs_f64())
    }

    /// The pipeline of a top-level session, which keeps its own plan.
    fn top_level(&self) -> Option<&Pipeline> {
        self.pipeline.as_ref().filter(|pipeline| !pipeline.is_subchat)
    }

    /// Why a bash call may not run yet: it may write, and the plan does not allow changes. Commands that only
    /// read, build or test always run.
    fn plan_refusal(&self, call: &ToolCall) -> Option<String> {
        let pipeline = self.pipeline.as_ref().filter(|_| self.plan_first)?;
        let in_background = call.input.get("background").and_then(Value::as_bool).unwrap_or(false);
        let command = call.input.get("command").and_then(Value::as_str).unwrap_or_default();
        if read_only::is_read_only(call) || (!in_background && read_only::is_build_or_test(command)) {
            return None;
        }
        let why = match plan::read(&pipeline.plan_file) {
            Ok(Some(plan)) if plan.allows_changes() => return None,
            Ok(Some(plan)) if plan.is_finished => "the plan is finished".to_owned(),
            Ok(Some(plan)) => format!("plan v{} is not approved yet", plan.version),
            Ok(None) => "there is no approved plan yet".to_owned(),
            Err(error) => format!("the plan could not be read ({error:#})"),
        };
        let next = match pipeline.is_subchat {
            true => "You follow your lead's plan: report back or `ask` your lead.",
            false => {
                "Submit a plan with the plan tool (or `plan tiny` for a tiny change) and wait for the \
                      user's approval."
            }
        };
        Some(format!(
            "[codez] This command may change files, and {why}. {next} Commands that only read, and plain \
             build or test commands, run now.\n[exit 1, 0.0s]"
        ))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;

    /// A pipeline in a new folder, with its events.
    pub fn pipeline(
        session: &str,
        fallback_after: Duration,
    ) -> (Pipeline, UnboundedReceiver<Event>, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let (events, receiver) = unbounded_channel();
        let pipeline = Pipeline {
            session_id: session.into(),
            plan_file: folder.path().join(plan::PLAN_FILE),
            is_subchat: false,
            questions: Questions::default(),
            events,
            fallback_after,
            runs: Runs::new(folder.path().join(crate::run::RUN_FILE), folder.path().join("runs")),
            folder: folder.path().join("project"),
        };
        (pipeline, receiver, folder)
    }
}
