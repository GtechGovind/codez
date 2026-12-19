//! Groups the sessions by project folder. Archived sessions are apart from them.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use codez_backend::domain::SessionInfo;

#[derive(Debug, PartialEq)]
pub struct FolderGroup<'a> {
    pub path: &'a Path,
    /// The pinned ones first, and then the last used first.
    pub sessions: Vec<&'a SessionInfo>,
    /// The ids of `sessions`, so that finding a parent does not go through the whole list each time.
    ids: HashSet<&'a str>,
}

/// The folder with the last used session first. `sessions` must be sorted that way already.
/// Linear in the number of sessions: the sidebar groups them on each frame of its animations.
pub fn group_by_folder(sessions: &[SessionInfo]) -> Vec<FolderGroup<'_>> {
    let mut groups: Vec<FolderGroup> = Vec::new();
    let mut place_of: HashMap<&Path, usize> = HashMap::new();
    for session in sessions.iter().filter(|session| !session.is_archived) {
        let place = *place_of.entry(&session.folder).or_insert_with(|| {
            groups.push(FolderGroup { path: &session.folder, sessions: Vec::new(), ids: HashSet::new() });
            groups.len() - 1
        });
        groups[place].sessions.push(session);
        groups[place].ids.insert(&session.id);
    }
    for group in &mut groups {
        // This keeps the order of the others.
        group.sessions.sort_by_key(|session| !session.is_pinned);
        group.sessions = with_subchats_after_parents(&group.sessions, &group.ids);
    }
    groups
}

/// Each subchat follows its parent, in the same order, and a subchat of a subchat follows that one.
/// `ids` are those of `sessions`.
fn with_subchats_after_parents<'a>(
    sessions: &[&'a SessionInfo],
    ids: &HashSet<&str>,
) -> Vec<&'a SessionInfo> {
    let mut children: HashMap<&str, Vec<&'a SessionInfo>> = HashMap::new();
    let mut roots = Vec::new();
    for session in sessions {
        match session.parent.as_deref().filter(|parent| ids.contains(parent)) {
            Some(parent) => children.entry(parent).or_default().push(session),
            None => roots.push(*session),
        }
    }
    let mut ordered = Vec::with_capacity(sessions.len());
    let mut stack: Vec<&SessionInfo> = roots.into_iter().rev().collect();
    while let Some(session) = stack.pop() {
        ordered.push(session);
        if let Some(subchats) = children.remove(session.id.as_str()) {
            stack.extend(subchats.into_iter().rev());
        }
    }
    // Parents that point at each other have no way in from the top: they still show, at the end.
    if ordered.len() < sessions.len() {
        let placed: HashSet<&str> = ordered.iter().map(|session| session.id.as_str()).collect();
        ordered.extend(sessions.iter().filter(|session| !placed.contains(session.id.as_str())));
    }
    ordered
}

impl FolderGroup<'_> {
    /// A subchat whose parent is in this group. Its row follows the parent's.
    pub fn is_subchat(&self, session: &SessionInfo) -> bool {
        session.parent.as_deref().is_some_and(|parent| self.ids.contains(parent))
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

/// The sessions that were put away, the last used first. A subchat follows its parent if that is put away
/// too.
pub fn archived(sessions: &[SessionInfo]) -> Vec<&SessionInfo> {
    let archived: Vec<&SessionInfo> = sessions.iter().filter(|session| session.is_archived).collect();
    with_subchats_after_parents(&archived, &archived_ids(&archived))
}

/// The ids of these sessions, to find out which ones are subchats of another one among them.
pub fn archived_ids<'a>(archived: &[&'a SessionInfo]) -> HashSet<&'a str> {
    archived.iter().map(|session| session.id.as_str()).collect()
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
