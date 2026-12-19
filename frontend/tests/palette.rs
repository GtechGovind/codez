//! Story F10: do anything from the keyboard.

use codez_app::{
    actions::{Shortcut, UserAction},
    features::palette::state::{Item, PaletteState},
    platform::MAIN_KEY,
};
use codez_backend::domain::{SearchHit, SessionInfo, Usage};

fn session(id: &str, title: &str) -> SessionInfo {
    SessionInfo {
        id: id.into(),
        folder: "/work/api".into(),
        title: title.into(),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        parent: None,
        created_at: 0,
        updated_at: 0,
        usage: Usage::default(),
    }
}

fn hit(session_id: &str, snippet: &str) -> SearchHit {
    SearchHit { session_id: session_id.into(), snippet: snippet.into() }
}

fn shortcut(item: &Item) -> Option<&'static Shortcut> {
    match item {
        Item::Action(shortcut) => Some(*shortcut),
        _ => None,
    }
}

fn selected_action(palette: &PaletteState) -> Option<UserAction> {
    palette.selected_item().and_then(shortcut).map(|shortcut| shortcut.action)
}

#[test]
fn palette_runs_the_selected_action() {
    let mut palette = PaletteState::for_text("", &[]);
    assert_eq!(selected_action(&palette), Some(UserAction::NewSession));

    palette.select_next();
    assert_eq!(selected_action(&palette), Some(UserAction::SwitchModel), "Down, Enter: the second");

    palette.select_previous();
    palette.select_previous();
    assert!(matches!(palette.selected_item(), Some(Item::ShowUsage)), "before the first is the last");
    palette.select_previous();
    assert_eq!(selected_action(&palette), Some(UserAction::OpenSettings));
    palette.select_next();
    palette.select_next();
    assert_eq!(selected_action(&palette), Some(UserAction::NewSession));
}

#[test]
fn palette_lists_actions() {
    let palette = PaletteState::for_text("", &[]);
    let shortcuts = palette.items().iter().filter_map(shortcut);
    let actions: Vec<_> = shortcuts.map(|shortcut| (shortcut.label, shortcut.keys.join(" "))).collect();
    let with_main = |keys: &str| format!("{MAIN_KEY} {keys}");
    let expected = [
        ("New session", with_main("N")),
        ("Switch model", with_main("M")),
        ("Open a folder", with_main("O")),
        ("Find in this session", with_main("F")),
        ("Rename session", "F2".into()),
        ("Show or hide side panel", with_main("J")),
        ("Show or hide sidebar", with_main("B")),
        ("Edit transcript", with_main("E")),
        ("Previous session", with_main("↑")),
        ("Next session", with_main("↓")),
        ("Stop the agent", "Esc".into()),
        ("Settings", with_main(",")),
    ];
    assert_eq!(actions, expected);
    assert_eq!(palette.search(), None);
}

#[test]
fn palette_filters_by_the_typed_words() {
    let found = PaletteState::for_text("OPEN folder", &[]);
    assert_eq!(found.items().len(), 1);
    assert_eq!(selected_action(&found), Some(UserAction::OpenFolder));

    let mut nothing = PaletteState::for_text("xyz", &[]);
    nothing.select_next();
    nothing.select_previous();
    assert_eq!(nothing.search(), Some("xyz"));
    assert!(nothing.selected_item().is_none());
}

#[test]
fn palette_offers_a_session_in_a_typed_folder() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_str().unwrap();

    for typed in [path.to_string(), format!(" \"{path}\" ")] {
        let palette = PaletteState::for_text(&typed, &[]);
        let Some(Item::StartIn(offered)) = palette.selected_item() else { panic!("no offer for {typed}") };
        assert_eq!(offered, folder.path());
    }
    assert!(PaletteState::for_text(&format!("{path}-missing"), &[]).items().is_empty());
    assert!(PaletteState::for_text("src", &[]).items().is_empty(), "only a full path");

    // The app does not ask the disk while the user types, and adds the folder when it is known.
    let mut typing = PaletteState::with_folders(path, &[], |_| false);
    assert!(typing.items().is_empty() && typing.search().is_none());
    typing.add_folder(folder.path().into());
    assert!(matches!(typing.selected_item(), Some(Item::StartIn(_))));
}

#[test]
fn palette_finds_sessions() {
    let sessions =
        [session("1", "Add retry"), session("2", "Explain storage"), session("3", "Open the retries")];
    let shown = |palette: &PaletteState| -> Vec<(String, String)> {
        palette.sessions().map(|session| (session.id.clone(), session.snippet.clone())).collect()
    };
    let found = |id: &str, snippet: &str| (id.to_owned(), snippet.to_owned());
    assert!(shown(&PaletteState::for_text("r", &sessions)).is_empty(), "one letter is too little");

    let mut palette = PaletteState::for_text("retr", &sessions);
    assert_eq!(shown(&palette), [found("1", ""), found("3", "")], "the titles at once");
    palette.select_next();

    let hits = [hit("2", "a retry loop"), hit("3", "no retries left"), hit("gone", "retry")];
    palette.add_hits(&hits, &sessions);
    let expected = [found("1", ""), found("3", "no retries left"), found("2", "a retry loop")];
    assert_eq!(shown(&palette), expected, "then the messages, each session once");
    assert_eq!(palette.selected(), 1, "the selection does not jump");
    assert_eq!(palette.search(), None, "the search is over");

    let open = PaletteState::for_text("open", &sessions);
    assert_eq!(selected_action(&open), Some(UserAction::OpenFolder), "the actions come first");
    assert_eq!(shown(&open), [found("3", "")]);
}
