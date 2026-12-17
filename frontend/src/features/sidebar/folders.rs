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
    }
    groups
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

/// The last part of a path: `F:\AI\Codez` -> `Codez`.
pub fn folder_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
