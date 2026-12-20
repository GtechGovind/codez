//! The one object the frontend uses.

use std::{
    collections::HashMap,
    env,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use futures::FutureExt;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

use crate::{
    agent::{FAILED, answer_open_calls, run_task},
    attachments::{self, MAX_PICTURES, Opened, attach},
    domain::{
        Attachment, BackgroundProcess, Event, Message, OpenQuestion, Picture, Plan, Prompt, SearchHit,
        SessionDetails, SessionInfo, Settings, TaskEnd, Usage,
    },
    files::{read_json, write_json},
    keys::Keys,
    llm::{AiClient, check_model, key_variable, provider_of, reads_pdf},
    project::Projects,
    questions::{Questions, Reply},
    run::{BeforeRun, Preflight, RUN_FILE, Run, Runs, Workdir},
    session::{Session, SessionStore, to_markdown},
    tools::{
        Pipeline, Tools,
        ask::FALLBACK_AFTER,
        background::Background,
        output::read_full,
        plan::{self, PLAN_FILE},
        team::Team,
    },
};

/// Cheap to clone: the clones share everything.
#[derive(Clone)]
pub struct Backend {
    settings_file: PathBuf,
    /// `<home>/runs`: the worktrees of the runs, out of the user's folder.
    runs_folder: PathBuf,
    sessions: SessionStore,
    projects: Arc<Projects>,
    keys: Keys,
    running: RunningTasks,
    /// The background processes of each session. Dropping them, when the app quits, stops them.
    background: Arc<Mutex<HashMap<String, Arc<Background>>>>,
    /// The questions that wait, of all sessions.
    questions: Questions,
}

impl Backend {
    /// `home` is the folder for settings and sessions. The app uses [`Backend::default_home`].
    pub fn new(home: &Path, keys: Keys) -> Self {
        Self {
            settings_file: home.join("settings.json"),
            runs_folder: home.join("runs"),
            sessions: SessionStore::new(home.join("sessions")),
            projects: Arc::default(),
            keys,
            running: RunningTasks::default(),
            background: Arc::default(),
            questions: Questions::default(),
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
        // A subchat follows its parent's plan, and works in its parent's run.
        let plan_owner = session.info.parent.as_deref().unwrap_or(session_id);
        let runs = self.runs_of(plan_owner)?;
        let helper = session.info.parent.is_some().then(|| session_id.to_owned());
        let workdir = Workdir::fixed(&session.info.folder).in_run(runs.clone(), helper);
        let mut tools = Tools::new(workdir, &settings, project, self.background_of(session_id))?;

        let (sender, receiver) = unbounded_channel();
        tools = tools.with_pipeline(Pipeline {
            session_id: session_id.into(),
            plan_file: self.plan_file(plan_owner)?,
            is_subchat: session.info.parent.is_some(),
            questions: self.questions.clone(),
            events: sender.clone(),
            fallback_after: FALLBACK_AFTER,
            runs,
            folder: session.info.folder.clone(),
        });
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

    // ---- The plan and the questions (pipeline phase 1) ----

    /// The plan of the session, if its agent made one.
    pub fn plan(&self, session_id: &str) -> Result<Option<Plan>> {
        plan::read(&self.plan_file(session_id)?)
    }

    /// The user approves `version` of the session's plan: files may change now. True if a task waited for this
    /// answer and goes on; false if none waits, and the app then sends "Approved plan vN." as a message.
    /// Refused if the plan has a newer version: the user has not seen it.
    pub fn approve_plan(&self, session_id: &str, version: u32) -> Result<bool> {
        self.approve_plan_with(session_id, version, BeforeRun::Nothing)
    }

    /// Whether a run can start in the session's folder: a git repository, and changes not committed yet.
    pub fn run_preflight(&self, session_id: &str) -> Result<Preflight> {
        let info = self.sessions.open(session_id)?.info;
        Runs::preflight(&info.folder)
    }

    /// The run of the session, once the user approved its plan.
    pub fn run(&self, session_id: &str) -> Result<Option<Run>> {
        self.runs_of(session_id)?.load()
    }

    /// Approves the plan, and starts its run on a branch of its own, after `before` if the user chose it on
    /// the card. Without git, and with [`BeforeRun::NoRun`], the agents work in the user's folder.
    pub fn approve_plan_with(&self, session_id: &str, version: u32, before: BeforeRun) -> Result<bool> {
        let runs = self.runs_of(session_id)?;
        let folder = self.sessions.open(session_id)?.info.folder;
        match before {
            BeforeRun::Nothing | BeforeRun::NoRun => {}
            BeforeRun::CommitChanges => {
                runs.commit_user_changes(&folder, "Work in progress, before a Codez run")?;
            }
            BeforeRun::InitGit => runs.init_repo(&folder)?,
        }
        if before != BeforeRun::NoRun && Runs::preflight(&folder)? != Preflight::NotGit {
            runs.start(&folder)?;
        }
        plan::approve(&self.plan_file(session_id)?, version)?;
        // The waiting `plan submit` tells the app that the plan changed.
        Ok(self.questions.approve_plan(session_id))
    }

    /// Answers the question `question_id` (the id of its `ask` call) of the session or one of its subchats. True
    /// if an agent waited for it and goes on; false if none waits, and the app then sends the answer as a
    /// message. An answer to a plan that waits is a change request.
    pub fn answer_question(&self, session_id: &str, question_id: &str, answer: &str) -> Result<bool> {
        let answer = answer.trim();
        ensure!(!answer.is_empty(), "write an answer first");
        let sessions = self.with_subchats(session_id);
        Ok(self.questions.answer(&sessions, question_id, Reply::Text(answer.into())))
    }

    /// The questions that wait, of the session and of its subchats, oldest first. Not the plans that wait for
    /// approval: [`Backend::plan`] shows those.
    pub fn open_questions(&self, session_id: &str) -> Vec<OpenQuestion> {
        self.questions.of(&self.with_subchats(session_id))
    }

    /// The questions of all sessions.
    pub(crate) fn questions(&self) -> &Questions {
        &self.questions
    }

    /// The session's id and those of its subchats.
    fn with_subchats(&self, session_id: &str) -> Vec<String> {
        let subchats = self.subchats_of(session_id).unwrap_or_default();
        subchats.into_iter().map(|info| info.id).chain([session_id.to_owned()]).collect()
    }

    /// The run of a session: `run.json` next to its plan, and its worktrees in `<home>/runs/<session>`.
    pub(crate) fn runs_of(&self, session_id: &str) -> Result<Runs> {
        let file = self.sessions.attachments_folder(session_id)?.with_file_name(RUN_FILE);
        Ok(Runs::new(file, self.runs_folder.join(session_id)))
    }

    /// Where the plan of a session is kept.
    fn plan_file(&self, session_id: &str) -> Result<PathBuf> {
        Ok(self.sessions.attachments_folder(session_id)?.with_file_name(PLAN_FILE))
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
        self.keys.set(provider_of(model)?, key.trim())
    }

    pub fn has_api_key(&self, model: &str) -> Result<bool> {
        self.keys.has(provider_of(model)?)
    }

    /// The saved key of the model's provider, or `None` to use the provider's variable. If the credential
    /// store cannot be read, such as when the user denied the access, that error is given unless the
    /// variable is set: the key may well be saved, so "no API key" would mislead.
    fn api_key(&self, model: &str) -> Result<Option<String>> {
        let error = match self.keys.get(provider_of(model)?) {
            Ok(key) => return Ok(key),
            Err(error) => error,
        };
        match key_variable(model) {
            Some(variable) if std::env::var_os(variable).is_none() => Err(error.context(format!(
                "the saved API key could not be read. Allow Codez to read it, or set {variable}"
            ))),
            _ => Ok(None),
        }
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
        // Unknown if a turn of this task had no price.
        cost_usd: after
            .cost_usd
            .zip(before.cost_usd)
            .filter(|_| after.unpriced_turns == before.unpriced_turns)
            .map(|(after, before)| after - before),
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;
    use crate::{domain::ToolCall, tools::bash::Control};

    /// The tools of a session's task, as [`Backend::start`] makes them, with `plan_first` on.
    fn tools_of(backend: &Backend, info: &SessionInfo) -> (Arc<Tools>, UnboundedReceiver<Event>) {
        let project = backend.projects.get(&info.folder);
        let tools = Tools::new(&info.folder, &Settings::default(), project, Arc::default()).unwrap();
        let (events, receiver) = unbounded_channel();
        let owner = info.parent.as_deref().unwrap_or(&info.id);
        let tools = tools.with_pipeline(Pipeline {
            session_id: info.id.clone(),
            plan_file: backend.plan_file(owner).unwrap(),
            is_subchat: info.parent.is_some(),
            questions: backend.questions.clone(),
            events,
            fallback_after: FALLBACK_AFTER,
            runs: backend.runs_of(owner).unwrap(),
            folder: info.folder.clone(),
        });
        (Arc::new(tools), receiver)
    }

    async fn run(tools: &Tools, id: &str, tool: &str, input: Value) -> String {
        let call = ToolCall { id: id.into(), tool: tool.into(), input, signatures: Vec::new() };
        let output = tempfile::NamedTempFile::new().unwrap();
        let stop = CancellationToken::new();
        let control = Control { on_output: &|_| {}, stop: &stop };
        tools.run(&call, output.path(), &control).await
    }

    fn bash(command: &str) -> Value {
        json!({ "command": command })
    }

    const REFUSED: &str = "[codez] This command may change files";

    #[tokio::test]
    async fn files_change_only_after_the_plan_is_approved() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), Keys::new("codez-test-plan-first"));
        let lead = backend.create_session(project.path()).unwrap();
        let subchat = backend.create_subchat(&lead.id, project.path(), "SDE", "m").unwrap();
        let (tools, mut events) = tools_of(&backend, &lead);
        let (sub_tools, _sub_events) = tools_of(&backend, &subchat);
        let names: Vec<&str> = tools.specs().iter().map(|spec| spec.name).collect();
        assert!(names.contains(&"plan") && names.contains(&"ask"), "{names:?}");
        let names: Vec<&str> = sub_tools.specs().iter().map(|spec| spec.name).collect();
        assert!(!names.contains(&"plan") && names.contains(&"ask"), "{names:?}");

        // Before a plan: writes are refused, reading and building run.
        let refused = run(&tools, "1", "bash", bash("echo hi > a.txt")).await;
        assert!(refused.starts_with(REFUSED) && refused.contains("Submit a plan"), "{refused}");
        assert!(!project.path().join("a.txt").exists());
        let refused = run(&sub_tools, "2", "bash", bash("echo hi > a.txt")).await;
        assert!(refused.starts_with(REFUSED) && refused.contains("your lead"), "{refused}");
        assert!(!run(&tools, "3", "bash", bash("ls")).await.contains(REFUSED));
        assert!(!run(&tools, "4", "bash", bash("cargo check --offline")).await.contains(REFUSED));
        assert!(run(&tools, "5", "bash", bash("cargo check && touch b")).await.starts_with(REFUSED));
        assert!(!backend.approve_plan(&lead.id, 1).is_ok_and(|waited| waited), "there is no plan");

        // Submit, then approve.
        let submit = json!({"action": "submit", "size": "normal", "sees": ["a.txt says hi"], "tasks": [
            {"id": "T1", "title": "write a.txt", "files": ["a.txt"], "check": "you_check"}]});
        let submitting = {
            let tools = tools.clone();
            tokio::spawn(async move { run(&tools, "submit-1", "plan", submit).await })
        };
        let Some(Event::PlanUpdated { plan }) = events.recv().await else { panic!("no plan event") };
        assert_eq!((plan.version, plan.approved), (1, None));
        assert_eq!(backend.plan(&lead.id).unwrap().unwrap().version, 1);
        assert!(run(&tools, "6", "bash", bash("echo hi > a.txt")).await.starts_with(REFUSED));
        assert!(backend.open_questions(&lead.id).is_empty(), "a plan is not a question card");
        assert!(backend.approve_plan(&lead.id, 2).is_err(), "the user has not seen version 2");
        assert!(backend.approve_plan(&lead.id, 1).unwrap());
        let text = submitting.await.unwrap();
        assert!(text.starts_with("Approved. Start now: plan v1 may change files. Ready: T1."), "{text}");
        assert!(matches!(events.recv().await, Some(Event::PlanUpdated { plan }) if plan.allows_changes()));
        assert!(!backend.approve_plan(&lead.id, 1).unwrap(), "no task waits now");

        // Now both the lead and its subchat may write.
        assert!(run(&tools, "7", "bash", bash("echo hi > a.txt")).await.ends_with("s]"));
        assert!(!run(&sub_tools, "8", "bash", bash("echo hi > b.txt")).await.contains(REFUSED));
        assert!(project.path().join("a.txt").exists() && project.path().join("b.txt").exists());
    }

    #[tokio::test]
    async fn a_question_of_a_subchat_is_answered_through_its_lead() {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), Keys::new("codez-test-questions"));
        let lead = backend.create_session(home.path()).unwrap();
        let other = backend.create_session(home.path()).unwrap();
        let subchat = backend.create_subchat(&lead.id, home.path(), "SDE", "m").unwrap();
        let (sub_tools, _events) = tools_of(&backend, &subchat);
        let asking = {
            let tools = sub_tools.clone();
            let input = json!({"question": "Which file?", "options": [{"label": "a.rs"}], "suggested": 0});
            tokio::spawn(async move { run(&tools, "q1", "ask", input).await })
        };
        while backend.open_questions(&lead.id).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let open = backend.open_questions(&lead.id);
        assert_eq!((open[0].id.as_str(), open[0].session_id.as_str()), ("q1", subchat.id.as_str()));
        assert!(!backend.answer_question(&other.id, "q1", "b.rs").unwrap(), "not a question of that session");
        assert!(backend.answer_question(&lead.id, "q1", "a.rs").unwrap());
        assert!(asking.await.unwrap().starts_with("Answer: a.rs\n[exit 0"));
        assert!(!backend.answer_question(&lead.id, "q1", "a.rs").unwrap(), "answered already");
    }
}
