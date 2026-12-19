//! The one object the frontend uses.

use std::{
    collections::HashMap,
    env,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use futures::FutureExt;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

use crate::{
    agent::run_task,
    domain::{Event, SearchHit, SessionDetails, SessionInfo, Settings, TaskEnd, Usage},
    files::{read_json, write_json},
    keys::Keys,
    llm::{AiClient, check_model, provider_of},
    project::Projects,
    session::{Session, SessionStore, to_markdown},
    tools::{Tools, output::read_full, team::Team},
};

/// Cheap to clone: the clones share everything.
#[derive(Clone)]
pub struct Backend {
    settings_file: PathBuf,
    sessions: SessionStore,
    projects: Arc<Projects>,
    keys: Keys,
    running: RunningTasks,
}

impl Backend {
    /// `home` is the folder for settings and sessions. The app uses [`Backend::default_home`].
    pub fn new(home: &Path, keys: Keys) -> Self {
        Self {
            settings_file: home.join("settings.json"),
            sessions: SessionStore::new(home.join("sessions")),
            projects: Arc::new(Projects::new(home.join("projects"))),
            keys,
            running: RunningTasks::default(),
        }
    }

    /// `.codez` in the user's home folder.
    pub fn default_home() -> Result<PathBuf> {
        Ok(env::home_dir().context("the home folder was not found")?.join(".codez"))
    }

    // ---- Sessions ----

    /// The session gets the model of the settings, and keeps it when the settings change.
    pub fn create_session(&self, folder: &Path) -> Result<SessionInfo> {
        let model = self.settings()?.model;
        let mut session = self.sessions.create(folder)?;
        session.info.model = Some(model);
        session.save()?;
        self.projects.refresh_in_background(folder);
        Ok(session.info)
    }

    /// The last used session first.
    pub fn list_sessions(&self) -> Result<Vec<SessionInfo>> {
        self.sessions.list()
    }

    pub fn open_session(&self, id: &str) -> Result<SessionDetails> {
        let session = self.sessions.open(id)?;
        self.projects.refresh_in_background(&session.info.folder);
        Ok(SessionDetails { messages: session.transcript.messages().to_vec(), info: session.info })
    }

    /// This and the next three also work while a task runs. None of them moves the session in the list.
    pub fn rename_session(&self, id: &str, title: &str) -> Result<()> {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!title.is_empty(), "write a name for the session");
        self.sessions.edit(id, |session| session.title = title)
    }

    /// Used from the next task of this session on.
    pub fn set_session_model(&self, id: &str, model: &str) -> Result<()> {
        let model = model.trim();
        check_model(model)?;
        self.sessions.edit(id, |session| session.model = Some(model.into()))
    }

    pub fn pin_session(&self, id: &str, is_pinned: bool) -> Result<()> {
        self.sessions.edit(id, |session| session.is_pinned = is_pinned)
    }

    pub fn archive_session(&self, id: &str, is_archived: bool) -> Result<()> {
        self.sessions.edit(id, |session| session.is_archived = is_archived)
    }

    /// A new session with the same messages, folder and model, and ` (copy)` behind its title. Its usage
    /// starts at zero.
    pub fn duplicate_session(&self, id: &str) -> Result<SessionInfo> {
        Ok(self.sessions.duplicate(id)?.info)
    }

    /// Deletes the files of a session and of its subchats for good. Refused while a task of one of them runs.
    pub fn delete_session(&self, id: &str) -> Result<()> {
        let subchats = self.subchats_of(id)?;
        let ids: Vec<&str> = subchats.iter().map(|info| info.id.as_str()).chain([id]).collect();
        // Held until the files are gone, so that no task can start meanwhile.
        let _tasks = ids.iter().map(|id| self.running.start(id)).collect::<Result<Vec<_>>>();
        let _tasks = _tasks.context("stop the task first")?;
        ids.iter().try_for_each(|id| self.sessions.delete(id))
    }

    /// The sessions that the agent of this session started as its subchats, the last used first.
    pub fn subchats_of(&self, id: &str) -> Result<Vec<SessionInfo>> {
        let sessions = self.sessions.list()?;
        Ok(sessions.into_iter().filter(|info| info.parent.as_deref() == Some(id)).collect())
    }

    /// A subchat of `parent`, named `name`.
    pub(crate) fn create_subchat(
        &self,
        parent: &str,
        folder: &Path,
        name: &str,
        model: &str,
    ) -> Result<SessionInfo> {
        let mut session = self.sessions.create(folder)?;
        session.info.parent = Some(parent.into());
        session.info.title = name.into();
        session.info.model = Some(model.into());
        session.save()?;
        Ok(session.info)
    }

    /// The sessions whose title or messages have this text, the last used first. Searches what the user
    /// and the AI wrote, also the commands, but not what the commands printed.
    pub fn search_sessions(&self, text: &str) -> Result<Vec<SearchHit>> {
        self.sessions.search(text)
    }

    /// The conversation as Markdown, to paste somewhere else. Long outputs are shortened.
    pub fn session_as_markdown(&self, id: &str) -> Result<String> {
        let session = self.sessions.open(id)?;
        Ok(to_markdown(&session.info.title, session.transcript.messages()))
    }

    /// All that a command printed, if `output` (the text of `ToolFinished` or of the transcript) was cut
    /// in the middle. Like the short output, but without the last line, which says how the command ended.
    /// Beyond 4 MB this is cut in the middle too, and says so. `None` if it was not cut, or if the file is
    /// gone.
    pub fn full_output(&self, session_id: &str, output: &str) -> Result<Option<String>> {
        read_full(output, &self.sessions.outputs_folder(session_id)?)
    }

    // ---- Tasks ----

    /// Starts a task and returns at once. The events end with `Done`, `Stopped` or `Failed`.
    ///
    /// Must be called inside a tokio runtime.
    pub fn send(&self, session_id: &str, text: &str) -> Result<UnboundedReceiver<Event>> {
        ensure!(!text.trim().is_empty(), "write a message first");
        let task = self.running.start(session_id)?;

        let mut session = self.sessions.open(session_id)?;
        let mut settings = self.settings()?;
        if let Some(model) = &session.info.model {
            settings.model = model.clone();
        }
        let api_key = self.keys.get(provider_of(&settings.model)?)?;
        let ai = AiClient::new(&settings, api_key)?;
        let mut tools = Tools::new(&session.info.folder, &settings, self.projects.get(&session.info.folder))?;
        let text = text.trim().to_owned();

        let (sender, receiver) = unbounded_channel();
        // Only the parent manages subchats.
        if session.info.parent.is_none() {
            let stop = task.stop.child_token();
            let team = Team::new(self.clone(), &session.info, &settings.model, sender.clone(), stop);
            tools = tools.with_team(team);
        }
        tokio::spawn(async move {
            // Sending only fails when the app no longer listens. The task still completes.
            let on_event = |event| drop(sender.send(event));
            let (started, before) = (Instant::now(), session.info.usage.clone());
            session.info.last_task = None;
            // A bug that panics must still end the task with `Failed`, or the app waits for it forever.
            let work = AssertUnwindSafe(run_task(&ai, &tools, &mut session, &text, &task.stop, &on_event));
            let result = work.catch_unwind().await.unwrap_or_else(|panic| {
                let message = panic
                    .downcast_ref::<&str>()
                    .map(|text| text.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                Err(anyhow!("Codez hit an internal error: {message}"))
            });
            let last_event = finish(&mut session, &before, started.elapsed(), result);
            if !matches!(last_event, Event::Done { .. }) {
                // The last turn did not report its time.
                on_event(Event::UsageUpdated { usage: session.info.usage.clone() });
            }
            // End the task first, so that the app can send again as soon as it sees the last event.
            drop(task);
            on_event(last_event);
        });
        Ok(receiver)
    }

    /// Stops the running task. Does nothing if there is none.
    pub fn stop(&self, session_id: &str) {
        self.running.stop(session_id);
    }

    // ---- Settings and keys ----

    pub fn settings(&self) -> Result<Settings> {
        match self.settings_file.exists() {
            true => read_json(&self.settings_file),
            false => Ok(Settings::default()),
        }
    }

    /// Used from the next task on.
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        settings.check()?;
        check_model(&settings.model)?;
        if let Some(home) = self.settings_file.parent() {
            std::fs::create_dir_all(home)?;
        }
        write_json(&self.settings_file, settings)
    }

    /// Saves the key for the provider of this model, so one `gpt-...` model sets it for all of them.
    pub fn set_api_key(&self, model: &str, key: &str) -> Result<()> {
        ensure!(!key.trim().is_empty(), "the API key is empty");
        self.keys.set(provider_of(model)?, key.trim())
    }

    pub fn has_api_key(&self, model: &str) -> Result<bool> {
        self.keys.has(provider_of(model)?)
    }

    pub fn delete_api_key(&self, model: &str) -> Result<()> {
        self.keys.delete(provider_of(model)?)
    }
}

