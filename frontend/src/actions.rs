//! Everything the user can do from the keyboard, in one list. The palette and the settings page
//! show the same list.

use std::rc::Rc;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, actions};

use crate::platform::MAIN_KEY;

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
    RenameSession,
    OpenSettings,
    ToggleSidebar,
}

/// The one GPUI action: [`crate::app::AppState::run`] does what it asks for.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = codez, no_json)]
pub struct Run(pub UserAction);

actions!(codez, [Quit]);

pub struct Shortcut {
    pub action: UserAction,
    pub label: &'static str,
    /// As GPUI writes it. `secondary` is Cmd on a Mac, and Ctrl elsewhere.
    pub binding: &'static str,
    /// As the user reads it, one text per key.
    pub keys: &'static [&'static str],
}

pub const SHORTCUTS: &[Shortcut] = &[
    shortcut(UserAction::OpenPalette, "Search and actions", "secondary-k", &[MAIN_KEY, "K"]),
    shortcut(UserAction::NewSession, "New session", "secondary-n", &[MAIN_KEY, "N"]),
    shortcut(UserAction::Stop, "Stop the agent", "escape", &["Esc"]),
    shortcut(UserAction::SwitchModel, "Switch model", "secondary-m", &[MAIN_KEY, "M"]),
    shortcut(UserAction::OpenFolder, "Open a folder", "secondary-o", &[MAIN_KEY, "O"]),
    shortcut(UserAction::ToggleOutputPane, "Show or hide output pane", "secondary-j", &[MAIN_KEY, "J"]),
    shortcut(UserAction::EditTranscript, "Edit transcript", "secondary-e", &[MAIN_KEY, "E"]),
    shortcut(UserAction::PreviousSession, "Previous session", "secondary-up", &[MAIN_KEY, "↑"]),
    shortcut(UserAction::NextSession, "Next session", "secondary-down", &[MAIN_KEY, "↓"]),
    shortcut(UserAction::RenameSession, "Rename session", "f2", &["F2"]),
    shortcut(UserAction::OpenSettings, "Settings", "secondary-,", &[MAIN_KEY, ","]),
    shortcut(UserAction::ToggleSidebar, "Show or hide sidebar", "secondary-b", &[MAIN_KEY, "B"]),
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
    let input = KeyBindingContextPredicate::Identifier("Input".into());
    let mut bindings = Vec::new();
    for context in [None, Some(Rc::new(input))] {
        for shortcut in SHORTCUTS {
            let action = Box::new(Run(shortcut.action));
            // `load`, because only it knows what `secondary` is here.
            let binding = KeyBinding::load(shortcut.binding, action, context.clone(), false, None, cx);
            bindings.push(binding.expect("SHORTCUTS has only valid keys"));
        }
    }
    cx.bind_keys(bindings);
}

/// A Mac app quits with Cmd Q, from the menu at the top of the screen.
pub fn add_mac_menu(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([Menu::new("Codez").items([MenuItem::action("Quit Codez", Quit)])]);
}
