//! Everything the user can do from the keyboard, in one list. The palette and the settings page
//! show the same list.

use gpui_kit::{Action, App, KeyBinding};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserAction {
    OpenPalette,
    NewSession,
    Stop,
    SwitchModel,
    OpenFolder,
    ToggleOutputPane,
    EditTranscript,
    NextSession,
    PreviousSession,
    OpenSettings,
    ToggleSidebar,
}

/// The one GPUI action: [`crate::app::AppState::run`] does what it asks for.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = codez, no_json)]
pub struct Run(pub UserAction);

pub struct Shortcut {
    pub action: UserAction,
    pub label: &'static str,
    /// As GPUI writes it.
    pub binding: &'static str,
    /// As the user reads it, one text per key.
    pub keys: &'static [&'static str],
}

pub const SHORTCUTS: &[Shortcut] = &[
    shortcut(UserAction::OpenPalette, "Search and actions", "ctrl-k", &["Ctrl", "K"]),
    shortcut(UserAction::NewSession, "New session", "ctrl-n", &["Ctrl", "N"]),
    shortcut(UserAction::Stop, "Stop the agent", "escape", &["Esc"]),
    shortcut(UserAction::SwitchModel, "Switch model", "ctrl-m", &["Ctrl", "M"]),
    shortcut(UserAction::OpenFolder, "Open a folder", "ctrl-o", &["Ctrl", "O"]),
    shortcut(UserAction::ToggleOutputPane, "Show or hide output pane", "ctrl-j", &["Ctrl", "J"]),
    shortcut(UserAction::EditTranscript, "Edit transcript", "ctrl-e", &["Ctrl", "E"]),
    shortcut(UserAction::PreviousSession, "Previous session", "ctrl-up", &["Ctrl", "↑"]),
    shortcut(UserAction::NextSession, "Next session", "ctrl-down", &["Ctrl", "↓"]),
    shortcut(UserAction::OpenSettings, "Settings", "ctrl-,", &["Ctrl", ","]),
    shortcut(UserAction::ToggleSidebar, "Show or hide sidebar", "ctrl-b", &["Ctrl", "B"]),
];

const fn shortcut(
    action: UserAction,
    label: &'static str,
    binding: &'static str,
    keys: &'static [&'static str],
) -> Shortcut {
    Shortcut { action, label, binding, keys }
}

pub fn shortcut_of(action: UserAction) -> Option<&'static Shortcut> {
    SHORTCUTS.iter().find(|shortcut| shortcut.action == action)
}

/// `None` as the context: the shortcuts work everywhere in the app. Text fields have their own
/// bindings for some of these keys, so the same list is bound for them too.
pub fn bind_keys(cx: &mut App) {
    for context in [None, Some("Input")] {
        cx.bind_keys(
            SHORTCUTS.iter().map(|shortcut| KeyBinding::new(shortcut.binding, Run(shortcut.action), context)),
        );
    }
}
