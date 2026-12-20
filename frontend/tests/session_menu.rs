//! Story F15: the menu of a session, in a window.

use std::{fs, path::PathBuf, time::Duration};

use codez_app::{
    actions::{self, Run, UserAction},
    app::{AppState, Pick, Route, SessionPopup},
    bridge::Bridge,
    theme,
    workspace::Workspace,
};
use codez_backend::{Backend, domain::Message, keys::Keys, session::SessionStore};
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, component::Root, point, prelude::*,
    px, size,
};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

/// The app with two sessions in one folder, the newer one on screen.
struct Setup {
    app: Entity<AppState>,
    /// The older one first.
    ids: [String; 2],
    home: TempDir,
    _tokio: Runtime,
}

fn open(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
    let home = tempdir().unwrap();
    fs::write(home.path().join("window.json"), r#"{ "onboarded": true }"#).unwrap();
    let store = SessionStore::new(home.path().join("sessions"));
    let ids = ["First", "Second"].map(|title| {
        let mut session = store.create(home.path()).unwrap();
        session.info.title = title.into();
        session.transcript.push(Message::User { text: title.into(), attached: Vec::new() });
        session.save().unwrap();
        session.info.id
    });
    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-session-menu"));
    let bridge = Bridge::new(backend, tokio.handle().clone());

    // The backend works on threads of its own.
    cx.executor().allow_parking();
    cx.update(gpui_kit::init);
    cx.update(actions::bind_keys);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| {
        theme::apply(&app.read(cx).preferences.clone(), cx);
        let app = app.clone();
        cx.on_action(move |Run(action): &Run, cx| app.update(cx, |app, cx| app.run(*action, cx)));
    });
    let shown = app.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(shown, window, cx));
        Root::new(workspace, window, cx)
    });
    cx.simulate_resize(size(px(1440.0), px(900.0)));
    app.update(cx, |app, cx| app.open_session(&ids[1], cx));
    cx.run_until_parked();
    (Setup { app, ids, home, _tokio: tokio }, cx)
}

impl Setup {
    fn popup(&self, cx: &VisualTestContext) -> Option<SessionPopup> {
        self.app.read_with(cx, |app, _| app.popup.clone())
    }

    fn open_menu(&self, session: usize, cx: &mut VisualTestContext) {
        let popup = SessionPopup::Menu { id: self.ids[session].clone(), place: point(px(300.0), px(200.0)) };
        self.app.update(cx, |app, cx| app.open_popup(popup, cx));
        cx.run_until_parked();
    }

    fn title(&self, session: usize, cx: &VisualTestContext) -> String {
        self.app.read_with(cx, |app, _| app.session_info(&self.ids[session]).unwrap().title.clone())
    }

    /// What is on disk, as after a restart.
    fn saved(&self) -> Vec<codez_backend::domain::SessionInfo> {
        SessionStore::new(self.home.path().join("sessions")).list().unwrap()
    }

