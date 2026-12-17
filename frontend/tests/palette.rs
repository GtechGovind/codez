//! Story F10: do anything from the keyboard.

use codez_app::{
    actions::{Shortcut, UserAction},
    features::palette::state::{Item, PaletteState},
    platform::MAIN_KEY,
};

fn shortcut(item: &Item) -> Option<&'static Shortcut> {
    match item {
        Item::Action(shortcut) => Some(*shortcut),
        Item::StartIn(_) => None,
    }
}

fn selected_action(palette: &PaletteState) -> Option<UserAction> {
    palette.selected_item().and_then(shortcut).map(|shortcut| shortcut.action)
}

#[test]
fn palette_runs_the_selected_action() {
    let mut palette = PaletteState::for_text("");
    assert_eq!(selected_action(&palette), Some(UserAction::NewSession));

    palette.select_next();
    assert_eq!(selected_action(&palette), Some(UserAction::SwitchModel), "Down, Enter: the second");

    palette.select_previous();
    palette.select_previous();
    assert_eq!(selected_action(&palette), Some(UserAction::OpenSettings), "before the first is the last");
    palette.select_next();
    assert_eq!(selected_action(&palette), Some(UserAction::NewSession));
}

#[test]
fn palette_lists_actions() {
    let palette = PaletteState::for_text("");
    let shortcuts = palette.items().iter().filter_map(shortcut);
    let actions: Vec<_> = shortcuts.map(|shortcut| (shortcut.label, shortcut.keys.join(" "))).collect();
    let expected = [
        ("New session", "N"),
        ("Switch model", "M"),
        ("Open a folder", "O"),
        ("Show or hide output pane", "J"),
        ("Edit transcript", "E"),
        ("Settings", ","),
    ];
    assert_eq!(actions, expected.map(|(label, keys)| (label, format!("{MAIN_KEY} {keys}"))));
    assert!(!palette.is_searching());
}

#[test]
fn palette_filters_by_the_typed_words() {
    let found = PaletteState::for_text("OPEN folder");
    assert_eq!(found.items().len(), 1);
    assert_eq!(selected_action(&found), Some(UserAction::OpenFolder));

    let mut nothing = PaletteState::for_text("xyz");
    nothing.select_next();
    nothing.select_previous();
    assert!(nothing.is_searching());
    assert!(nothing.selected_item().is_none());
}

#[test]
fn palette_offers_a_session_in_a_typed_folder() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_str().unwrap();

    for typed in [path.to_string(), format!(" \"{path}\" ")] {
        let palette = PaletteState::for_text(&typed);
        let Some(Item::StartIn(offered)) = palette.selected_item() else { panic!("no offer for {typed}") };
        assert_eq!(offered, folder.path());
    }
    assert!(PaletteState::for_text(&format!("{path}-missing")).items().is_empty());
    assert!(PaletteState::for_text("src").items().is_empty(), "only a full path");
}
