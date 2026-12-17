//! Creates, lists and opens sessions.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};

use super::Transcript;
use crate::{
    domain::{Message, SessionInfo, Usage},
    files::{read_json, write_json},
};

const TITLE_LENGTH: usize = 60;

/// The folder that holds all sessions.
pub struct SessionStore {
    folder: PathBuf,
}

/// One open session.
pub struct Session {
    pub info: SessionInfo,
    pub transcript: Transcript,
    /// Where this session's files are.
    folder: PathBuf,
}

impl SessionStore {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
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
            created_at: now,
            updated_at: now,
            usage: Usage::default(),
        };
        let mut session = Session { info, transcript: Transcript::new(&folder), folder };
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
        let mut sessions: Vec<SessionInfo> =
            entries.filter_map(|entry| read_json(&info_file(&entry.ok()?.path())).ok()).collect();
        sessions.sort_by_key(|session| Reverse(session.updated_at));
        Ok(sessions)
    }

    pub fn open(&self, id: &str) -> Result<Session> {
        let folder = self.folder.join(id);
        let info = read_json(&info_file(&folder)).with_context(|| format!("could not open session {id}"))?;
        let transcript = Transcript::open(&folder)?;
        Ok(Session { info, transcript, folder })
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
    pub fn add_user_message(&mut self, text: &str) {
        if self.info.title.is_empty() {
            let first_line = text.trim().lines().next().unwrap_or_default();
            self.info.title = first_line.chars().take(TITLE_LENGTH).collect();
        }
        self.transcript.push(Message::User { text: text.into() });
    }

    /// Writes everything to disk. If the transcript file was edited, the edit is taken in first.
    pub fn save(&mut self) -> Result<()> {
        self.transcript.sync()?;
        self.info.updated_at = now_ms();
        write_json(&info_file(&self.folder), &self.info)
    }

    /// Where the full output of a tool call goes: `outputs/<turn>-<number>.txt`.
    pub fn output_file(&self, number: usize) -> PathBuf {
        let turn = self.info.usage.turns;
        self.folder.join("outputs").join(format!("{turn:04}-{number}.txt"))
    }
}

fn info_file(session_folder: &Path) -> PathBuf {
    session_folder.join("session.json")
}

fn now_ms() -> u64 {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    since_1970.as_millis() as u64
}
