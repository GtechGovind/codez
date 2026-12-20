//! The one object the frontend uses.

use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use futures::FutureExt;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

use crate::{
    agent::{FAILED, answer_open_calls, run_task},
    attachments::{self, MAX_PICTURES, Opened, attach},
    domain::{
        Attachment, BackgroundProcess, Balance, CustomProvider, Event, Message, ModelInfo, ModelList,
        Picture, Prompt, Question, SearchHit, SessionDetails, SessionInfo, Settings, TaskEnd, Usage,
    },
    files::{read_json, write_json},
    keys::Keys,
    llm::{self, AiClient, check_model, full_name, key_variable, provider_of, reads_pdf},
    project::Projects,
    session::{Session, SessionStore, to_markdown},
    tools::{Tools, background::Background, output::read_full, team::Team},
};

/// Cheap to clone: the clones share everything.
#[derive(Clone)]
pub struct Backend {
    settings_file: PathBuf,
    /// The models of each provider, as they were last loaded.
    models_file: PathBuf,
    /// Held while `models_file` is changed.
    changing_models: Arc<Mutex<()>>,
    sessions: SessionStore,
    projects: Arc<Projects>,
    keys: Keys,
    running: RunningTasks,
    /// The background processes of each session. Dropping them, when the app quits, stops them.
    background: Arc<Mutex<HashMap<String, Arc<Background>>>>,
}

