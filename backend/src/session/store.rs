//! Creates, lists and opens sessions.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};

use super::{Transcript, search::Search};
use crate::{
    domain::{Attached, Message, SearchHit, SessionInfo, Usage, title_of},
    files::{read_json, write_json},
};

/// The folder in a session's folder for the pictures and PDFs that the user sent.
const ATTACHMENTS: &str = "attachments";
/// The file in a session's folder for the plan of a large task.
pub const PLAN: &str = "plan.md";

/// The folder that holds all sessions.
///
/// A running task has its session open and saves it after every turn, while the user can rename or pin the
/// same session. So what the user changes is only changed on disk, by [`SessionStore::edit`], and
/// [`Session::save`] takes it from there. The lock keeps the two apart.
#[derive(Clone)]
pub struct SessionStore {
    folder: PathBuf,
    lock: Lock,
}

/// Held while the files of a session are read and written.
#[derive(Clone, Default)]
struct Lock(Arc<Mutex<()>>);

impl Lock {
    fn hold(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One open session.
pub struct Session {
    pub info: SessionInfo,
    pub transcript: Transcript,
    /// Where this session's files are.
    folder: PathBuf,
    lock: Lock,
}

impl SessionStore {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, lock: Lock::default() }
    }

    /// Starts a session for a project folder.
    pub fn create(&self, project: &Path) -> Result<Session> {
        ensure!(project.is_dir(), "{} is not a folder", project.display());
        fs::create_dir_all(&self.folder).context("could not create the sessions folder")?;

        let now = now_ms();
        let (id, folder) = self.new_folder(now)?;
        fs::create_dir(folder.join("outputs"))?;

        let info = SessionInfo {
            id,
            folder: project.into(),
            title: String::new(),
            model: None,
            last_task: None,
            is_pinned: false,
            is_archived: false,
            parent: None,
            created_at: now,
            updated_at: now,
            usage: Usage::default(),
        };
        let mut session =
            Session { info, transcript: Transcript::new(&folder), folder, lock: self.lock.clone() };
        session.save()?;
        Ok(session)
    }

    /// All sessions, the last used first. A damaged session is left out.
    pub fn list(&self) -> Result<Vec<SessionInfo>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).context("could not read the sessions folder"),
        };
        // A copied session folder has the id of the original inside. It is left out, or deleting it
        // would delete the original.
        let mut sessions: Vec<SessionInfo> = entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let info: SessionInfo = read_json(&info_file(&entry.path())).ok()?;
                (entry.file_name() == info.id.as_str()).then_some(info)
            })
            .collect();
        sessions.sort_by_key(|session| Reverse(session.updated_at));
        Ok(sessions)
    }

    pub fn open(&self, id: &str) -> Result<Session> {
        let folder = self.folder_of(id)?;
        let _lock = self.lock.hold();
        let mut info = read_info(&folder, id)?;
        let transcript = Transcript::open(&folder)?;
        if info.model.is_none() {
            info.model = last_model(transcript.messages());
        }
        Ok(Session { info, transcript, folder, lock: self.lock.clone() })
    }

    /// Changes what belongs to the user: title, model and marks. Also works while a task runs, and does
    /// not count as using the session, so its place in the list stays.
    pub fn edit(&self, id: &str, edit: impl FnOnce(&mut SessionInfo)) -> Result<()> {
        let folder = self.folder_of(id)?;
        let _lock = self.lock.hold();
        let mut info = read_info(&folder, id)?;
        edit(&mut info);
        write_json(&info_file(&folder), &info)
    }

    /// A new session with the same messages, folder and model.
    pub fn duplicate(&self, id: &str) -> Result<Session> {
        let original = self.open(id)?;
        let mut copy = self.create(&original.info.folder)?;
        let copied = copy.fill_from(&original);
        if copied.is_err() {
            // Half a copy is worse than none.
            let _ = fs::remove_dir_all(&copy.folder);
        }
        copied.map(|()| copy)
    }

    /// Deletes the files of a session for good.
    pub fn delete(&self, id: &str) -> Result<()> {
        let folder = self.folder_of(id)?;
        let _lock = self.lock.hold();
        ensure!(info_file(&folder).is_file(), "there is no session {id}");
        fs::remove_dir_all(&folder).with_context(|| format!("could not delete session {id}"))
    }

    /// The sessions that have this text, the last used first. Upper and lower case are the same.
    pub fn search(&self, text: &str) -> Result<Vec<SearchHit>> {
        let Some(search) = Search::new(text) else { return Ok(Vec::new()) };
        let hit = |session: SessionInfo| {
            let messages = Transcript::read(&self.folder_of(&session.id).ok()?).unwrap_or_default();
            let snippet = match search.in_messages(&messages) {
                Some(snippet) => snippet,
                None => search.snippet(&session.title).map(|_| String::new())?,
            };
            Some(SearchHit { session_id: session.id, snippet })
        };
        Ok(self.list()?.into_iter().filter_map(hit).collect())
    }

    /// Where the full outputs of a session's commands are.
    pub fn outputs_folder(&self, id: &str) -> Result<PathBuf> {
        Ok(self.folder_of(id)?.join("outputs"))
    }

    pub fn attachments_folder(&self, id: &str) -> Result<PathBuf> {
        Ok(self.folder_of(id)?.join(ATTACHMENTS))
    }

    /// An id is part of a path. Without a check, `..` would lead out of the sessions folder.
    fn folder_of(&self, id: &str) -> Result<PathBuf> {
        let is_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '-' || sign == '_';
        ensure!(!id.is_empty() && id.chars().all(is_name), "{id:?} is not the id of a session");
        Ok(self.folder.join(id))
    }

    /// The id is the time of creation, or the next free number after it.
    fn new_folder(&self, now: u64) -> Result<(String, PathBuf)> {
        for number in now.. {
            let id = number.to_string();
            let folder = self.folder.join(&id);
            match fs::create_dir(&folder) {
                Ok(()) => return Ok((id, folder)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error).context("could not create the session folder"),
            }
        }
        unreachable!("there is always a next number")
    }
}

