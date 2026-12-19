//! Several chats picked at once, to archive or delete them together. Pure: each step is given the list.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use codez_backend::domain::SessionInfo;

use super::folders::{archived, group_by_folder};

/// The chats picked in one list: the folders, or the Archived list.
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    /// Picked by the user, in the order picked.
    picked: Vec<String>,
    /// The same ids, so that each row of the sidebar finds out at once whether it is picked.
    is_picked: HashSet<String>,
    /// The last chat clicked: Shift-click reaches from it, and ⌘A takes its folder.
    anchor: Option<String>,
    /// Picked in the Archived list. A chat of the other list starts a new selection.
    pub in_archive: bool,
}

/// How a row shows while chats are picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    No,
    Picked,
    /// A subchat whose parent is picked: it goes with it.
    Carried,
}

/// A chat that cannot be picked: it, or one of its subchats, is working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Working;

impl Selection {
    /// Nothing picked yet.
    pub fn new(in_archive: bool) -> Self {
        Self { picked: Vec::new(), is_picked: HashSet::new(), anchor: None, in_archive }
    }

    /// Adds the chat, or takes it out again. A subchat that comes with its parent stays.
    pub fn toggle(
        &mut self,
        id: &str,
        sessions: &[SessionInfo],
        is_working: impl Fn(&str) -> bool,
    ) -> Result<(), Working> {
        if let Some(place) = self.picked.iter().position(|picked| picked == id) {
            self.picked.remove(place);
            self.is_picked.remove(id);
            self.anchor = Some(id.into());
            return Ok(());
        }
        if self.mark_of(id, sessions) == Mark::Carried {
            return Ok(());
        }
        if is_busy(id, sessions, &is_working) {
            return Err(Working);
        }
        self.pick(id, sessions);
        self.anchor = Some(id.into());
        Ok(())
    }

    /// Picks every chat from the last clicked one to this one, in the order of the list. Without a last
    /// one, only this one. Returns how many working chats were left out.
    pub fn extend_to(
        &mut self,
        id: &str,
        sessions: &[SessionInfo],
        is_working: impl Fn(&str) -> bool,
    ) -> usize {
        let order = shown_order(sessions, self.in_archive);
        let place_of = |id: &str| order.iter().position(|session| session.id == id);
        let (Some(end), Some(start)) = (place_of(id), self.anchor.as_deref().and_then(place_of)) else {
            return usize::from(self.toggle(id, sessions, is_working).is_err());
        };
        let range = &order[start.min(end)..=start.max(end)];
        let left_out = self.pick_all(range, sessions, &is_working);
        self.anchor = Some(id.into());
        left_out
    }

    /// Picks every chat of the folder of the last clicked chat, or of the whole Archived list. Returns how
    /// many working chats were left out.
    pub fn select_all(&mut self, sessions: &[SessionInfo], is_working: impl Fn(&str) -> bool) -> usize {
        let folder: Option<&Path> = self
            .anchor
            .as_deref()
            .and_then(|id| sessions.iter().find(|session| session.id == id))
            .map(|session| session.folder.as_path());
        let order = shown_order(sessions, self.in_archive);
        let chats: Vec<&SessionInfo> = order
            .into_iter()
            .filter(|session| self.in_archive || Some(session.folder.as_path()) == folder)
            .collect();
        self.pick_all(&chats, sessions, &is_working)
    }

    /// Picks each chat that can be, but not a subchat whose parent is among them.
    fn pick_all(
        &mut self,
        chats: &[&SessionInfo],
        sessions: &[SessionInfo],
        is_working: &impl Fn(&str) -> bool,
    ) -> usize {
        let mut left_out = 0;
        let ids: HashSet<&str> = chats.iter().map(|chat| chat.id.as_str()).collect();
        for chat in chats {
            let is_carried = chat
                .parent
                .as_deref()
                .is_some_and(|parent| ids.contains(parent) || self.is_picked.contains(parent));
            if is_carried || self.is_picked.contains(&chat.id) {
                continue;
            }
            match is_busy(&chat.id, sessions, is_working) {
                true => left_out += 1,
                false => self.pick(&chat.id, sessions),
            }
        }
        left_out
    }

