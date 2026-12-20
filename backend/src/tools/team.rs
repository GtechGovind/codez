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
    domain::{Event, OpenQuestion, SessionInfo, TaskEnd, without_notes},
};

/// How many subchats of one session may work at the same time.
pub const MAX_WORKING: usize = 6;
/// How long `wait` waits if the agent does not say.
const WAIT_LIMIT_S: u64 = 1800;
/// `wait` returns final answers up to this many characters whole, and the start of longer ones. Every answer
/// stays in the parent's context for the rest of its task, and is read again on each turn.
const ANSWER_LIMIT: usize = 4000;

/// Added to the prompt of a subchat.
pub const SUBCHAT_NOTE: &str = include_str!("../../prompts/subchat_note.md");

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "agent",
        description: include_str!("../../prompts/agent_tool.md"),
        input: json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["start", "wait", "message", "list", "stop", "answer"] },
                "name": { "type": "string" },
                "prompt": { "type": "string" },
                "task": { "type": "string" },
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
        /// A plan task: the helper works in a worktree of its own for it.
        task: Option<String>,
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
    /// Answers a subchat's question. `id` is the question's.
    Answer {
        id: String,
        text: String,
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
            Input::Start { name, prompt, task } => self.start(&name, &prompt, task.as_deref()).await,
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
            Input::Answer { id, text } => {
                ensure!(!text.trim().is_empty(), "write the answer in `text`");
                if !self.backend.answer_question(&self.parent, &id, &text)? {
                    bail!("no question {id} of a subchat waits. Call list.");
                }
                Ok(format!("Answered {id}. Call wait for the subchat's answer."))
            }
        }
    }

    async fn start(&self, name: &str, prompt: &str, task: Option<&str>) -> Result<String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!name.is_empty(), "give the subchat a short name");
        ensure!(!prompt.trim().is_empty(), "write the prompt of the subchat");
        self.check_room()?;
        let info = self.backend.create_subchat(&self.parent, &self.folder, &name, &self.model)?;
        let worktree = match task {
            Some(task) => match self.task_worktree(task, &info.id).await {
                Ok(worktree) => Some(worktree),
                Err(error) => {
                    let _ = self.backend.delete_session(&info.id);
                    return Err(error);
                }
            },
            None => None,
        };
        if let Err(error) = self.send(&info.id, prompt) {
            // An empty subchat would only clutter the list. Its own error matters less than this one.
            let _ = self.backend.delete_session(&info.id);
            return Err(error);
        }
        let place = worktree.map(|path| format!(" It works in {}.", path.display())).unwrap_or_default();
        Ok(format!("Started subchat {} ({name}).{place} Call wait for its answer.", info.id))
    }

    /// A worktree of its own for the plan task `task`, which the helper `owner` works in.
    async fn task_worktree(&self, task: &str, owner: &str) -> Result<PathBuf> {
        let runs = self.backend.runs_of(&self.parent)?;
        ensure!(
            runs.load()?.is_some(),
            "no run has started: give a task its own worktree once the user approves the plan"
        );
        let (task, owner) = (task.to_owned(), owner.to_owned());
        let work = tokio::task::spawn_blocking(move || runs.task_worktree(&task, Some(&owner))).await??;
        Ok(work.worktree)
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
        let mut asked = self.backend.questions().changed();
        loop {
            // A subchat that asks waits for the answer, so the lead hears of it at once.
            let questions = self.questions();
            if !questions.is_empty() {
                let report = self.report(&ids);
                return Ok(format!("{}\n\n{report}", questions.join("\n\n")));
            }
            if ids.iter().all(|id| self.state.has_ended(id)) {
                break;
            }
            tokio::select! {
                _ = ended.changed() => {}
                _ = asked.changed() => {}
                () = sleep_until(deadline) => break,
                () = self.stop.cancelled() => break,
            }
        }
        Ok(self.report(&ids))
    }

    /// The open questions of this task's subchats, for the lead.
    fn questions(&self) -> Vec<String> {
        let subchats: HashMap<String, String> =
            self.state.lock().iter().map(|(id, subchat)| (id.clone(), subchat.name.clone())).collect();
        let ids: Vec<String> = subchats.keys().cloned().collect();
        let questions = self.backend.questions().of(&ids);
        questions.iter().map(|open| question_text(open, &subchats[&open.session_id])).collect()
    }

    /// How each subchat in `ids` stands, with the final answers.
    fn report(&self, ids: &[String]) -> String {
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
        report.collect::<Vec<_>>().join("\n\n")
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
            let cost = info.usage.cost_usd.map(|cost| format!(", ${cost:.2}")).unwrap_or_default();
            let questions = self.backend.questions().of(std::slice::from_ref(&info.id));
            let asks =
                questions.iter().map(|open| format!("\n  question {}: {}", open.id, open.question.question));
            format!("{}  {}: {status}{cost}{}", info.id, info.title, asks.collect::<String>())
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

/// A subchat's question as the lead reads it in `wait`.
fn question_text(open: &OpenQuestion, name: &str) -> String {
    let question = &open.question;
    let mut lines = vec![format!("## question {} from {name}: {}", open.id, question.question)];
    if !question.context.is_empty() {
        lines.push(format!("context: {}", question.context));
    }
    for (index, option) in question.options.iter().enumerate() {
        let detail = if option.detail.is_empty() { String::new() } else { format!(" — {}", option.detail) };
        lines.push(format!("{}. {}{detail}", index + 1, option.label));
    }
    if let Some(label) = question.suggested.and_then(|index| question.options.get(index)) {
        lines.push(format!("suggested: {}", label.label));
    }
    if question.multi {
        lines.push("several may be picked".into());
    }
    if question.risky {
        lines.push("risky: ask the user".into());
    }
    lines.push(format!(
        "Answer with {{action: answer, id: \"{}\", text}}, or ask the user with `ask` (from: \"{name}\") and pass \
         the answer on. Then wait again.",
        open.id
    ));
    lines.join("\n")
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
    use serde_json::json;
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;
    use crate::{domain::Question, keys::Keys, questions::Reply};

    #[tokio::test]
    async fn a_subchats_question_wakes_wait_and_answer_resolves_it() {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), Keys::new("codez-test-team"));
        let lead = backend.create_session(home.path()).unwrap();
        let subchat = backend.create_subchat(&lead.id, home.path(), "SDE T1", "m").unwrap();
        let (events, _receiver) = unbounded_channel();
        let team = Arc::new(Team::new(backend.clone(), &lead, "m", events, CancellationToken::new()));
        team.state.lock().insert(subchat.id.clone(), Subchat { name: "SDE T1".into(), end: None });

        let waiting = {
            let team = team.clone();
            tokio::spawn(async move { team.call(&json!({"action": "wait"})).await })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiting.is_finished());
        let question = Question::from_input(&json!({"question": "Which file?", "context": "read lib.rs",
            "options": [{"label": "a.rs", "detail": "small"}, {"label": "b.rs"}], "suggested": 0}))
        .unwrap();
        let open = OpenQuestion {
            id: "q1".into(),
            session_id: subchat.id.clone(),
            question,
            asked_at: 1,
            times_out_at: None,
        };
        let reply = backend.questions().ask(open, false);

        let report = tokio::time::timeout(Duration::from_secs(5), waiting).await.unwrap().unwrap().unwrap();
        assert!(
            report.starts_with(
                "## question q1 from SDE T1: Which file?\ncontext: read lib.rs\n1. a.rs — small"
            )
        );
        assert!(report.contains("suggested: a.rs"), "{report}");
        assert!(report.contains("{action: answer, id: \"q1\", text}"), "{report}");
        assert!(report.contains(&format!("## SDE T1 ({}): still working", subchat.id)), "{report}");
        let list = team.call(&json!({"action": "list"})).await.unwrap();
        assert!(list.contains("question q1: Which file?"), "{list}");

        assert!(team.call(&json!({"action": "answer", "id": "q2", "text": "x"})).await.is_err());
        let answered = team.call(&json!({"action": "answer", "id": "q1", "text": "a.rs"})).await.unwrap();
        assert!(answered.starts_with("Answered q1."), "{answered}");
        assert_eq!(reply.await.unwrap(), Reply::Text("a.rs".into()));
        assert!(backend.open_questions(&lead.id).is_empty());
    }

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
