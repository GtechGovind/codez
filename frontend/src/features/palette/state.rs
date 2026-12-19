//! What the palette offers for the typed text, and which item is selected.

use std::path::{Path, PathBuf};

use codez_backend::domain::{SearchHit, SessionInfo};

use crate::actions::{Shortcut, UserAction, shortcut_of};

/// Every action but the palette itself.
const ACTIONS: [UserAction; 12] = [
    UserAction::NewSession,
    UserAction::SwitchModel,
    UserAction::OpenFolder,
    UserAction::FindInSession,
    UserAction::RenameSession,
    UserAction::ToggleOutputPane,
    UserAction::ToggleSidebar,
    UserAction::EditTranscript,
    UserAction::PreviousSession,
    UserAction::NextSession,
    UserAction::Stop,
    UserAction::OpenSettings,
];
pub const USAGE: &str = "Usage and cost";
/// One letter is in nearly every session.
const LEAST_LETTERS: usize = 2;
/// Nobody reads more. Another word finds the rest.
const MOST_SESSIONS: usize = 20;

#[derive(Clone)]
pub enum Item {
    Action(&'static Shortcut),
    /// Start a session in this folder.
    StartIn(PathBuf),
    /// The Usage page, which has no shortcut.
    ShowUsage,
    OpenSession(Session),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub folder: PathBuf,
    /// The words around the match, if it is in a message.
    pub snippet: String,
}

pub struct PaletteState {
    items: Vec<Item>,
    selected: usize,
    /// What to search the messages of all sessions for.
    search: Option<String>,
}

impl PaletteState {
    /// The first item is selected. Without text, the items are all actions.
    /// The sessions whose title fits come last. Those where a message fits are added later.
    pub fn for_text(text: &str, sessions: &[SessionInfo]) -> Self {
        Self::with_folders(text, sessions, Path::is_dir)
    }

    /// Like [`PaletteState::for_text`], with `is_folder` to ask the disk. The app passes one that never
    /// asks, because a network share or a sleeping disk would freeze the window at each key, and then adds
    /// the folder with [`PaletteState::add_folder`].
    pub fn with_folders(text: &str, sessions: &[SessionInfo], is_folder: impl Fn(&Path) -> bool) -> Self {
        let text = text.trim().trim_matches('"');
        let path = typed_path(text);
        let search = (text.chars().count() >= LEAST_LETTERS && path.is_none()).then(|| text.to_owned());
        let folder = path.filter(|path| is_folder(path)).map(Item::StartIn);
        let sessions = sessions.iter().filter(|session| search.is_some() && has_words(&session.title, text));
        let sessions = sessions.take(MOST_SESSIONS).map(|info| Item::OpenSession(Session::of(info, "")));
        Self {
            items: folder
                .into_iter()
                .chain(actions(text).map(Item::Action))
                .chain(has_words(USAGE, text).then_some(Item::ShowUsage))
                .chain(sessions)
                .collect(),
            selected: 0,
            search,
        }
    }

    /// Offers to start in `folder`, first.
    pub fn add_folder(&mut self, folder: PathBuf) {
        self.items.insert(0, Item::StartIn(folder));
        self.selected = 0;
    }

    /// Adds the sessions the backend found. The selected item stays the same.
    pub fn add_hits(&mut self, hits: &[SearchHit], sessions: &[SessionInfo]) {
        self.search = None;
        let mut room = MOST_SESSIONS - self.sessions().count();
        for hit in hits {
            let Some(info) = sessions.iter().find(|session| session.id == hit.session_id) else { continue };
            let found = Session::of(info, &hit.snippet);
            let shown = self.items.iter_mut().find_map(|item| match item {
                Item::OpenSession(session) if session.id == found.id => Some(session),
                _ => None,
            });
            match shown {
                Some(session) => *session = found,
                None if room > 0 => {
                    self.items.push(Item::OpenSession(found));
                    room -= 1;
                }
                None => {}
            }
        }
    }

    /// The text to call [`Self::add_hits`] for. `None` if it is too short, or if that has been done.
    pub fn search(&self) -> Option<&str> {
        self.search.as_deref()
    }

    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.items.iter().filter_map(|item| match item {
            Item::OpenSession(session) => Some(session),
            _ => None,
        })
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// `None` if nothing fits the typed text.
    pub fn selected_item(&self) -> Option<&Item> {
        self.items.get(self.selected)
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index;
    }

    /// After the last item comes the first one again.
    pub fn select_next(&mut self) {
        self.selected = if self.selected + 1 < self.items.len() { self.selected + 1 } else { 0 };
    }

    pub fn select_previous(&mut self) {
        self.selected = self.selected.checked_sub(1).unwrap_or(self.items.len().saturating_sub(1));
    }
}

impl Session {
    fn of(info: &SessionInfo, snippet: &str) -> Self {
        let (id, title, folder) = (info.id.clone(), info.title.clone(), info.folder.clone());
        Self { id, title, folder, snippet: snippet.into() }
    }
}

/// The actions whose label has every typed word.
fn actions(text: &str) -> impl Iterator<Item = &'static Shortcut> {
    ACTIONS.into_iter().filter_map(shortcut_of).filter(move |shortcut| has_words(shortcut.label, text))
}

fn has_words(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    words.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// A full path, as typed. "Copy as path" in Windows puts quotes around it.
pub fn typed_path(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    // `~/Downloads` is the Downloads folder in the home folder, as in a terminal.
    if let Some(rest) = text.strip_prefix("~/").or_else(|| (text == "~").then_some("")) {
        return std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(|home| Path::new(&home).join(rest));
    }
    let path = Path::new(text);
    path.is_absolute().then(|| path.into())
}