    /// A picked parent takes its subchats along, so they are not picked on their own.
    fn pick(&mut self, id: &str, sessions: &[SessionInfo]) {
        let subchats: HashSet<&str> = subchats_of(id, sessions).map(|session| session.id.as_str()).collect();
        if subchats.iter().any(|subchat| self.is_picked.contains(*subchat)) {
            self.picked.retain(|picked| !subchats.contains(picked.as_str()));
            self.is_picked.retain(|picked| !subchats.contains(picked.as_str()));
        }
        self.picked.push(id.into());
        self.is_picked.insert(id.into());
    }

    pub fn mark(&self, session: &SessionInfo) -> Mark {
        if self.is_picked.contains(&session.id) {
            Mark::Picked
        } else if session.parent.as_ref().is_some_and(|parent| self.is_picked.contains(parent)) {
            Mark::Carried
        } else {
            Mark::No
        }
    }

    fn mark_of(&self, id: &str, sessions: &[SessionInfo]) -> Mark {
        sessions.iter().find(|session| session.id == id).map_or(Mark::No, |session| self.mark(session))
    }

    /// The picked chats that are still in their list, in the order picked.
    pub fn picked<'a>(&self, sessions: &'a [SessionInfo]) -> Vec<&'a SessionInfo> {
        let by_id: HashMap<&str, &SessionInfo> = sessions
            .iter()
            .filter(|session| session.is_archived == self.in_archive && self.is_picked.contains(&session.id))
            .map(|session| (session.id.as_str(), session))
            .collect();
        self.picked.iter().filter_map(|id| by_id.get(id.as_str()).copied()).collect()
    }

    /// The subchats that go with the picked chats.
    pub fn carried<'a>(&self, sessions: &'a [SessionInfo]) -> Vec<&'a SessionInfo> {
        let picked: HashSet<&str> = self.picked(sessions).iter().map(|chat| chat.id.as_str()).collect();
        let is_carried =
            |session: &&SessionInfo| session.parent.as_deref().is_some_and(|parent| picked.contains(parent));
        sessions.iter().filter(is_carried).collect()
    }

    /// Every session an action is for: the picked ones and their subchats.
    pub fn ids(&self, sessions: &[SessionInfo]) -> Vec<String> {
        let picked = self.picked(sessions).into_iter();
        picked.chain(self.carried(sessions)).map(|session| session.id.clone()).collect()
    }

    /// The picked chats, but not a subchat whose parent is picked too: the parent takes it along.
    pub fn roots(&self, sessions: &[SessionInfo]) -> Vec<String> {
        let picked = self.picked(sessions);
        let ids: HashSet<&str> = picked.iter().map(|chat| chat.id.as_str()).collect();
        let is_root =
            |session: &&&SessionInfo| session.parent.as_deref().is_none_or(|parent| !ids.contains(parent));
        picked.iter().filter(is_root).map(|session| session.id.clone()).collect()
    }

    pub fn is_empty(&self, sessions: &[SessionInfo]) -> bool {
        let is_here = |session: &SessionInfo| session.is_archived == self.in_archive;
        !sessions.iter().any(|session| is_here(session) && self.is_picked.contains(&session.id))
    }
}

/// The chats of a list, in the order the sidebar shows them.
pub fn shown_order(sessions: &[SessionInfo], in_archive: bool) -> Vec<&SessionInfo> {
    match in_archive {
        true => archived(sessions),
        false => group_by_folder(sessions).into_iter().flat_map(|group| group.sessions).collect(),
    }
}

fn subchats_of<'a>(id: &'a str, sessions: &'a [SessionInfo]) -> impl Iterator<Item = &'a SessionInfo> {
    sessions.iter().filter(move |session| session.parent.as_deref() == Some(id))
}

/// The chat or one of its subchats works: archive and delete would be refused.
fn is_busy(id: &str, sessions: &[SessionInfo], is_working: &impl Fn(&str) -> bool) -> bool {
    is_working(id) || subchats_of(id, sessions).any(|subchat| is_working(&subchat.id))
}

#[cfg(test)]
mod tests {
    use codez_backend::domain::{SessionInfo, Usage};

    use super::{Mark, Selection, Working};

    /// The newest first, as the app keeps them.
    fn chat(id: &str, folder: &str, parent: Option<&str>, age: u64) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            folder: folder.into(),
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

    /// Folder A: a, its subchat a1, b, c. Folder B: d.
    fn list() -> Vec<SessionInfo> {
        vec![
            chat("a", "A", None, 0),
            chat("a1", "A", Some("a"), 1),
            chat("d", "B", None, 2),
            chat("b", "A", None, 3),
            chat("c", "A", None, 4),
        ]
    }