impl Backend {
    /// `home` is the folder for settings and sessions. The app uses [`Backend::default_home`].
    pub fn new(home: &Path, keys: Keys) -> Self {
        Self {
            settings_file: home.join("settings.json"),
            models_file: home.join("models.json"),
            changing_models: Arc::default(),
            sessions: SessionStore::new(home.join("sessions")),
            projects: Arc::default(),
            keys,
            running: RunningTasks::default(),
            background: Arc::default(),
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

    /// A new session with the same messages, folder, model and last result, and `Copy of ` before its title.
    /// Its usage starts at zero, so that no cost is counted twice.
    pub fn duplicate_session(&self, id: &str) -> Result<SessionInfo> {
        Ok(self.sessions.duplicate(id)?.info)
    }

    /// Deletes the files of a session and of its subchats for good. Refused while a task of one of them runs.
    pub fn delete_session(&self, id: &str) -> Result<()> {
        let subchats = self.subchats_of(id)?;
        let ids: Vec<&str> = subchats.iter().map(|info| info.id.as_str()).chain([id]).collect();
        // Held until the files are gone, so that no task can start meanwhile.
        let tasks = ids.iter().map(|id| self.running.start(id)).collect::<Result<Vec<_>>>();
        let _held = tasks.context("stop the task first")?;
        for id in &ids {
            if let Some(background) = self.lock_background().remove(*id) {
                background.stop_all();
            }
        }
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

    /// Starts a task and returns at once. The events end with `Done`, `Stopped` or `Failed`. Refused while
    /// a task of the session runs: use [`Backend::add_to_task`] then.
    ///
    /// Must be called inside a tokio runtime.
    pub fn send(&self, session_id: &str, prompt: impl Into<Prompt>) -> Result<UnboundedReceiver<Event>> {
        let prompt = prompt.into();
        ensure!(!prompt.is_empty(), "write a message first");
        self.start(session_id, Some(prompt))
    }

    /// Runs the last task again after it failed or was stopped, without a new message: the AI goes on from the
    /// transcript as it is, which ends with the user's message or with what was done for it.
    /// Refused when the transcript ends with the AI's final answer: there is nothing to go on with, and some
    /// providers refuse a conversation that ends with their own reply.
    pub fn retry(&self, session_id: &str) -> Result<UnboundedReceiver<Event>> {
        let session = self.sessions.open(session_id)?;
        let messages = session.transcript.messages();
        ensure!(!messages.is_empty(), "write a message first");
        ensure!(Question::open_in(messages).is_none(), "answer the question to go on");
        ensure!(!ends_with_answer(messages), "the AI has already answered: write a message to go on");
        self.start(session_id, None)
    }

    fn start(&self, session_id: &str, prompt: Option<Prompt>) -> Result<UnboundedReceiver<Event>> {
        let task = self.running.start(session_id)?;

        let mut session = self.sessions.open(session_id)?;
        let settings = self.settings_of(&session.info)?;
        // A wrong endpoint written by hand is refused here, so that nothing goes to the provider's address.
        settings.check()?;
        let api_key = self.api_key(&settings.model)?;
        let ai = AiClient::new(&settings, api_key)?.with_attachments(session.attachments_folder());
        let message = match &prompt {
            Some(prompt) => Some(user_message(
                prompt,
                &session.info.folder,
                &session.attachments_folder(),
                reads_pdf(&settings.model),
            )?),
            None => None,
        };
        let project = self.projects.get(&session.info.folder);
        let mut tools = Tools::new(&session.info.folder, &settings, project, self.background_of(session_id))?;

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
            if let Some(message) = message {
                session.add_user_message(message);
            }
            let mut task = task;
            loop {
                session.info.last_task = None;
                let waiting = || task.take_waiting();
                // A bug that panics must still end the task with `Failed`, or the app waits for it forever.
                let work =
                    AssertUnwindSafe(run_task(&ai, &tools, &mut session, &waiting, &task.stop, &on_event));
                let result = work.catch_unwind().await.unwrap_or_else(|panic| {
                    let message = panic
                        .downcast_ref::<&str>()
                        .map(|text| text.to_string())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_default();
                    Err(anyhow!("Codez hit an internal error: {message}"))
                });
                if result.is_err() {
                    answer_open_calls(&mut session, FAILED);
                }
                let last_event = finish(&mut session, &before, started.elapsed(), result);
                if !matches!(last_event, Event::Done { .. }) {
                    // The last turn did not report its time. Messages that still wait are dropped: the app
                    // gives them back to the user.
                    on_event(Event::UsageUpdated { usage: session.info.usage.clone() });
                    drop(task);
                    on_event(last_event);
                    return;
                }
                // End the task first, so that the app can send again as soon as it sees the last event. A
                // message that came after the final answer goes on with the same task.
                match task.close() {
                    Ok(()) => return on_event(last_event),
                    Err(still_open) => task = still_open,
                }
            }
        });
        Ok(receiver)
    }

    /// Adds a message to the running task of the session. The AI reads it at its next step, and
    /// `Event::MessagesRead` then names the returned id. Refused if no task runs, also when the task has
    /// just given its final answer: send it as a new task then.
    pub fn add_to_task(&self, session_id: &str, prompt: impl Into<Prompt>) -> Result<u64> {
        let prompt = prompt.into();
        ensure!(!prompt.is_empty(), "write a message first");
        ensure!(self.running.is_running(session_id), "{NOT_RUNNING}");
        let session = self.sessions.open(session_id)?;
        let model = self.settings_of(&session.info)?.model;
        let message =
            user_message(&prompt, &session.info.folder, &session.attachments_folder(), reads_pdf(&model))?;
        self.running.add(session_id, message)
    }

    /// Takes back a message that waits for the AI. False if the AI has read it, or the task has ended.
    pub fn take_back(&self, session_id: &str, id: u64) -> bool {
        self.running.take_back(session_id, id)
    }

    /// True while a task of the session runs.
    pub fn is_working(&self, session_id: &str) -> bool {
        self.running.is_running(session_id)
    }

    /// Stops the running task, and the background processes of the session.
    pub fn stop(&self, session_id: &str) {
        self.running.stop(session_id);
        if let Some(background) = self.lock_background().get(session_id) {
            background.stop_all();
        }
    }

    // ---- Attachments ----

    /// Checks a picture from the clipboard and makes it small enough to send.
    pub fn read_picture(&self, bytes: &[u8]) -> Result<Picture> {
        attachments::picture(bytes)
    }

    /// Checks a dropped or picked file or folder.
    pub fn open_attachment(&self, path: &Path) -> Result<Opened> {
        attachments::open(path)
    }

    /// Fetches a web page as text, to add it to a message.
    pub async fn fetch_page(&self, url: &str) -> Result<Attachment> {
        attachments::fetch_page(url).await
    }

    /// The files and folders of a project for `@`. Reads the whole folder, so not on the UI thread.
    pub fn project_files(&self, folder: &Path) -> Vec<String> {
        attachments::project_files(folder)
    }

    /// Where the pictures and PDFs of a session's messages are.
    pub fn attachments_folder(&self, session_id: &str) -> Result<PathBuf> {
        self.sessions.attachments_folder(session_id)
    }

    // ---- Background processes ----

    /// The processes that the agent started in the background in this session, also those that ended, the
    /// first first. Cheap enough to call every second.
    pub fn background_processes(&self, session_id: &str) -> Vec<BackgroundProcess> {
        let background = self.lock_background().get(session_id).cloned();
        background.map(|background| background.list()).unwrap_or_default()
    }

    /// Stops one background process. Does nothing if it is not running.
    pub fn stop_background_process(&self, session_id: &str, id: usize) -> Result<()> {
        let background = self.lock_background().get(session_id).cloned();
        background.context("this session has no background processes")?.stop(id)
    }

    fn background_of(&self, session_id: &str) -> Arc<Background> {
        self.lock_background().entry(session_id.into()).or_default().clone()
    }

    fn lock_background(&self) -> MutexGuard<'_, HashMap<String, Arc<Background>>> {
        self.background.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---- Settings and keys ----

    pub fn settings(&self) -> Result<Settings> {
        match self.settings_file.exists() {
            // A value changed by hand that the app would refuse gets its default.
            true => read_json(&self.settings_file).map(Settings::or_defaults),
            false => Ok(Settings::default()),
        }
    }

    /// The settings with the session's own model.
    fn settings_of(&self, session: &SessionInfo) -> Result<Settings> {
        let mut settings = self.settings()?;
        if let Some(model) = &session.model {
            settings.model = model.clone();
        }
        Ok(settings)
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
        self.keys.set(&provider_of(model)?, key.trim())
    }

    pub fn has_api_key(&self, model: &str) -> Result<bool> {
        self.keys.has(&provider_of(model)?)
    }

    /// The saved key of the model's provider, or `None` to use the provider's variable. If the credential
    /// store cannot be read, such as when the user denied the access, that error is given unless the
    /// variable is set: the key may well be saved, so "no API key" would mislead.
    fn api_key(&self, model: &str) -> Result<Option<String>> {
        let error = match self.keys.get(&provider_of(model)?) {
            Ok(key) => return Ok(key),
            Err(error) => error,
        };
        match key_variable(model) {
            Some(variable) if std::env::var_os(variable).is_none() => Err(error.context(format!(
                "the saved API key could not be read. Allow Codez to read it, or set {variable}"
            ))),
            None if CustomProvider::is_custom(&provider_of(model)?) => Err(error),
            _ => Ok(None),
        }
    }

    pub fn delete_api_key(&self, model: &str) -> Result<()> {
        self.keys.delete(&provider_of(model)?)
    }

    // ---- Providers and their models ----

    /// The models of each provider, by its id, as they were last loaded. Empty if none were, also when the
    /// file is damaged: they can be loaded again.
    pub fn models(&self) -> HashMap<String, ModelList> {
        read_json(&self.models_file).unwrap_or_default()
    }

    /// Asks a provider for its models, and keeps them for [`Backend::models`].
    pub async fn load_models(&self, provider: &str) -> Result<ModelList> {
        let settings = self.settings()?;
        let url = match settings.custom_provider(provider) {
            Some(custom) => custom.models_url.clone(),
            None => {
                // The key is for the user's own address then, and must not go to the provider's.
                ensure!(settings.endpoint.is_none(), "models cannot be loaded while a custom address is set");
                llm::models_url(provider).context("this provider has no list of models")?.into()
            }
        };
        let models = llm::list_models(provider, &url, self.key_of(provider)?.as_deref()).await?;
        self.keep_models(provider, models)
    }

    /// The models at the endpoint of a custom provider that is not saved yet. Without a `key`, the one that
    /// was saved for it before is used.
    pub async fn find_models(&self, provider: &CustomProvider, key: Option<&str>) -> Result<Vec<ModelInfo>> {
        provider.check()?;
        let key = match key.map(str::trim).filter(|key| !key.is_empty()) {
            Some(key) => Some(key.to_owned()),
            None => self.key_of(&provider.id)?,
        };
        llm::list_models(&provider.id, &provider.models_url, key.as_deref()).await
    }

    /// Adds a custom provider, or changes the one with its id. `found` are the models that it offers, if
    /// they were loaded. Without a `key`, the saved one stays.
    pub fn save_provider(
        &self,
        provider: CustomProvider,
        key: Option<&str>,
        found: Option<Vec<ModelInfo>>,
    ) -> Result<()> {
        provider.check()?;
        if let Some(key) = key.map(str::trim).filter(|key| !key.is_empty()) {
            self.keys.set(&provider.id, key)?;
        }
        if let Some(found) = found {
            self.keep_models(&provider.id, found)?;
        }
        let mut settings = self.settings()?;
        match settings.custom_providers.iter_mut().find(|saved| saved.id == provider.id) {
            Some(saved) => *saved = provider,
            None => settings.custom_providers.push(provider),
        }
        self.save_settings(&settings)
    }

    /// Removes a custom provider with its key. A session that uses it says so at its next message.
    pub fn remove_provider(&self, id: &str) -> Result<()> {
        let mut settings = self.settings()?;
        settings.custom_providers.retain(|provider| provider.id != id);
        if provider_of(&settings.model).is_ok_and(|provider| provider == id) {
            settings.model = Settings::default().model;
        }
        self.save_settings(&settings)?;
        self.keys.delete(id)
    }

    /// What is left to use at a provider. `None` if it does not tell.
    pub async fn balance(&self, provider: &str) -> Result<Option<Balance>> {
        if self.settings()?.endpoint.is_some() {
            return Ok(None);
        }
        match self.key_of(provider)? {
            Some(key) => llm::balance(provider, &key).await,
            None => Ok(None),
        }
    }

    fn keep_models(&self, provider: &str, models: Vec<ModelInfo>) -> Result<ModelList> {
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let list = ModelList { models, loaded_at: since_1970.as_secs() };
        let _held = self.changing_models.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = self.models();
        all.insert(provider.into(), list.clone());
        if let Some(home) = self.models_file.parent() {
            std::fs::create_dir_all(home)?;
        }
        write_json(&self.models_file, &all)?;
        Ok(list)
    }

    /// The saved key of a provider, or the one in its variable.
    fn key_of(&self, provider: &str) -> Result<Option<String>> {
        let model = full_name(provider, "any");
        if let Some(key) = self.api_key(&model)? {
            return Ok(Some(key));
        }
        let from_variable = key_variable(&model).and_then(env::var_os).map(OsString::into_string);
        Ok(from_variable.and_then(Result::ok).filter(|key| !key.trim().is_empty()))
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
    let asks = Question::open_in(session.transcript.messages()).is_some();
    let (event, end) = match result {
        Ok(Some(text)) => (Event::Done { text }, done(before, &session.info.usage, asks)),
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
fn done(before: &Usage, after: &Usage, asks: bool) -> TaskEnd {
    let tokens = |usage: &Usage| usage.input_tokens + usage.output_tokens;
    TaskEnd::Done {
        seconds: after.seconds - before.seconds,
        commands: (after.commands - before.commands) as usize,
        tokens: tokens(after) - tokens(before),
        reported_cost_usd: after
            .reported_cost_usd
            .map(|after| after - before.reported_cost_usd.unwrap_or(0.0))
            .filter(|cost| *cost > 0.0),
        asks,
    }
}

/// Why a message could not be added to a task.
const NOT_RUNNING: &str = "no task is running in this session";

/// True if the last message is the AI's final answer, with no tool call to go on with.
fn ends_with_answer(messages: &[Message]) -> bool {
    matches!(messages.last(), Some(Message::Assistant(message)) if message.tool_calls.is_empty())
}

/// Turns what the user sends into a message of the transcript.
fn user_message(prompt: &Prompt, folder: &Path, store: &Path, reads_pdf: bool) -> Result<Message> {
    let pictures =
        prompt.attachments.iter().filter(|attachment| matches!(attachment, Attachment::Picture(_))).count();
    ensure!(pictures <= MAX_PICTURES, "at most {MAX_PICTURES} pictures fit in one message");
    let attached = prompt.attachments.iter().map(|attachment| attach(attachment, folder, store, reads_pdf));
    Ok(Message::User { text: prompt.text.trim().to_owned(), attached: attached.collect::<Result<_>>()? })
}

/// The sessions that have a task running now, with the messages that wait for it.
#[derive(Clone, Default)]
struct RunningTasks {
    tasks: Arc<Mutex<HashMap<String, Running>>>,
    next_id: Arc<AtomicU64>,
}

struct Running {
    stop: CancellationToken,
    waiting: Vec<(u64, Message)>,
}

/// A running task. Dropping it marks the session as free, and drops the messages that still wait.
struct RunningTask {
    session_id: String,
    stop: CancellationToken,
    tasks: RunningTasks,
    is_closed: bool,
}

impl RunningTasks {
    fn start(&self, session_id: &str) -> Result<RunningTask> {
        let mut tasks = self.lock();
        if tasks.contains_key(session_id) {
            bail!("this session is already working on a task");
        }
        let stop = CancellationToken::new();
        tasks.insert(session_id.into(), Running { stop: stop.clone(), waiting: Vec::new() });
        Ok(RunningTask { session_id: session_id.into(), stop, tasks: self.clone(), is_closed: false })
    }

    fn stop(&self, session_id: &str) {
        if let Some(running) = self.lock().get(session_id) {
            running.stop.cancel();
        }
    }

    fn is_running(&self, session_id: &str) -> bool {
        self.lock().contains_key(session_id)
    }

    fn add(&self, session_id: &str, message: Message) -> Result<u64> {
        let mut tasks = self.lock();
        let running = tasks.get_mut(session_id).filter(|running| !running.stop.is_cancelled());
        let running = running.context(NOT_RUNNING)?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        running.waiting.push((id, message));
        Ok(id)
    }

    fn take_back(&self, session_id: &str, id: u64) -> bool {
        let mut tasks = self.lock();
        let Some(running) = tasks.get_mut(session_id) else { return false };
        let before = running.waiting.len();
        running.waiting.retain(|(waiting, _)| *waiting != id);
        running.waiting.len() < before
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Running>> {
        self.tasks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RunningTask {
    /// The messages that wait, in the order they were sent. They are no longer waiting after this.
    fn take_waiting(&self) -> Vec<(u64, Message)> {
        let mut tasks = self.tasks.lock();
        tasks
            .get_mut(&self.session_id)
            .map(|running| std::mem::take(&mut running.waiting))
            .unwrap_or_default()
    }

    /// Marks the session as free, unless a message waits: then the task goes on.
    fn close(mut self) -> Result<(), Self> {
        let mut tasks = self.tasks.lock();
        if tasks.get(&self.session_id).is_some_and(|running| !running.waiting.is_empty()) {
            drop(tasks);
            return Err(self);
        }
        tasks.remove(&self.session_id);
        drop(tasks);
        self.is_closed = true;
        Ok(())
    }
}

impl Drop for RunningTask {
    fn drop(&mut self) {
        if !self.is_closed {
            self.tasks.lock().remove(&self.session_id);
        }
    }
}
