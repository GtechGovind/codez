//! Subchats: helper agents that the agent of a session starts, and that work at the same time.
//!
//! A subchat is a normal session of the same folder, with a parent. Nothing locks files: the prompts ask the
//! agents to keep apart. See `.context/backend/stories/09-run-agents-in-parallel.md`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use anyhow::{Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc::UnboundedSender, watch},
    time::{Instant, sleep_until},
};
use tokio_util::sync::CancellationToken;

use super::ToolSpec;
use crate::{
    Backend,
    domain::{Event, SessionInfo, TaskEnd, without_notes},
};

/// How many subchats of one session may work at the same time.
pub const MAX_WORKING: usize = 6;
/// How long `wait` waits if the agent does not say.
const WAIT_LIMIT_S: u64 = 1800;

/// Added to the prompt of an agent that has the `agent` tool.
pub const PARENT_NOTE: &str = "\
# Subchats

When the task splits into independent parts, the `agent` tool can start up to 6 subchats that work at the same \
time. A subchat is a helper agent in this folder, with bash, search, remember and process. It does not see this \
conversation, so its prompt must say all it needs: the goal, the files, how to check. `wait` returns their final \
answers.

- Give every file to one agent only. Name in each prompt the files that subchat may change, and do not change them \
yourself while it works. No two agents may write the same file or make changes that conflict, such as one renaming \
what another uses.
- Files that every part touches, such as a module list or a build file, stay with you: change them after `wait`.
- Small or tightly linked work is faster alone. After `wait`, check the whole result: build and test.";

/// Added to the prompt of a subchat.
pub const SUBCHAT_NOTE: &str = "\
# You are a subchat

Another agent started you for one part of its task, and other subchats may work in this folder at the same time. \
Change only the files your task names, or new files of your own. If you need a change in another file, say so in \
your final answer instead of making it. Your final answer goes to that agent, not to a person: what you changed, \
where, what you checked, and what is left.";

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "agent",
        description: "Start and manage subchats: helper agents in this folder that work at the same time as you. \
            `start` needs a short `name` and the `prompt`, and returns the subchat's id at once. `wait` returns \
            the final answers when the subchats in `ids` (all of this task if empty) have ended, or after \
            `timeout_s`. `message` sends a follow-up `text` to a subchat that has ended. `list` shows them all. \
            `stop` stops one. At most 6 work at the same time.",
        input: json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["start", "wait", "message", "list", "stop"] },
                "name": { "type": "string" },
                "prompt": { "type": "string" },
                "id": { "type": "string" },
                "text": { "type": "string" },
                "ids": { "type": "array", "items": { "type": "string" } },
                "timeout_s": { "type": "integer" }
            },
            "required": ["action"],
            "additionalProperties": false
        }),
    }
}

/// The input described in [`spec`].
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Input {
    Start {
        name: String,
        prompt: String,
    },
    Wait {
        #[serde(default)]
        ids: Vec<String>,
        timeout_s: Option<u64>,
    },
    Message {
        id: String,
        text: String,
    },
    List,
    Stop {
        id: String,
    },
}

/// The subchats of one task of the parent.
pub struct Team {
    backend: Backend,
    parent: String,
    folder: PathBuf,
    model: String,
    /// The parent's events, which also carry those of its subchats to the app.
    events: UnboundedSender<Event>,
    /// Cancelled when the parent is stopped, or when its task ends.
    stop: CancellationToken,
    state: Arc<State>,
}

/// The subchats started or sent a message in this task.
#[derive(Default)]
struct State {
    subchats: Mutex<HashMap<String, Subchat>>,
    /// Changes each time a subchat ends.
    ended: watch::Sender<u64>,
}

struct Subchat {
    name: String,
    /// The last event of its task, `None` while it works.
    end: Option<Event>,
}

impl Team {
    /// `stop` should be a child of the parent's own stop.
    pub fn new(
        backend: Backend,
        parent: &SessionInfo,
        model: &str,
        events: UnboundedSender<Event>,
        stop: CancellationToken,
    ) -> Self {
        Self {
            backend,
            parent: parent.id.clone(),
            folder: parent.folder.clone(),
            model: model.into(),
            events,
            stop,
            state: Arc::default(),
        }
    }

    pub async fn call(&self, input: &Value) -> Result<String> {
        match serde_json::from_value(input.clone())? {
            Input::Start { name, prompt } => self.start(&name, &prompt),
            Input::Wait { ids, timeout_s } => self.wait(ids, timeout_s).await,
            Input::Message { id, text } => {
                self.check_is_mine(&id)?;
                self.send(&id, &text)?;
                Ok(format!("Sent to {id}. Call wait for its answer."))
            }
            Input::List => self.list(),
            Input::Stop { id } => {
                self.check_is_mine(&id)?;
                self.backend.stop(&id);
                Ok(format!("Stopping {id}."))
            }
        }
    }