/// Saves how a task ended, and returns its last event. `before` is the usage when it started.
fn finish(
    session: &mut Session,
    before: &Usage,
    duration: Duration,
    result: Result<Option<String>>,
) -> Event {
    let seconds = duration.as_secs_f64();
    session.info.usage.seconds = before.seconds + seconds;
    let (event, end) = match result {
        Ok(Some(text)) => (Event::Done { text }, done(before, &session.info.usage)),
        Ok(None) => (Event::Stopped, TaskEnd::Stopped { seconds }),
        Err(error) => {
            let message = format!("{error:#}");
            (Event::Failed { message: message.clone() }, TaskEnd::Failed { message })
        }
    };
    session.info.last_task = Some(end);
    match session.save() {
        Ok(()) => event,
        Err(error) => Event::Failed { message: format!("the session could not be saved: {error:#}") },
    }
}

/// What a finished task took: the difference between the session's usage before and after it.
fn done(before: &Usage, after: &Usage) -> TaskEnd {
    let tokens = |usage: &Usage| usage.input_tokens + usage.output_tokens;
    TaskEnd::Done {
        seconds: after.seconds - before.seconds,
        commands: (after.commands - before.commands) as usize,
        tokens: tokens(after) - tokens(before),
        cost_usd: after.cost_usd.zip(before.cost_usd).map(|(after, before)| after - before),
    }
}

/// The sessions that have a task running now.
#[derive(Clone, Default)]
struct RunningTasks(Arc<Mutex<HashMap<String, CancellationToken>>>);

/// A running task. Dropping it marks the session as free.
struct RunningTask {
    session_id: String,
    stop: CancellationToken,
    tasks: RunningTasks,
}

impl RunningTasks {
    fn start(&self, session_id: &str) -> Result<RunningTask> {
        let mut tasks = self.lock();
        if tasks.contains_key(session_id) {
            bail!("this session is already working on a task");
        }
        let stop = CancellationToken::new();
        tasks.insert(session_id.into(), stop.clone());
        Ok(RunningTask { session_id: session_id.into(), stop, tasks: self.clone() })
    }

    fn stop(&self, session_id: &str) {
        if let Some(stop) = self.lock().get(session_id) {
            stop.cancel();
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for RunningTask {
    fn drop(&mut self) {
        self.tasks.lock().remove(&self.session_id);
    }
}
