//! Groups the sessions by project folder.

use std::path::Path;

use codez_backend::domain::SessionInfo;

#[derive(Debug, PartialEq)]
pub struct FolderGroup<'a> {
    pub path: &'a Path,
    /// The last used first.
    pub sessions: Vec<&'a SessionInfo>,
}

/// The folder with the last used session first. `sessions` must be sorted that way already.
pub fn group_by_folder(sessions: &[SessionInfo]) -> Vec<FolderGroup<'_>> {
    let mut groups: Vec<FolderGroup> = Vec::new();
    for session in sessions {
        match groups.iter_mut().find(|group| group.path == session.folder) {
            Some(group) => group.sessions.push(session),
            None => groups.push(FolderGroup { path: &session.folder, sessions: vec![session] }),
        }
    }
    groups
}

/// The last part of a path: `F:\AI\Codez` -> `Codez`.
pub fn folder_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
