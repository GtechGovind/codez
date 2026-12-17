//! The menus at the top of the screen on a Mac.

use gpui_kit::{
    App, KeyBinding, Menu, MenuItem, OsAction, PromptLevel, Window, actions,
    component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
};

use crate::actions::{Quit, Run, UserAction};

actions!(codez_menu, [About, Hide, HideOthers, ShowAll, Minimise, Zoom]);

/// Call this after the shortcuts are bound, because the menus show them.
pub fn add(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
    ]);
    cx.on_action(|_: &About, cx| with_window(cx, show_about));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimise, cx| with_window(cx, |window, _| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| with_window(cx, |window, _| window.zoom_window()));
    cx.set_menus(menus());
}

pub fn menus() -> [Menu; 3] {
    let codez = Menu::new("Codez").items([
        MenuItem::action("About Codez", About),
        MenuItem::separator(),
        MenuItem::action("Settings…", Run(UserAction::OpenSettings)),
        MenuItem::separator(),
        MenuItem::action("Hide Codez", Hide),
        MenuItem::action("Hide Others", HideOthers),
        MenuItem::action("Show All", ShowAll),
        MenuItem::separator(),
        MenuItem::action("Quit Codez", Quit),
    ]);
    // Grey while no text field has the focus.
    let edit = Menu::new("Edit").items([
        MenuItem::os_action("Undo", Undo, OsAction::Undo),
        MenuItem::os_action("Redo", Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action("Cut", Cut, OsAction::Cut),
        MenuItem::os_action("Copy", Copy, OsAction::Copy),
        MenuItem::os_action("Paste", Paste, OsAction::Paste),
        MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
    ]);
    // macOS adds its own items to the menu with this name. Minimise has no shortcut: ⌘ M switches the model.
    let window =
        Menu::new("Window").items([MenuItem::action("Minimise", Minimise), MenuItem::action("Zoom", Zoom)]);
    [codez, edit, window]
}

/// Later, because the window cannot be changed while it handles an action.
fn with_window(cx: &mut App, change: fn(&mut Window, &mut App)) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, cx| change(window, cx));
        }
    });
}

fn show_about(window: &mut Window, cx: &mut App) {
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"), "\nA desktop coding agent.");
    // The answer does not matter: there is one button.
    drop(window.prompt(PromptLevel::Info, "Codez", Some(version), &["OK"], cx));
}