    fn start(&self, name: &str, prompt: &str) -> Result<String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!name.is_empty(), "give the subchat a short name");
        ensure!(!prompt.trim().is_empty(), "write the prompt of the subchat");
        self.check_room()?;
        let info = self.backend.create_subchat(&self.parent, &self.folder, &name, &self.model)?;
        self.send(&info.id, prompt)?;
        Ok(format!("Started subchat {} ({name}). Call wait for its answer.", info.id))
    }

    /// Starts a task in the subchat, and passes its events on to the app.
    fn send(&self, id: &str, text: &str) -> Result<()> {
        self.check_room()?;
        let details = self.backend.open_session(id)?;
        let mut events = self.backend.send(id, text)?;
        self.state.lock().insert(id.into(), Subchat { name: details.info.title.clone(), end: None });
        let started = Event::SubchatStarted { details: Box::new(details), text: text.trim().into() };
        drop(self.events.send(started));

        let (id, backend, state) = (id.to_owned(), self.backend.clone(), self.state.clone());
        let (parent_events, stop) = (self.events.clone(), self.stop.clone());
        tokio::spawn(async move {
            let mut is_stopping = false;
            loop {
                let event = tokio::select! {
                    event = events.recv() => event,
                    () = stop.cancelled(), if !is_stopping => {
                        is_stopping = true;
                        backend.stop(&id);
                        continue;
                    }
                };
                let Some(event) = event else { break };
                if matches!(event, Event::Done { .. } | Event::Stopped | Event::Failed { .. }) {
                    state.end(&id, event.clone());
                }
                // Sending only fails when the app no longer listens.
                drop(parent_events.send(Event::Subchat { session_id: id.clone(), event: Box::new(event) }));
            }
        });
        Ok(())
    }

    async fn wait(&self, ids: Vec<String>, timeout_s: Option<u64>) -> Result<String> {
        let ids = if ids.is_empty() { self.state.lock().keys().cloned().collect() } else { ids };
        ensure!(!ids.is_empty(), "no subchat was started in this task");
        for id in &ids {
            ensure!(self.state.lock().contains_key(id), "{id} was not started in this task. Call list.");
        }
        let deadline = Instant::now() + Duration::from_secs(timeout_s.unwrap_or(WAIT_LIMIT_S));
        let mut ended = self.state.ended.subscribe();
        while !ids.iter().all(|id| self.state.has_ended(id)) {
            tokio::select! {
                _ = ended.changed() => {}
                () = sleep_until(deadline) => break,
                () = self.stop.cancelled() => break,
            }
        }
        let subchats = self.state.lock();
        let report = ids.iter().filter_map(|id| {
            let subchat = subchats.get(id)?;
            let end = match &subchat.end {
                None => "still working".into(),
                Some(Event::Done { text }) => format!("done\n{}", without_notes(text)),
                Some(Event::Failed { message }) => format!("failed: {message}"),
                Some(_) => "stopped".into(),
            };
            Some(format!("## {} ({id}): {end}", subchat.name))
        });
        Ok(report.collect::<Vec<_>>().join("\n\n"))
    }

    fn list(&self) -> Result<String> {
        let subchats = self.backend.subchats_of(&self.parent)?;
        if subchats.is_empty() {
            return Ok("There are no subchats yet.".into());
        }
        let line = |info: &SessionInfo| {
            let status = match (self.state.has_ended(&info.id), &info.last_task) {
                (false, _) if self.state.lock().contains_key(&info.id) => "working",
                (_, Some(TaskEnd::Done { .. })) => "done",
                (_, Some(TaskEnd::Stopped { .. })) => "stopped",
                (_, Some(TaskEnd::Failed { .. })) => "failed",
                (_, None) => "not started",
            };
            let cost = info.usage.cost_usd.map(|cost| format!(", ${cost:.2}")).unwrap_or_default();
            format!("{}  {}: {status}{cost}", info.id, info.title)
        };
        Ok(subchats.iter().map(line).collect::<Vec<_>>().join("\n"))
    }

    fn check_room(&self) -> Result<()> {
        let working = self.state.lock().values().filter(|subchat| subchat.end.is_none()).count();
        ensure!(
            working < MAX_WORKING,
            "{MAX_WORKING} subchats are working already. Wait for one of them to end first."
        );
        Ok(())
    }

    fn check_is_mine(&self, id: &str) -> Result<()> {
        if !self.backend.subchats_of(&self.parent)?.iter().any(|info| info.id == id) {
            bail!("{id} is not a subchat of this session. Call list.");
        }
        Ok(())
    }
}

impl Drop for Team {
    /// Subchats do not outlive the task of their parent.
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

impl State {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Subchat>> {
        self.subchats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, id: &str, event: Event) {
        if let Some(subchat) = self.lock().get_mut(id) {
            subchat.end = Some(event);
        }
        self.ended.send_modify(|count| *count += 1);
    }

    fn has_ended(&self, id: &str) -> bool {
        self.lock().get(id).is_some_and(|subchat| subchat.end.is_some())
    }
}