    const IDLE: fn(&str) -> bool = |_| false;

    fn ids(selection: &Selection, sessions: &[SessionInfo]) -> Vec<String> {
        let mut ids = selection.ids(sessions);
        ids.sort();
        ids
    }

    #[test]
    fn a_click_adds_a_chat_and_a_second_takes_it_out() {
        let sessions = list();
        let mut selection = Selection::new(false);
        selection.toggle("b", &sessions, IDLE).unwrap();
        selection.toggle("c", &sessions, IDLE).unwrap();
        assert_eq!(ids(&selection, &sessions), ["b", "c"]);
        selection.toggle("b", &sessions, IDLE).unwrap();
        assert_eq!(ids(&selection, &sessions), ["c"]);
        selection.toggle("c", &sessions, IDLE).unwrap();
        assert!(selection.is_empty(&sessions));
    }

    #[test]
    fn subchats_come_with_their_parent() {
        let sessions = list();
        let mut selection = Selection::new(false);
        selection.toggle("a1", &sessions, IDLE).unwrap();
        selection.toggle("a", &sessions, IDLE).unwrap();
        // The subchat was picked first, but now its parent takes it along.
        assert_eq!(selection.roots(&sessions), ["a"]);
        assert_eq!(ids(&selection, &sessions), ["a", "a1"]);
        assert_eq!(selection.mark(&sessions[0]), Mark::Picked);
        assert_eq!(selection.mark(&sessions[1]), Mark::Carried);
        assert_eq!(selection.mark(&sessions[2]), Mark::No);
        assert_eq!(selection.carried(&sessions).len(), 1);
        // A click on a subchat that comes along changes nothing.
        selection.toggle("a1", &sessions, IDLE).unwrap();
        assert_eq!(ids(&selection, &sessions), ["a", "a1"]);
    }

    #[test]
    fn shift_picks_every_chat_between_in_the_order_shown() {
        let sessions = list();
        let mut selection = Selection::new(false);
        selection.toggle("a", &sessions, IDLE).unwrap();
        // The list shows folder A first: a, a1, b, c, then folder B: d.
        assert_eq!(selection.extend_to("c", &sessions, IDLE), 0);
        assert_eq!(selection.roots(&sessions), ["a", "b", "c"]);
        assert_eq!(ids(&selection, &sessions), ["a", "a1", "b", "c"]);
        // From the last clicked one, upwards too.
        let mut selection = Selection::new(false);
        selection.toggle("d", &sessions, IDLE).unwrap();
        selection.extend_to("b", &sessions, IDLE);
        assert_eq!(ids(&selection, &sessions), ["b", "c", "d"]);
    }

    #[test]
    fn shift_without_a_last_click_picks_one() {
        let sessions = list();
        let mut selection = Selection::new(false);
        selection.extend_to("b", &sessions, IDLE);
        assert_eq!(ids(&selection, &sessions), ["b"]);
    }

    #[test]
    fn a_working_chat_is_refused() {
        let sessions = list();
        let mut selection = Selection::new(false);
        let working = |id: &str| id == "c";
        assert_eq!(selection.toggle("c", &sessions, working), Err(Working));
        assert!(selection.is_empty(&sessions));
        // A working subchat keeps its parent out too, since they would go together.
        let subchat_works = |id: &str| id == "a1";
        assert_eq!(selection.toggle("a", &sessions, subchat_works), Err(Working));
        // A range leaves it out, and says so.
        selection.toggle("a", &sessions, IDLE).unwrap();
        assert_eq!(selection.extend_to("c", &sessions, working), 1);
        assert_eq!(selection.roots(&sessions), ["a", "b"]);
    }

    #[test]
    fn select_all_takes_the_folder_of_the_last_click() {
        let sessions = list();
        let mut selection = Selection::new(false);
        selection.toggle("b", &sessions, IDLE).unwrap();
        assert_eq!(selection.select_all(&sessions, IDLE), 0);
        assert_eq!(ids(&selection, &sessions), ["a", "a1", "b", "c"]);
    }

    #[test]
    fn the_archive_is_a_list_of_its_own() {
        let mut sessions = list();
        sessions[3].is_archived = true;
        let mut selection = Selection::new(true);
        selection.toggle("b", &sessions, IDLE).unwrap();
        assert_eq!(ids(&selection, &sessions), ["b"]);
        // Once it is brought back, it is no longer in this list.
        sessions[3].is_archived = false;
        assert!(selection.is_empty(&sessions));
    }
}