    fn act(
        &self,
        cx: &mut VisualTestContext,
        act: impl FnOnce(&mut AppState, &str, &mut gpui_kit::Context<AppState>),
    ) {
        self.app.update(cx, |app, cx| act(app, &self.ids[1], cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_header_and_the_sidebar_open_the_same_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);

    // The … button at the top right of the session. Only Windows has a title bar above it.
    let middle = px(if cfg!(target_os = "macos") { 8.0 } else { 34.0 } + 28.0);
    cx.simulate_click(point(px(1440.0 - 8.0 - 16.0 - 16.0), middle), Modifiers::default());
    let Some(SessionPopup::Menu { id, place }) = setup.popup(cx) else { panic!("no menu") };
    assert_eq!(id, setup.ids[1]);
    assert!(place.y > middle, "below the button: {place:?}");

    cx.simulate_click(point(px(700.0), px(800.0)), Modifiers::default());
    assert_eq!(setup.popup(cx), None, "a click elsewhere closes it");

    // The second session of the list is the older one.
    let row = find_row(&setup, cx);
    cx.simulate_mouse_down(row, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
    assert!(matches!(setup.popup(cx), Some(SessionPopup::Menu { id, .. }) if id == setup.ids[0]));
    cx.simulate_keystrokes("escape");
    assert_eq!(setup.popup(cx), None);
}

/// Looks for the row of the older session: a click on it opens that session.
fn find_row(setup: &Setup, cx: &mut VisualTestContext) -> gpui_kit::Point<gpui_kit::Pixels> {
    for y in (120..400).step_by(17) {
        let place = point(px(100.0), px(y as f32));
        cx.simulate_click(place, Modifiers::default());
        cx.run_until_parked();
        if setup.app.read_with(cx, |app, _| app.current.as_ref() == Some(&setup.ids[0])) {
            return place;
        }
    }
    panic!("the row is not on screen");
}

#[gpui_kit::test]
fn esc_leaves_the_name(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    cx.simulate_keystrokes("f2");
    assert_eq!(setup.popup(cx), Some(SessionPopup::Rename { id: setup.ids[1].clone() }));

    cx.simulate_input("Other");
    cx.simulate_keystrokes("escape");
    assert_eq!(setup.popup(cx), None);
    assert_eq!(setup.title(1, cx), "Second");
    assert_eq!(setup.app.read_with(cx, |app, _| app.toasts.len()), 0, "nothing was tried");
}

#[gpui_kit::test]
fn the_name_field_shows_also_without_the_sidebar(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    cx.simulate_resize(size(px(800.0), px(700.0)));
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.simulate_input(" ");
    cx.simulate_keystrokes("enter");
    assert_eq!(setup.popup(cx), None, "Enter reached the field");
    assert_eq!(setup.title(1, cx), "Second", "an empty name keeps the old one");
}

#[gpui_kit::test]
fn the_question_before_deleting_starts_at_cancel(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    for key in ["delete", "backspace"] {
        setup.open_menu(1, cx);
        cx.simulate_keystrokes(key);
        assert_eq!(setup.popup(cx), Some(SessionPopup::Delete { id: setup.ids[1].clone() }));
        cx.run_until_parked();
        press_enter(cx);
        assert_eq!(setup.popup(cx), None);
        assert_eq!(setup.saved().len(), 2, "Enter cancels");
    }
    setup.act(cx, AppState::ask_to_delete);
    cx.simulate_keystrokes("escape");
    assert_eq!(setup.popup(cx), None);
}

/// A button is pressed when the key comes up.
fn press_enter(cx: &mut VisualTestContext) {
    let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn rename_is_not_for_the_settings(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.app.update(cx, |app, cx| {
        app.show(Route::Settings, cx);
        app.run(UserAction::RenameSession, cx);
    });
    assert_eq!(setup.popup(cx), None);
}

#[gpui_kit::test]
fn a_working_session_stays(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.app.update(cx, |app, cx| {
        app.send("Work".into(), cx);
        // The task itself only starts when this test waits, and it never does.
        assert!(app.is_working(&setup.ids[1]));
        for act in [AppState::ask_to_delete, AppState::archive_session, AppState::duplicate_session] {
            act(app, &setup.ids[1], cx);
        }
        assert_eq!(app.popup, None);
        assert_eq!(app.current.as_ref(), Some(&setup.ids[1]));
        let toasts: Vec<_> = app.toasts.iter().map(|toast| toast.text.as_ref()).collect();
        assert_eq!(toasts, ["This session is working. Stop it first."; 3]);
        app.stop(cx);
    });
}

// The tests from here on need the new functions of `Backend`.

#[gpui_kit::test]
fn rename_in_place(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.simulate_input("Retry with backoff");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(setup.title(1, cx), "Retry with backoff", "the old name was selected, so it is replaced");
    assert!(setup.saved().iter().any(|session| session.title == "Retry with backoff"));

    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    cx.simulate_input("Saved by a click");
    cx.simulate_click(point(px(700.0), px(400.0)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!((setup.title(1, cx).as_str(), setup.popup(cx)), ("Saved by a click", None));
}

#[gpui_kit::test]
fn archive_then_undo(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    let is_archived = |cx: &VisualTestContext| {
        setup.app.read_with(cx, |app, _| app.session_info(&setup.ids[1]).unwrap().is_archived)
    };
    setup.act(cx, AppState::archive_session);
    assert!(is_archived(cx));
    assert!(setup.app.read_with(cx, |app, _| app.current.is_none() && app.route == Route::Session), "Home");

    setup.app.update(cx, |app, cx| {
        let toast = app.toasts.last().unwrap().id;
        app.undo_archive(toast, cx);
        assert!(app.toasts.is_empty());
    });
    assert!(!is_archived(cx));
    assert!(setup.saved().iter().all(|session| !session.is_archived));
}

#[gpui_kit::test]
fn the_rest_of_the_menu(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.act(cx, |app, id, cx| app.pin_session(id, true, cx));
    assert!(setup.saved().iter().any(|session| session.is_pinned && session.id == setup.ids[1]));

    setup.act(cx, AppState::copy_transcript);
    let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(copied.contains("Second"), "{copied}");

    setup.act(cx, AppState::duplicate_session);
    let copy = setup.app.read_with(cx, |app, _| app.current.clone()).unwrap();
    assert!(!setup.ids.contains(&copy), "the copy is on screen");
    assert_eq!(setup.saved().len(), 3);

    setup.app.update(cx, |app, cx| app.open_session(&setup.ids[1], cx));
    cx.run_until_parked();
    setup.act(cx, AppState::delete_session);
    assert!(setup.app.read_with(cx, |app, _| app.current.is_none()), "Home");
    assert!(setup.app.read_with(cx, |app, _| app.session_info(&setup.ids[1]).is_none()));
    assert_eq!(setup.saved().len(), 2);
    let folder: PathBuf = setup.home.path().into();
    assert!(
        setup.app.read_with(cx, |app, _| app.folder() == Some(folder.as_path())),
        "Home keeps the folder"
    );
}

/// Lets an animation go on for this long.
fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(milliseconds));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_menu_that_closes_takes_no_click(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    let is_pinned = |cx: &VisualTestContext| {
        setup.app.read_with(cx, |app, _| app.session_info(&setup.ids[1]).unwrap().is_pinned)
    };
    // The second row of the menu.
    let pin = point(px(350.0), px(200.0 + 6.0 + 34.0 + 17.0));
    setup.open_menu(1, cx);
    wait(400, cx);
    cx.simulate_keystrokes("escape");
    wait(30, cx);
    cx.simulate_click(pin, Modifiers::default());
    assert!(!is_pinned(cx), "the menu is leaving");

    wait(400, cx);
    setup.open_menu(1, cx);
    wait(400, cx);
    cx.simulate_click(pin, Modifiers::default());
    cx.run_until_parked();
    assert!(is_pinned(cx), "the same click works while it is open");
}

#[gpui_kit::test]
fn the_palette_gives_the_keyboard_back_at_once(cx: &mut TestAppContext) {
    let (_setup, cx) = open(cx);
    for close in ["escape", "secondary-k"] {
        cx.simulate_keystrokes("secondary-k");
        cx.run_until_parked();
        cx.simulate_keystrokes(close);
        // It still fades, but what is typed goes to the composer.
        cx.simulate_input("typed");
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        cx.simulate_keystrokes("secondary-a secondary-x");
        let typed = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(typed.as_deref(), Some("typed"), "closed with {close}");
    }
}

#[gpui_kit::test]
fn several_chats_are_archived_at_once_and_come_back_with_undo(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.app.update(cx, |app, cx| {
        app.start_selection(&setup.ids[0], cx);
        app.select_session(&setup.ids[1], Pick::Toggle, cx);
    });
    let picked = setup.app.read_with(cx, |app, _| app.selection.as_ref().unwrap().ids(&app.sessions).len());
    assert_eq!(picked, 2);

    setup.app.update(cx, |app, cx| app.archive_selected(cx));
    cx.run_until_parked();
    assert!(setup.saved().iter().all(|session| session.is_archived));
    assert!(setup.app.read_with(cx, |app, _| app.selection.is_none()), "selecting ends after the action");
    let toast = setup.app.read_with(cx, |app, _| app.toasts.last().unwrap().clone());
    assert_eq!(toast.text.as_ref(), "2 chats archived");

    setup.app.update(cx, |app, cx| app.undo_archive(toast.id, cx));
    cx.run_until_parked();
    assert!(setup.saved().iter().all(|session| !session.is_archived), "Undo brings back all of them");
}

#[gpui_kit::test]
fn several_chats_are_deleted_after_one_question(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.app.update(cx, |app, cx| {
        app.select_session(&setup.ids[0], Pick::Toggle, cx);
        app.select_session(&setup.ids[1], Pick::Range, cx);
    });
    cx.run_until_parked();
    // Backspace in the sidebar asks first.
    cx.simulate_keystrokes("backspace");
    assert_eq!(setup.popup(cx), Some(SessionPopup::DeleteSelected));
    // Esc answers no, and the chats stay picked.
    cx.simulate_keystrokes("escape");
    assert_eq!(setup.popup(cx), None);
    assert_eq!(setup.saved().len(), 2);
    assert!(setup.app.read_with(cx, |app, _| app.selection.is_some()));

    setup.app.update(cx, |app, cx| app.ask_to_delete_selected(cx));
    cx.run_until_parked();
    setup.app.update(cx, |app, cx| app.delete_selected(cx));
    cx.run_until_parked();
    assert!(setup.saved().is_empty());
    assert!(setup.app.read_with(cx, |app, _| app.sessions.is_empty() && app.selection.is_none()));
    let toast = setup.app.read_with(cx, |app, _| app.toasts.last().unwrap().text.clone());
    assert_eq!(toast.as_ref(), "2 chats deleted");
}

#[gpui_kit::test]
fn a_click_with_the_main_key_picks_a_chat_and_esc_ends_it(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    let row = find_row(&setup, cx);
    let main_key = if cfg!(target_os = "macos") {
        Modifiers { platform: true, ..Modifiers::default() }
    } else {
        Modifiers { control: true, ..Modifiers::default() }
    };
    cx.simulate_click(row, main_key);
    cx.run_until_parked();
    let picked = |cx: &VisualTestContext| {
        setup
            .app
            .read_with(cx, |app, _| app.selection.as_ref().map(|selection| selection.roots(&app.sessions)))
    };
    assert_eq!(picked(cx), Some(vec![setup.ids[0].clone()]));

    // While picking, a plain click picks too, and does not open the chat.
    cx.simulate_click(row, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(picked(cx), None, "the second click took it out, and nothing is picked");

    cx.simulate_click(row, main_key);
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert_eq!(picked(cx), None);
}

#[gpui_kit::test]
fn a_working_chat_cannot_be_picked(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    setup.app.update(cx, |app, cx| {
        app.send("Work".into(), cx);
        // The task itself only starts when this test waits, and it never does.
        app.start_selection(&setup.ids[1], cx);
        assert!(app.selection.is_none());
        let toast = app.toasts.last().unwrap().text.clone();
        assert!(toast.contains("working"), "{toast}");
        // The other one can be picked.
        app.start_selection(&setup.ids[0], cx);
        assert!(app.selection.is_some());
        app.stop(cx);
    });
}

#[gpui_kit::test]
fn shift_f10_and_the_menu_key_open_the_menu_of_the_open_session(cx: &mut TestAppContext) {
    let (setup, cx) = open(cx);
    let menu = |setup: &Setup, cx: &VisualTestContext| match setup.popup(cx) {
        Some(SessionPopup::Menu { id, place }) if id == setup.ids[1] => Some(place),
        _ => None,
    };

    // Below the session's row in the sidebar, which is the first one: it is the newer.
    cx.simulate_keystrokes("shift-f10");
    let at_row = menu(&setup, cx).expect("Shift-F10 opens the menu");
    assert!(at_row.x < px(200.0) && at_row.y > px(60.0), "at the row: {at_row:?}");
    cx.simulate_keystrokes("shift-f10");
    assert_eq!(setup.popup(cx), None, "the same key closes it");

    cx.simulate_keystrokes("menu");
    assert_eq!(menu(&setup, cx), Some(at_row), "the context-menu key opens it too");
    cx.simulate_keystrokes("escape");

    // Without the sidebar, below the title in the header.
    setup.app.update(cx, |app, cx| app.save_preferences(|preferences| preferences.sidebar_open = false, cx));
    // Once the sidebar has slid away.
    wait(1000, cx);
    cx.simulate_keystrokes("shift-f10");
    let at_title = menu(&setup, cx).expect("it opens without the sidebar");
    assert!(at_title.y < px(80.0) && at_title != at_row, "below the title: {at_title:?}");
}
