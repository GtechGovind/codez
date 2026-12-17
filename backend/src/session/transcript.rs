//! The messages of a session, and the file they live in.
//!
//! The file can be edited from outside, by the AI or by the user. [`Transcript::sync`] takes such an
//! edit in. An edit is on trial until the provider accepts it; if it is refused,
//! [`Transcript::restore`] goes back to the version before the edit.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    domain::Message,
    files::{read_json, write},
};

pub struct Transcript {
    file: PathBuf,
    last_good_file: PathBuf,
    messages: Vec<Message>,
    /// The file as we last wrote or read it. If the file differs from this, somebody edited it.
    saved_text: String,
    /// How many messages the file has. Later ones are only in memory.
    saved_count: usize,
    /// Set while an edit is on trial: how many messages there were when it was taken in.
    trial_start: Option<usize>,
}

/// The content of `transcript.json`.
#[derive(Serialize, Deserialize)]
struct Content {
    messages: Vec<Message>,
}

impl Transcript {
    pub fn new(session_folder: &Path) -> Self {
        Self {
            file: session_folder.join("transcript.json"),
            last_good_file: session_folder.join("last_good.json"),
            messages: Vec::new(),
            saved_text: String::new(),
            saved_count: 0,
            trial_start: None,
        }
    }

    /// Opens a saved transcript, including an edit made while it was closed.
    pub fn open(session_folder: &Path) -> Result<Self> {
        let mut transcript = Self::new(session_folder);
        let saved_text = fs::read_to_string(&transcript.last_good_file)
            .with_context(|| format!("could not read {}", transcript.last_good_file.display()))?;
        let content: Content = serde_json::from_str(&saved_text).context("the transcript is damaged")?;
        transcript.saved_count = content.messages.len();
        transcript.messages = content.messages;
        transcript.saved_text = saved_text;
        transcript.take_in_edit()?;
        Ok(transcript)
    }

    /// The saved messages, without an edit that is not taken in yet. Changes nothing on disk.
    pub fn read(session_folder: &Path) -> Result<Vec<Message>> {
        let content: Content = read_json(&Self::new(session_folder).last_good_file)?;
        Ok(content.messages)
    }

    /// The same messages for another session. The AI's reasoning is left out: it is only valid with the
    /// same prompt, and the prompt names the transcript file.
    pub fn copy_to(&self, session_folder: &Path) -> Self {
        let mut copy = Self { messages: self.messages.clone(), ..Self::new(session_folder) };
        copy.drop_reasoning();
        copy
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub fn push(&mut self, message: Message) {
        self.messages.push(message);
    }

    /// Tells the AI something, at the end of the last message if possible.
    pub fn add_note(&mut self, note: &str) {
        match self.messages.last_mut() {
            Some(Message::User { text } | Message::Output { text, .. }) => {
                text.push('\n');
                text.push_str(note);
            }
            _ => self.push(Message::User { text: note.into() }),
        }
    }

    /// Takes in an edit of the file, if there is one, and then writes the file.
    pub fn sync(&mut self) -> Result<()> {
        self.take_in_edit()?;
        let text = to_text(&self.messages)?;
        write(&self.file, &text)?;
        if !self.is_on_trial() {
            write(&self.last_good_file, &text)?;
        }
        self.saved_text = text;
        self.saved_count = self.messages.len();
        Ok(())
    }

    fn take_in_edit(&mut self) -> Result<()> {
        let Ok(text) = fs::read_to_string(&self.file) else {
            return Ok(()); // Not written yet, or deleted: the next write creates it.
        };
        if text == self.saved_text {
            return Ok(());
        }
        let edited = serde_json::from_str::<Content>(&text);
        self.saved_text = text; // Seen now: the same edit must not be taken in twice.
        let edited = match edited {
            Ok(edited) => edited,
            Err(error) => {
                self.add_note(&format!("[codez] Your edit of the transcript was ignored: {error}"));
                return Ok(());
            }
        };

        if !self.is_on_trial() {
            write(&self.last_good_file, &to_text(&self.messages)?)?;
        }
        // Keep what happened since the file was written: usually the turn that made the edit.
        let newer = self.messages.split_off(self.saved_count);
        let before = self.saved_count;
        let after = edited.messages.len();
        self.saved_count = after;
        self.messages = edited.messages;
        self.messages.extend(newer);
        self.drop_reasoning();
        self.add_note(&format!("[codez] Your edited transcript was loaded ({before} -> {after} messages)."));
        self.trial_start = Some(self.messages.len());
        Ok(())
    }

    /// Reasoning is tied to the exact messages before it, so it is not valid after an edit.
    fn drop_reasoning(&mut self) {
        for message in &mut self.messages {
            if let Message::Assistant(message) = message {
                message.reasoning.clear();
            }
        }
    }

    pub fn is_on_trial(&self) -> bool {
        self.trial_start.is_some()
    }

    /// The provider accepted the messages.
    pub fn accept(&mut self) {
        self.trial_start = None;
    }

    /// The provider refused an edit: go back to the version before it, and keep newer messages.
    pub fn restore(&mut self, reason: &str) -> Result<()> {
        let last_good: Content = read_json(&self.last_good_file)?;
        let newer = match self.trial_start.take() {
            Some(start) => self.messages.split_off(start),
            None => Vec::new(),
        };
        self.messages = last_good.messages;
        self.add_note(&format!(
            "[codez] The AI provider refused your edited transcript, so the version before the edit \
             was restored. Reason: {reason}"
        ));
        self.messages.extend(newer);
        Ok(())
    }
}

fn to_text(messages: &[Message]) -> Result<String> {
    #[derive(Serialize)]
    struct Content<'a> {
        messages: &'a [Message],
    }
    Ok(serde_json::to_string_pretty(&Content { messages })?)
}