impl Session {
    /// A message from the user. A message with only attachments is named after the first one.
    pub fn add_user_message(&mut self, message: Message) {
        if self.info.title.is_empty()
            && let Message::User { text, attached } = &message
        {
            let named = if text.trim().is_empty() { attached.first().map(Attached::label) } else { None };
            self.info.title = title_of(named.as_deref().unwrap_or(text));
        }
        self.transcript.push(message);
    }

    /// Where the pictures and PDFs of the user's messages are.
    pub fn attachments_folder(&self) -> PathBuf {
        self.folder.join(ATTACHMENTS)
    }

    /// Writes everything to disk. If the transcript file was edited, the edit is taken in first. What the
    /// user changed on disk in the meantime is kept.
    pub fn save(&mut self) -> Result<()> {
        let _lock = self.lock.hold();
        self.transcript.sync()?;
        let file = info_file(&self.folder);
        if let Ok(saved) = read_json::<SessionInfo>(&file) {
            if !saved.title.is_empty() {
                self.info.title = saved.title;
            }
            self.info.model = saved.model.or(self.info.model.take());
            self.info.is_pinned = saved.is_pinned;
            self.info.is_archived = saved.is_archived;
        }
        self.info.updated_at = now_ms();
        write_json(&file, &self.info)
    }

    /// The project map of this session. It is made once, so that the start of every request stays the
    /// same and the provider can keep it in its cache.
    pub fn map_file(&self) -> PathBuf {
        self.folder.join("project-map.md")
    }

    /// Where the AI keeps the plan of a large task. Its subchats read it too.
    pub fn plan_file(&self) -> PathBuf {
        self.folder.join(PLAN)
    }

    /// Where the full outputs of the `count` tool calls of this turn go: `outputs/<turn>-<number>.txt`,
    /// numbered from 1. A copied session starts counting its turns again, so a number that is taken is
    /// passed over. Calls that run at the same time never share a file.
    pub fn output_files(&self, count: usize) -> Vec<PathBuf> {
        let turn = self.info.usage.turns;
        let file = |number| self.folder.join("outputs").join(format!("{turn:04}-{number}.txt"));
        (1..).map(file).filter(|file| !file.exists()).take(count).collect()
    }

    fn fill_from(&mut self, original: &Session) -> Result<()> {
        // In front, so that a long title that is cut still shows that it is the copy.
        if !original.info.title.is_empty() {
            self.info.title = format!("Copy of {}", original.info.title);
        }
        self.info.model = original.info.model.clone();
        self.info.last_task = original.info.last_task.clone();
        self.transcript = original.transcript.copy_to(&self.folder);
        for file in fs::read_dir(original.folder.join("outputs"))? {
            let file = file?;
            fs::copy(file.path(), self.folder.join("outputs").join(file.file_name()))?;
        }
        if original.plan_file().exists() {
            fs::copy(original.plan_file(), self.plan_file())?;
        }
        if let Ok(files) = fs::read_dir(original.attachments_folder()) {
            fs::create_dir_all(self.attachments_folder())?;
            for file in files {
                let file = file?;
                fs::copy(file.path(), self.attachments_folder().join(file.file_name()))?;
            }
        }
        self.save()
    }
}

/// The model that wrote the last reply.
fn last_model(messages: &[Message]) -> Option<String> {
    messages.iter().rev().find_map(|message| match message {
        Message::Assistant(reply) if !reply.model.is_empty() => Some(reply.model.clone()),
        _ => None,
    })
}

fn read_info(folder: &Path, id: &str) -> Result<SessionInfo> {
    read_json(&info_file(folder)).with_context(|| format!("could not open session {id}"))
}

fn info_file(session_folder: &Path) -> PathBuf {
    session_folder.join("session.json")
}

fn now_ms() -> u64 {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    since_1970.as_millis() as u64
}
