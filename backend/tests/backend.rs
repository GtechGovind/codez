//! Story 6: control it from the app.

mod support;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use codez_backend::{
    Backend,
    domain::{Event, Settings},
    keys::Keys,
};
use support::{FakeAi, FakeReply, claude};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const MODEL: &str = "claude-opus-5-5";

/// A backend with a saved key and a fake AI. The key is deleted at the end.
struct Setup {
    home: TempDir,
    backend: Backend,
    _ai: FakeAi,
}

impl Setup {
    async fn new(name: &str, replies: Vec<FakeReply>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), test_keys(name));
        let ai = FakeAi::start(replies).await;
        backend.save_settings(&ai.settings(MODEL)).unwrap();
        backend.set_api_key(MODEL, "test-key").unwrap();
        Self { home, backend, _ai: ai }
    }

    fn new_session(&self) -> String {
        self.backend.create_session(self.home.path()).unwrap().id
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.backend.delete_api_key(MODEL).ok();
    }
}

/// A separate name in the credential store, so that tests never touch real keys.
fn test_keys(name: &str) -> Keys {
    Keys::new(&format!("codez-test-{name}-{}", std::process::id()))
}

async fn last_event(mut events: UnboundedReceiver<Event>) -> Event {
    let mut last = None;
    while let Some(event) = events.recv().await {
        last = Some(event);
    }
    last.unwrap()
}

async fn wait_for_command(events: &mut UnboundedReceiver<Event>) {
    while !matches!(events.recv().await.unwrap(), Event::ToolStarted { .. }) {}
}

#[tokio::test]
async fn a_task_runs_through_the_backend() {
    let setup = Setup::new("task", vec![claude("Looking.", &["ls"]), claude("All good.", &[])]).await;
    let id = setup.new_session();
    let events = setup.backend.send(&id, "Check the folder").unwrap();
    assert_eq!(last_event(events).await, Event::Done { text: "All good.".into() });

    let session = setup.backend.open_session(&id).unwrap();
    assert_eq!(session.info.title, "Check the folder");
    assert_eq!(session.messages.len(), 4);
    assert_eq!(setup.backend.list_sessions().unwrap(), [session.info]);
}

#[tokio::test]
async fn stop_kills_the_command_and_keeps_the_session() {
    let replies = vec![claude("Waiting.", &["sleep 4; echo alive > late.txt"]), claude("Hello.", &[])];
    let setup = Setup::new("stop", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Wait").unwrap();
    wait_for_command(&mut events).await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    let stopped = Instant::now();
    setup.backend.stop(&id);
    assert_eq!(last_event(events).await, Event::Stopped);
    assert!(stopped.elapsed() < Duration::from_secs(1));

    let events = setup.backend.send(&id, "Hi").unwrap();
    assert_eq!(last_event(events).await, Event::Done { text: "Hello.".into() });
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!setup.home.path().join("late.txt").exists());
}

#[tokio::test]
async fn one_task_per_session() {
    let replies = vec![claude("Waiting.", &["sleep 20"]), claude("Hello.", &[])];
    let setup = Setup::new("parallel", replies).await;
    let (busy, other) = (setup.new_session(), setup.new_session());
    let mut events = setup.backend.send(&busy, "Wait").unwrap();
    wait_for_command(&mut events).await;

    let error = setup.backend.send(&busy, "More").unwrap_err();
    assert!(error.to_string().contains("already working"));
    let other_events = setup.backend.send(&other, "Hi").unwrap();
    assert_eq!(last_event(other_events).await, Event::Done { text: "Hello.".into() });

    setup.backend.stop(&busy);
    assert_eq!(last_event(events).await, Event::Stopped);
}

#[test]
fn settings_are_kept() {
    let home = tempfile::tempdir().unwrap();
    let settings = Settings { model: "gpt-6-sol".into(), command_timeout_s: 5, ..Settings::default() };
    let backend = Backend::new(home.path(), test_keys("settings"));
    assert_eq!(backend.settings().unwrap(), Settings::default());
    backend.save_settings(&settings).unwrap();
    assert_eq!(Backend::new(home.path(), test_keys("settings")).settings().unwrap(), settings);
}

#[test]
fn wrong_settings_are_refused() {
    let home = tempfile::tempdir().unwrap();
    let backend = Backend::new(home.path(), test_keys("wrong"));
    let wrong = [
        Settings { model: " ".into(), ..Settings::default() },
        Settings { command_timeout_s: 0, ..Settings::default() },
        Settings { output_limit: 0, ..Settings::default() },
        Settings { endpoint: Some("localhost:8000".into()), ..Settings::default() },
    ];
    for settings in wrong {
        assert!(backend.save_settings(&settings).is_err(), "accepted {settings:?}");
    }
    assert_eq!(backend.settings().unwrap(), Settings::default());
}

#[tokio::test]
async fn keys_live_in_the_credential_store() {
    let setup = Setup::new("keys", vec![claude("Hi.", &[])]).await;
    setup.backend.set_api_key(MODEL, "very-secret-key").unwrap();
    assert!(setup.backend.has_api_key("claude-sonnet-5-5").unwrap(), "same provider, same key");

    let id = setup.new_session();
    last_event(setup.backend.send(&id, "Hi").unwrap()).await;
    for file in files_in(setup.home.path()) {
        let text = fs::read(&file).unwrap();
        assert!(!String::from_utf8_lossy(&text).contains("very-secret-key"), "key found in {file:?}");
    }

    setup.backend.delete_api_key(MODEL).unwrap();
    assert!(!setup.backend.has_api_key(MODEL).unwrap());
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    paths.flat_map(|path| if path.is_dir() { files_in(&path) } else { vec![path] }).collect()
}
