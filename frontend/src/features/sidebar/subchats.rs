//! Story F20: fold the subchats of a chat. Pure: each step is given the list.

use std::collections::HashSet;

use codez_backend::domain::SessionInfo;
use gpui_kit::Global;

use super::folders::{FolderGroup, group_by_folder};

/// The chats whose subchats are folded, by id. All are open until the user folds them, and only for as
/// long as the app runs. The sidebar keeps it, and the keys that go up and down the list read it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Folded {
    parents: HashSet<String>,
}

impl Global for Folded {}

impl Folded {
    pub fn is_folded(&self, parent: &str) -> bool {
        self.parents.contains(parent)
    }

    /// Folds the subchats of the chat, or opens them again.
    pub fn toggle(&mut self, parent: &str) {
        if !self.parents.remove(parent) {
            self.parents.insert(parent.to_owned());
        }
    }

    /// The open chat shows its subchats, and an open subchat the others of its parent.
    pub fn open_for(&mut self, current: &SessionInfo) {
        self.parents.remove(&current.id);
        if let Some(parent) = &current.parent {
            self.parents.remove(parent);
        }
    }

    /// A subchat of a folded chat. The open chat is never hidden.
    pub fn hides(&self, group: &FolderGroup, session: &SessionInfo, current: Option<&str>) -> bool {
        let is_parent_folded = session.parent.as_deref().is_some_and(|parent| self.is_folded(parent));
        is_parent_folded && group.is_subchat(session) && current != Some(session.id.as_str())
    }
}

/// How many subchats the chat has in the list, so not in the archive.
pub fn subchat_count(parent: &SessionInfo, sessions: &[SessionInfo]) -> usize {
    let is_subchat = |session: &&SessionInfo| {
        session.parent.as_ref() == Some(&parent.id) && !session.is_archived && session.folder == parent.folder
    };
    sessions.iter().filter(is_subchat).count()
}

/// Like `app::next_session`, but it passes the subchats of folded chats by.
pub fn next_shown_session<'a>(
    sessions: &'a [SessionInfo],
    folded: Option<&Folded>,
    current: Option<&str>,
    step: isize,
) -> Option<&'a str> {
    let groups = group_by_folder(sessions);
    let is_shown = |group: &FolderGroup, session: &SessionInfo| {
        folded.is_none_or(|folded| !folded.hides(group, session, current))
    };
    let ids: Vec<&str> = groups
        .iter()
        .flat_map(|group| group.sessions.iter().filter(|session| is_shown(group, session)))
        .map(|session| session.id.as_str())
        .collect();
    let next = match ids.iter().position(|id| Some(*id) == current) {
        Some(place) => place.checked_add_signed(step)?,
        None if step < 0 => ids.len().checked_sub(1)?,
        None => 0,
    };
    ids.get(next).copied()
}

#[cfg(test)]
mod tests {
    use codez_backend::domain::Usage;

    use super::*;

    fn chat(id: &str, parent: Option<&str>, age: u64) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            folder: "A".into(),
            title: id.into(),
            model: None,
            last_task: None,
            is_pinned: false,
            is_archived: false,
            parent: parent.map(Into::into),
            created_at: 1_000 - age,
            updated_at: 1_000 - age,
            usage: Usage::default(),
        }
    }

    /// a, its subchats a1 and a2, and b.
    fn list() -> Vec<SessionInfo> {
        vec![chat("a", None, 0), chat("a1", Some("a"), 1), chat("a2", Some("a"), 2), chat("b", None, 3)]
    }

    fn shown(folded: &Folded, sessions: &[SessionInfo], current: Option<&str>) -> Vec<String> {
        let groups = group_by_folder(sessions);
        let group = &groups[0];
        let sessions = group.sessions.iter().filter(|session| !folded.hides(group, session, current));
        sessions.map(|session| session.id.clone()).collect()
    }

    #[test]
    fn a_click_folds_the_subchats_and_a_second_opens_them() {
        let sessions = list();
        let mut folded = Folded::default();
        assert_eq!(shown(&folded, &sessions, None), ["a", "a1", "a2", "b"], "open at first");
        folded.toggle("a");
        assert!(folded.is_folded("a"));
        assert_eq!(shown(&folded, &sessions, None), ["a", "b"]);
        folded.toggle("a");
        assert_eq!(shown(&folded, &sessions, None), ["a", "a1", "a2", "b"]);
    }

    #[test]
    fn opening_a_chat_or_its_subchat_opens_its_subchats() {
        let sessions = list();
        let mut folded = Folded::default();
        folded.toggle("a");
        folded.open_for(&sessions[0]);
        assert!(!folded.is_folded("a"));
        folded.toggle("a");
        folded.open_for(&sessions[2]);
        assert!(!folded.is_folded("a"), "the parent of an open subchat opens");
        folded.toggle("a");
        folded.open_for(&sessions[3]);
        assert!(folded.is_folded("a"), "another chat leaves it as it is");
    }

    #[test]
    fn the_open_subchat_stays_when_its_parent_folds() {
        let sessions = list();
        let mut folded = Folded::default();
        folded.toggle("a");
        assert_eq!(shown(&folded, &sessions, Some("a1")), ["a", "a1", "b"]);
    }

    #[test]
    fn the_keys_pass_folded_subchats_by() {
        let sessions = list();
        let mut folded = Folded::default();
        assert_eq!(next_shown_session(&sessions, Some(&folded), Some("a"), 1), Some("a1"));
        folded.toggle("a");
        assert_eq!(next_shown_session(&sessions, Some(&folded), Some("a"), 1), Some("b"));
        assert_eq!(next_shown_session(&sessions, Some(&folded), Some("b"), -1), Some("a"));
        assert_eq!(
            next_shown_session(&sessions, Some(&folded), Some("a1"), 1),
            Some("b"),
            "from the open one"
        );
        assert_eq!(next_shown_session(&sessions, None, Some("a"), 1), Some("a1"), "without a sidebar");
    }

    #[test]
    fn the_count_leaves_the_archive_out() {
        let mut sessions = list();
        assert_eq!(subchat_count(&sessions[0], &sessions), 2);
        sessions[2].is_archived = true;
        assert_eq!(subchat_count(&sessions[0], &sessions), 1);
        assert_eq!(subchat_count(&sessions[3], &sessions), 0);
    }
}
