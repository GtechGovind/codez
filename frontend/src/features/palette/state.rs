//! What the palette offers for the typed text, and which item is selected.

use std::path::{Path, PathBuf};

use crate::actions::{Shortcut, UserAction, shortcut_of};

const ACTIONS: [UserAction; 6] = [
    UserAction::NewSession,
    UserAction::SwitchModel,
    UserAction::OpenFolder,
    UserAction::ToggleOutputPane,
    UserAction::EditTranscript,
    UserAction::OpenSettings,
];

#[derive(Clone)]
pub enum Item {
    Action(&'static Shortcut),
    /// Start a session in this folder.
    StartIn(PathBuf),
}

pub struct PaletteState {
    items: Vec<Item>,
    selected: usize,
    is_searching: bool,
}

impl PaletteState {
    /// The first item is selected. Without text, the items are all actions.
    pub fn for_text(text: &str) -> Self {
        // "Copy as path" in Windows puts quotes around a path.
        let text = text.trim().trim_matches('"');
        let folder = folder(text).map(Item::StartIn);
        Self {
            items: folder.into_iter().chain(actions(text).map(Item::Action)).collect(),
            selected: 0,
            is_searching: !text.is_empty(),
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_searching(&self) -> bool {
        self.is_searching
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

/// The actions whose label has every typed word.
fn actions(text: &str) -> impl Iterator<Item = &'static Shortcut> {
    let text = text.to_lowercase();
    ACTIONS.into_iter().filter_map(shortcut_of).filter(move |shortcut| {
        let label = shortcut.label.to_lowercase();
        text.split_whitespace().all(|word| label.contains(word))
    })
}

fn folder(text: &str) -> Option<PathBuf> {
    let path = Path::new(text);
    (path.is_absolute() && path.is_dir()).then(|| path.into())
}
