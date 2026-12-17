//! Story 3: keep my sessions.

use std::{fs, path::Path, time::Duration};

use codez_backend::{
    domain::{Message, Tokens},
    session::SessionStore,
};
use tempfile::TempDir;

/// A temporary home folder with a store in it.
fn new_store() -> (TempDir, SessionStore) {
    let home = tempfile::tempdir().unwrap();
    let store = SessionStore::new(home.path().join("sessions"));
    (home, store)
}

#[test]
fn a_saved_session_opens_unchanged() {
    let (home, store) = new_store();
    let mut session = store.create(home.path()).unwrap();
    session.add_user_message("Fix the bug\nin main.rs");
    session.transcript.push(Message::Output { call_id: "1".into(), text: "ok".into() });
    session.info.usage.add_turn(Tokens { input: 10, output: 5, ..Tokens::default() }, Some(0.1));
    session.save().unwrap();

    let opened = store.open(&session.info.id).unwrap();
    assert_eq!(opened.info, session.info);
    assert_eq!(opened.transcript.messages(), session.transcript.messages());
    assert!(!opened.transcript.is_on_trial());
}

#[test]
fn the_folder_must_exist() {
    let (_home, store) = new_store();
    let error = store.create(Path::new("no/such/folder")).err().unwrap();
    assert!(error.to_string().contains("is not a folder"));
}

#[test]
fn lists_the_last_used_session_first() {
    let (home, store) = new_store();
    assert!(store.list().unwrap().is_empty());
    let mut first = store.create(home.path()).unwrap();
    let mut second = store.create(home.path()).unwrap();
    for (session, text) in [(&mut second, "Second"), (&mut first, "First\nmore text")] {
        std::thread::sleep(Duration::from_millis(5));
        session.add_user_message(text);
        session.save().unwrap();
    }
    let titles: Vec<String> = store.list().unwrap().into_iter().map(|session| session.title).collect();
    assert_eq!(titles, ["First", "Second"]);
}

#[test]
fn a_damaged_session_does_not_hide_the_others() {
    let (home, store) = new_store();
    let damaged = store.create(home.path()).unwrap();
    let good = store.create(home.path()).unwrap();
    let file = home.path().join("sessions").join(&damaged.info.id).join("session.json");
    fs::write(file, "{ broken").unwrap();

    assert_eq!(store.list().unwrap(), [good.info]);
}

#[test]
fn opening_an_unknown_session_fails() {
    let (_home, store) = new_store();
    let error = store.open("123").err().unwrap();
    assert!(error.to_string().contains("could not open session 123"));
}
