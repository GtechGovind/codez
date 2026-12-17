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

/// The sessions that were put away, the last used first.
pub fn archived(sessions: &[SessionInfo]) -> Vec<&SessionInfo> {
    sessions.iter().filter(|session| session.is_archived).collect()
}

/// The last part of a path: `F:\AI\Codez` -> `Codez`.
pub fn folder_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
