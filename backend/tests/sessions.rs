//! Story 3: keep my sessions.

use std::{fs, path::Path, time::Duration};

use codez_backend::{
    domain::{AssistantMessage, Message, ModelUsage, Tokens, Usage},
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
    session.add_user_message(Message::user("Fix the bug\nin main.rs"));
    session.transcript.push(Message::Output { call_id: "1".into(), text: "ok".into() });
    session.info.usage.add_turn(
        "some-model",
        Tokens { input: 10, output: 5, ..Tokens::default() },
        Some(0.1),
    );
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
        session.add_user_message(Message::user(text));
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

#[test]
fn a_session_of_an_older_version_opens() {
    let (home, store) = new_store();
    let mut session = store.create(home.path()).unwrap();
    session.add_user_message(Message::user("Hi"));
    let reply = AssistantMessage { model: "gpt-6-sol".into(), text: "Hello.".into(), ..Default::default() };
    session.transcript.push(Message::Assistant(reply));
    session.save().unwrap();
    let folder = home.path().join("sessions").join(&session.info.id);
    let old = r#"{ "id": "ID", "folder": "/work", "title": "Hi", "created_at": 1, "updated_at": 2, "usage": {
        "turns": 1, "context_tokens": 5, "input_tokens": 4, "cached_tokens": 0, "output_tokens": 1,
        "cost_usd": 0.5, "seconds": 2.0 } }"#;
    fs::write(folder.join("session.json"), old.replace("ID", &session.info.id)).unwrap();

    assert_eq!(store.list().unwrap()[0].model, None);
    let opened = store.open(&session.info.id).unwrap();
    assert_eq!(opened.info.model.as_deref(), Some("gpt-6-sol"), "the model of the last reply");
    assert_eq!(opened.info.usage.seconds, 2.0);
    assert_eq!(opened.info.usage.reported_cost_usd, None, "the old cost was worked out, not reported");
}

#[test]
fn each_model_has_its_own_usage() {
    let mut usage = Usage::default();
    let tokens = Tokens { input: 10, cached: 4, output: 5, ..Tokens::default() };
    usage.add_turn("a", tokens, Some(0.5));
    usage.add_turn("a", tokens, Some(0.5));
    usage.add_turn("b", tokens, None);

    let a =
        ModelUsage { input_tokens: 20, cached_tokens: 8, output_tokens: 10, reported_cost_usd: Some(1.0) };
    let b = ModelUsage { input_tokens: 10, cached_tokens: 4, output_tokens: 5, reported_cost_usd: None };
    assert_eq!(usage.by_model, [("a".into(), a), ("b".into(), b)].into());
    assert_eq!((usage.input_tokens, usage.reported_cost_usd), (30, Some(1.0)));
}

#[test]
fn a_copied_session_folder_is_left_out() {
    let (home, store) = new_store();
    let session = store.create(home.path()).unwrap();
    let sessions = home.path().join("sessions");
    let copy = sessions.join(format!("{} (1)", session.info.id));
    fs::create_dir(&copy).unwrap();
    for file in ["session.json", "transcript.json", "last_good.json"] {
        let _ = fs::copy(sessions.join(&session.info.id).join(file), copy.join(file));
    }
    assert_eq!(store.list().unwrap().len(), 1);
}
