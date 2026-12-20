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
/// `wait` returns final answers up to this many characters whole, and the start of longer ones. Every answer
/// stays in the parent's context for the rest of its task, and is read again on each turn.
const ANSWER_LIMIT: usize = 4000;

/// Added to the prompt of a subchat.
pub const SUBCHAT_NOTE: &str = "\
# You are a subchat

Another agent leads the task and gave you one part of it. The aim is a part that fits the rest without rework.

- Others may work in this folder at the same time. Change only the files your task names, or new files of your own, \
so that nobody overwrites the other. If another file needs a change, report it.
- The plan of the whole task, if there is one, is the file named at the end of this prompt. Read it first. The lead \
keeps it up to date, so leave it as it is.
- When something is unclear, look in the plan, then use `search`, and decide small details yourself. You cannot \
reach the user. A critical addition or feature change that your task does not name is their decision: leave it out, \
finish the rest, and end with the question.
- Your final answer goes to the lead, not to a person: what you changed, where, what you checked, and what is left.";

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "agent",
        description: "Start and manage subchats: helper agents that work in this folder at the same time as you, \
            with bash, search, remember and process. They pay off when a task splits into independent parts. Small \
            or tightly linked work is faster alone.\n\
            - `start` needs a short `name` and the `prompt`, and returns the subchat's id at once. A subchat reads \
            the plan but not your conversation. So name its step, its files and its check, and without a plan also \
            the goal and all it has to know.\n\
            - Give every file to one subchat only, so that none overwrites another, and leave it alone while that \
            one works. Files that every part touches, such as a module list or a build file, stay with you: change \
            them after `wait`.\n\
            - `wait` returns the final answers when the subchats in `ids` (all of this task if empty) have ended, \
            or after `timeout_s` (1800 if not given). An answer longer than 4000 characters is cut, with the path \
            of the transcript that has the rest. Subchats are stopped when your task ends, so wait for them before \
            your final answer. Then build and test the whole, as each checked only its part.\n\
            - If an answer ends with a question, settle a small detail from the plan or with `search`. A critical \
            addition or feature change is the user's decision: pass it on with `ask`.\n\
            - Subchats save your context when they do the reading. Ask for short answers, and build on them instead \
            of reading the same again.\n\
            - `message` sends a follow-up `text` to a subchat that has ended. `list` shows them all. `stop` stops \
            one. At most 6 work at the same time.",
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
        if let Err(error) = self.send(&info.id, prompt) {
            // An empty subchat would only clutter the list. Its own error matters less than this one.
            let _ = self.backend.delete_session(&info.id);
            return Err(error);
        }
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
        let wait = Duration::from_secs(timeout_s.unwrap_or(WAIT_LIMIT_S));
        // A very long wait would overflow the clock.
        let deadline = Instant::now()
            .checked_add(wait)
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(WAIT_LIMIT_S));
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
                Some(Event::Done { text }) => {
                    let transcript = self
                        .backend
                        .attachments_folder(id)
                        .ok()
                        .map(|folder| folder.with_file_name("transcript.json").display().to_string());
                    format!("done\n{}", shortened(without_notes(text), transcript.as_deref()))
                }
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
                // Also one of an earlier task that the user started again.
                _ if self.backend.is_working(&info.id) => "working",
                (false, _) if self.state.lock().contains_key(&info.id) => "working",
                (_, Some(TaskEnd::Done { .. })) => "done",
                (_, Some(TaskEnd::Stopped { .. })) => "stopped",
                (_, Some(TaskEnd::Failed { .. })) => "failed",
                (_, None) => "not started",
            };
            let cost = info.usage.reported_cost_usd.map(|cost| format!(", ${cost:.2}")).unwrap_or_default();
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

    /// A question ends the task, and that would stop the subchats in the middle of their work.
    pub fn check_all_ended(&self) -> Result<()> {
        let is_one_working = self.state.lock().values().any(|subchat| subchat.end.is_none());
        ensure!(!is_one_working, "subchats are still working, and a question stops them. Call wait first.");
        Ok(())
    }

    fn check_is_mine(&self, id: &str) -> Result<()> {
        if !self.backend.subchats_of(&self.parent)?.iter().any(|info| info.id == id) {
            bail!("{id} is not a subchat of this session. Call list.");
        }
        Ok(())
    }
}

/// The answer if it is short, else its start and where the rest is. The cut is at the end of a line if one is
/// near.
fn shortened(answer: &str, transcript: Option<&str>) -> String {
    let Some((end, _)) = answer.char_indices().nth(ANSWER_LIMIT) else {
        return answer.into();
    };
    let start = &answer[..end];
    let start = match start.rfind('\n') {
        Some(line_end) if line_end > end * 3 / 4 => &start[..line_end],
        _ => start,
    };
    let rest = answer[start.len()..].chars().count();
    let place = match transcript {
        Some(path) => format!("All of it is the last message of {path}"),
        None => "Ask the subchat with `message` for what you need".into(),
    };
    format!("{}\n[codez] {rest} more characters are cut here. {place}.", start.trim_end())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_description_gives_the_real_limits() {
        let description = spec().description;
        assert!(description.contains(&format!("At most {MAX_WORKING} work")), "{description}");
        assert!(description.contains(&format!("({WAIT_LIMIT_S} if not given)")), "{description}");
        assert!(description.contains(&format!("longer than {ANSWER_LIMIT} characters")), "{description}");
    }

    #[test]
    fn a_short_answer_is_whole() {
        let answer = "é".repeat(ANSWER_LIMIT);
        assert_eq!(shortened(&answer, Some("/s/transcript.json")), answer);
    }

    #[test]
    fn a_long_answer_is_cut_at_a_line_with_the_place_of_the_rest() {
        let answer = format!("{}\n{}", "a".repeat(3900), "é".repeat(1000));
        let short = shortened(&answer, Some("/s/transcript.json"));
        assert!(short.starts_with(&format!("{}\n[codez] 1001 more characters", "a".repeat(3900))), "{short}");
        assert!(short.ends_with("All of it is the last message of /s/transcript.json."), "{short}");

        let without_lines = "é".repeat(5000);
        let short = shortened(&without_lines, None);
        assert!(short.starts_with(&"é".repeat(ANSWER_LIMIT)), "{short}");
        assert!(short.contains("1000 more characters"), "{short}");
    }
}
