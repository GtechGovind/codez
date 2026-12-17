//! The one object the frontend uses.

use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context, Result, bail, ensure};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

use crate::{
    agent::run_task,
    domain::{Event, SearchHit, SessionDetails, SessionInfo, Settings},
    files::{read_json, write_json},
    keys::Keys,
    llm::{AiClient, provider_of},
    session::{Session, SessionStore},
    tools::Tools,
};

pub struct Backend {
    settings_file: PathBuf,
    sessions: SessionStore,
    keys: Keys,
    running: RunningTasks,
}

impl Backend {
    /// `home` is the folder for settings and sessions. The app uses [`Backend::default_home`].
    pub fn new(home: &Path, keys: Keys) -> Self {
        Self {
            settings_file: home.join("settings.json"),
            sessions: SessionStore::new(home.join("sessions")),
            keys,
            running: RunningTasks::default(),
        }
    }

    /// `.codez` in the user's home folder.
    pub fn default_home() -> Result<PathBuf> {
        Ok(env::home_dir().context("the home folder was not found")?.join(".codez"))
    }

    // ---- Sessions ----

    pub fn create_session(&self, folder: &Path) -> Result<SessionInfo> {
        Ok(self.sessions.create(folder)?.info)
    }

    /// The last used session first.
    pub fn list_sessions(&self) -> Result<Vec<SessionInfo>> {
        self.sessions.list()
    }

    pub fn open_session(&self, id: &str) -> Result<SessionDetails> {
        let session = self.sessions.open(id)?;
        Ok(SessionDetails { messages: session.transcript.messages().to_vec(), info: session.info })
    }

    /// This and the next three also work while a task runs.
    pub fn rename_session(&self, _id: &str, _title: &str) -> Result<()> {
        bail!("not built yet")
    }

    /// Used from the next task of this session on.
    pub fn set_session_model(&self, _id: &str, _model: &str) -> Result<()> {
        bail!("not built yet")
    }

    pub fn pin_session(&self, _id: &str, _is_pinned: bool) -> Result<()> {
        bail!("not built yet")
    }

    pub fn archive_session(&self, _id: &str, _is_archived: bool) -> Result<()> {
        bail!("not built yet")
    }

    /// A new session with the same messages, folder and model. Its usage starts at zero.
    pub fn duplicate_session(&self, _id: &str) -> Result<SessionInfo> {
        bail!("not built yet")
    }

    /// Deletes the files of a session for good. Refused while a task runs.
    pub fn delete_session(&self, _id: &str) -> Result<()> {
        bail!("not built yet")
    }

    /// The sessions whose title or messages have this text, the last used first.
    pub fn search_sessions(&self, _text: &str) -> Result<Vec<SearchHit>> {
        bail!("not built yet")
    }

    /// The conversation as Markdown, to paste somewhere else.
    pub fn session_as_markdown(&self, _id: &str) -> Result<String> {
        bail!("not built yet")
    }

    /// All that a command printed, if `output` (the text of `ToolFinished` or of the transcript) was cut
    /// in the middle. `None` if it was not cut, or if the file is gone.
    pub fn full_output(&self, _session_id: &str, _output: &str) -> Result<Option<String>> {
        Ok(None)
    }

    // ---- Tasks ----

    /// Starts a task and returns at once. The events end with `Done`, `Stopped` or `Failed`.
    ///
    /// Must be called inside a tokio runtime.
    pub fn send(&self, session_id: &str, text: &str) -> Result<UnboundedReceiver<Event>> {
        ensure!(!text.trim().is_empty(), "write a message first");
        let task = self.running.start(session_id)?;

        let settings = self.settings()?;
        let mut session = self.sessions.open(session_id)?;
        let api_key = self.keys.get(provider_of(&settings.model)?)?;
        let ai = AiClient::new(&settings, api_key)?;
        let tools = Tools::new(&session.info.folder, &settings)?;
        let text = text.trim().to_owned();

        let (sender, receiver) = unbounded_channel();
        tokio::spawn(async move {
            // Sending only fails when the app no longer listens. The task still completes.
            let on_event = |event| drop(sender.send(event));
            let result = tokio::select! {
                answer = run_task(&ai, &tools, &mut session, &text, &on_event) => answer.map(Some),
                () = task.stop.cancelled() => Ok(None),
            };
            let last_event = match result {
                Ok(Some(text)) => Event::Done { text },
                Ok(None) => save_unfinished(&mut session, Event::Stopped),
                Err(error) => save_unfinished(&mut session, Event::Failed { message: format!("{error:#}") }),
            };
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
        Ok(self.keys.get(provider_of(model)?)?.is_some())
    }

    pub fn delete_api_key(&self, model: &str) -> Result<()> {
        self.keys.delete(provider_of(model)?)
    }
}

/// Leaves a session that was interrupted in a state that can be continued.
fn save_unfinished(session: &mut Session, event: Event) -> Event {
    session.transcript.close_open_calls("[stopped before it finished]");
    match session.save() {
        Ok(()) => event,
        Err(error) => Event::Failed { message: format!("the session could not be saved: {error:#}") },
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
