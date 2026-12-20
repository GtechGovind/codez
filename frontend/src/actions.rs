//! Everything the user can do from the keyboard, in one list. The settings page shows all of it, and the
//! palette all but the palette itself.

use std::rc::Rc;

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate, actions};

use crate::platform::{IS_MAC, MAIN_KEY};

const SHIFT_KEY: &str = if IS_MAC { "⇧" } else { "Shift" };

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
    FindInSession,
    SessionMenu,
}

/// The one GPUI action: [`crate::app::AppState::run`] does what it asks for.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = codez, no_json)]
pub struct Run(pub UserAction);

/// Moves through the chat. Not a [`Run`], because a text field may need the key itself.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = codez, no_json)]
pub enum ScrollChat {
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// The keys of a question card in the chat, while it has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Action)]
#[action(namespace = codez, no_json)]
pub enum QuestionKey {
    Up,
    Down,
    /// Ticks the option under the cursor, when several may be picked.
    Toggle,
    Answer,
    /// Answers with the suggested option.
    Skip,
}

/// The key context of a question card.
pub const QUESTION_CARD: &str = "QuestionCard";

/// Its keys win over the shortcuts: Esc on a card skips the question and does not stop the agent.
fn question_bindings(cx: &App) -> Vec<KeyBinding> {
    let card = [
        ("up", QuestionKey::Up),
        ("down", QuestionKey::Down),
        ("space", QuestionKey::Toggle),
        ("enter", QuestionKey::Answer),
        ("escape", QuestionKey::Skip),
    ];
    let in_field = format!("{QUESTION_CARD} > Input");
    let field = [("escape", QuestionKey::Skip)];
    let keys =
        card.iter().map(|key| (key, QUESTION_CARD)).chain(field.iter().map(|key| (key, in_field.as_str())));
    keys.map(|((key, action), context)| {
        let context = KeyBindingContextPredicate::parse(context).ok().map(Rc::new);
        KeyBinding::load(key, Box::new(*action), context, false, None, cx).expect("valid question keys")
    })
    .collect()
}

// On a Mac it is in the menu, see `platform::mac_menu`.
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
    shortcut(UserAction::ToggleOutputPane, "Show or hide side panel", "secondary-j", &[MAIN_KEY, "J"]),
    shortcut(UserAction::EditTranscript, "Edit transcript", "secondary-e", &[MAIN_KEY, "E"]),
    shortcut(UserAction::PreviousSession, "Previous session", "secondary-up", &[MAIN_KEY, "↑"]),
    shortcut(UserAction::NextSession, "Next session", "secondary-down", &[MAIN_KEY, "↓"]),
    shortcut(UserAction::RenameSession, "Rename session", "f2", &["F2"]),
    shortcut(UserAction::OpenSettings, "Settings", "secondary-,", &[MAIN_KEY, ","]),
    shortcut(UserAction::ToggleSidebar, "Show or hide sidebar", "secondary-b", &[MAIN_KEY, "B"]),
    shortcut(UserAction::FindInSession, "Find in this session", "secondary-f", &[MAIN_KEY, "F"]),
    shortcut(UserAction::SessionMenu, "Menu of the session", "shift-f10", &[SHIFT_KEY, "F10"]),
];

/// More keys for a shortcut, which the settings do not list: the context-menu key of Windows and Linux
/// keyboards.
const MORE_KEYS: [(&str, UserAction); 1] = [("menu", UserAction::SessionMenu)];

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

const SCROLL_KEYS: [(&str, ScrollChat); 4] = [
    ("pageup", ScrollChat::PageUp),
    ("pagedown", ScrollChat::PageDown),
    ("home", ScrollChat::Top),
    ("end", ScrollChat::Bottom),
];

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
        for (key, action) in MORE_KEYS {
            let binding = KeyBinding::load(key, Box::new(Run(action)), context.clone(), false, None, cx);
            bindings.push(binding.expect("MORE_KEYS has only valid keys"));
        }
        // Where no chat takes the key, the text field still gets it.
        for (key, action) in SCROLL_KEYS {
            let binding = KeyBinding::load(key, Box::new(action), context.clone(), false, None, cx);
            bindings.push(binding.expect("SCROLL_KEYS has only valid keys"));
        }
    }
    bindings.extend(question_bindings(cx));
    cx.bind_keys(bindings);
}
