//! Groups the sessions by project folder. Archived sessions are apart from them.

use std::path::Path;

use codez_backend::domain::SessionInfo;

#[derive(Debug, PartialEq)]
pub struct FolderGroup<'a> {
    pub path: &'a Path,
    /// The pinned ones first, and then the last used first.
    pub sessions: Vec<&'a SessionInfo>,
}

/// The folder with the last used session first. `sessions` must be sorted that way already.
pub fn group_by_folder(sessions: &[SessionInfo]) -> Vec<FolderGroup<'_>> {
    let mut groups: Vec<FolderGroup> = Vec::new();
    for session in sessions.iter().filter(|session| !session.is_archived) {
        match groups.iter_mut().find(|group| group.path == session.folder) {
            Some(group) => group.sessions.push(session),
            None => groups.push(FolderGroup { path: &session.folder, sessions: vec![session] }),
        }
    }
    for group in &mut groups {
        // This keeps the order of the others.
        group.sessions.sort_by_key(|session| !session.is_pinned);
        // Each subchat follows its parent, in the same order.
        let (subchats, mut sessions): (Vec<&SessionInfo>, Vec<&SessionInfo>) =
            group.sessions.iter().partition(|session| group.is_subchat(session));
        for subchat in subchats.into_iter().rev() {
            let parent = sessions.iter().position(|session| subchat.parent.as_ref() == Some(&session.id));
            sessions.insert(parent.map_or(0, |place| place + 1), subchat);
        }
        group.sessions = sessions;
    }
    groups
}

impl FolderGroup<'_> {
    /// A subchat whose parent is in this group. Its row follows the parent's.
    pub fn is_subchat(&self, session: &SessionInfo) -> bool {
        let parent = session.parent.as_ref();
        parent.is_some_and(|parent| self.sessions.iter().any(|session| &session.id == parent))
    }

    /// How many chats it has, not counting subchats, as the list counts them.
    pub fn chats(&self) -> usize {
        self.sessions.iter().filter(|session| !self.is_subchat(session)).count()
    }
}

/// Every folder, the one with the oldest session first. A new folder does not change the place of the
/// others, so the place gives each folder its colour.
pub fn folders_by_age(sessions: &[SessionInfo]) -> Vec<&Path> {
    let mut by_age: Vec<&SessionInfo> = sessions.iter().collect();
    by_age.sort_by_key(|session| session.created_at);
    let mut folders: Vec<&Path> = Vec::new();
    for session in by_age {
        if !folders.contains(&session.folder.as_path()) {
            folders.push(&session.folder);
        }
    }
    folders
}

/// The sessions that were put away, the last used first.
pub fn archived(sessions: &[SessionInfo]) -> Vec<&SessionInfo> {
    sessions.iter().filter(|session| session.is_archived).collect()
}

/// The title of a session as it shows everywhere. One with no title yet is a new session.
pub fn title_of(title: &str) -> &str {
    match title.is_empty() {
        true => "New session",
        false => title,
    }
}

/// The last part of a path: `F:\AI\Codez` -> `Codez`.
pub fn folder_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
