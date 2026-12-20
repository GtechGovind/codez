//! Story 6: control it from the app.

mod support;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use codez_backend::{
    Backend,
    domain::{CustomProvider, Event, Message, SessionInfo, Settings, TaskEnd},
};
use support::{FakeAi, FakeReply, anthropic, error, model_list, openai_with_cost, test_keys};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const MODEL: &str = "claude-opus-5-5";

/// A backend with a saved key and a fake AI.
struct Setup {
    home: TempDir,
    backend: Backend,
    ai: FakeAi,
}

impl Setup {
    async fn new(name: &str, replies: Vec<FakeReply>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), test_keys(name));
        let ai = FakeAi::start(replies).await;
        backend.save_settings(&ai.settings(MODEL)).unwrap();
        backend.set_api_key(MODEL, "test-key").unwrap();
        Self { home, backend, ai }
    }

    /// Sends a message and waits for the last event.
    async fn run(&self, id: &str, text: &str) -> Event {
        last_event(self.backend.send(id, text).unwrap()).await
    }

    /// As it is on disk.
    fn info(&self, id: &str) -> SessionInfo {
        let sessions = self.backend.list_sessions().unwrap();
        sessions.into_iter().find(|session| session.id == id).unwrap()
    }

    fn new_session(&self) -> String {
        self.backend.create_session(self.home.path()).unwrap().id
    }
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
    let setup = Setup::new("task", vec![anthropic("Looking.", &["ls"]), anthropic("All good.", &[])]).await;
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
    let replies = vec![anthropic("Waiting.", &["sleep 4; echo alive > late.txt"]), anthropic("Hello.", &[])];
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
    let replies = vec![anthropic("Waiting.", &["sleep 20"]), anthropic("Hello.", &[])];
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
    let setup = Setup::new("keys", vec![anthropic("Hi.", &[])]).await;
    setup.backend.set_api_key(MODEL, "very-secret-key").unwrap();
    assert!(setup.backend.has_api_key("claude-sonnet-5-5").unwrap(), "same provider, same key");

    let id = setup.new_session();
    last_event(setup.backend.send(&id, "Hi").unwrap()).await;
    for file in files_in(setup.home.path()) {
        // A file saved meanwhile is written next to its place and moved there, so it can be gone already.
        let Ok(text) = fs::read(&file) else { continue };
        assert!(!String::from_utf8_lossy(&text).contains("very-secret-key"), "key found in {file:?}");
    }

    setup.backend.delete_api_key(MODEL).unwrap();
    assert!(!setup.backend.has_api_key(MODEL).unwrap());
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    paths.flat_map(|path| if path.is_dir() { files_in(&path) } else { vec![path] }).collect()
}

#[tokio::test]
async fn a_stopped_command_keeps_its_output() {
    let replies = vec![anthropic("Working.", &["echo hello; sleep 20", "echo never"]), anthropic("Ok.", &[])];
    let setup = Setup::new("stopped-output", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Go").unwrap();
    while !matches!(events.recv().await.unwrap(), Event::ToolOutput { .. }) {}
    setup.backend.stop(&id);

    let Event::ToolFinished { output, .. } = events.recv().await.unwrap() else { panic!("not finished") };
    assert!(output.starts_with("hello\n[stopped by the user, "), "{output}");
    assert_eq!(last_event(events).await, Event::Stopped);

    // The AI hears about both commands.
    setup.run(&id, "And now?").await;
    let request = setup.ai.requests()[1]["messages"].to_string();
    assert!(request.contains("hello\\n[stopped by the user, "));
    assert!(request.contains("[stopped by the user before this command ran]"));
    assert_eq!(setup.info(&id).usage.commands, 1);
}

#[tokio::test]
async fn a_task_that_waits_for_the_ai_can_be_stopped() {
    // The server is busy, so the task waits before it tries again.
    let setup = Setup::new("stop-waiting", vec![error(529, "overloaded")]).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Go").unwrap();
    while !matches!(events.recv().await.unwrap(), Event::Retrying { .. }) {}
    setup.backend.stop(&id);
    assert_eq!(last_event(events).await, Event::Stopped);
    assert!(matches!(setup.info(&id).last_task, Some(TaskEnd::Stopped { .. })));
}

#[tokio::test]
async fn the_end_of_the_last_task_is_kept() {
    let replies = vec![
        anthropic("One.", &[]),
        anthropic("Looking.", &["sleep 1", "echo a"]),
        anthropic("Two.", &[]),
        error(401, "wrong key"),
    ];
    let setup = Setup::new("last-task", replies).await;
    let id = setup.new_session();
    assert_eq!(setup.info(&id).last_task, None);
    setup.run(&id, "One").await;

    let mut events = setup.backend.send(&id, "Two").unwrap();
    wait_for_command(&mut events).await;
    assert_eq!(setup.info(&id).last_task, None, "a task runs");
    last_event(events).await;

    // Only what the second task took.
    let after = setup.info(&id);
    let Some(TaskEnd::Done { seconds, commands, tokens, reported_cost_usd, asks }) = after.last_task else {
        panic!("{:?}", after.last_task)
    };
    assert!((1.0..5.0).contains(&seconds), "{seconds}");
    assert_eq!((commands, tokens), (2, 2 * 1350));
    assert_eq!((reported_cost_usd, asks), (None, false));

    setup.run(&id, "Three").await;
    let Some(TaskEnd::Failed { message }) = setup.info(&id).last_task else { panic!("not failed") };
    assert!(message.contains("wrong key"));
}

#[tokio::test]
async fn each_session_keeps_its_model() {
    let setup = Setup::new("models", vec![anthropic("Hi.", &[]), anthropic("Hi.", &[])]).await;
    let (first, second) = (setup.new_session(), setup.new_session());
    let settings = Settings { model: "gpt-6-sol".into(), ..setup.backend.settings().unwrap() };
    setup.backend.save_settings(&settings).unwrap();
    setup.backend.set_session_model(&second, " claude-sonnet-5-5 ").unwrap();
    setup.run(&first, "Hi").await;
    setup.run(&second, "Hi").await;

    let models: Vec<_> = setup.ai.requests().iter().map(|request| request["model"].clone()).collect();
    assert_eq!(models, [MODEL, "claude-sonnet-5-5"]);
    assert_eq!(setup.info(&setup.new_session()).model.as_deref(), Some("gpt-6-sol"));
    for wrong in [" ", "nobody::any"] {
        assert!(setup.backend.set_session_model(&first, wrong).is_err());
    }
    assert_eq!(setup.info(&first).model.as_deref(), Some(MODEL));
}

#[tokio::test]
async fn a_change_during_a_task_is_not_lost() {
    let replies =
        vec![anthropic("Waiting.", &["sleep 1"]), anthropic("Again.", &["true"]), anthropic("Done.", &[])];
    let setup = Setup::new("change", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "First words").unwrap();
    wait_for_command(&mut events).await;
    setup.backend.rename_session(&id, "  My \n name ").unwrap();
    setup.backend.set_session_model(&id, "claude-sonnet-5-5").unwrap();
    setup.backend.pin_session(&id, true).unwrap();
    setup.backend.archive_session(&id, true).unwrap();
    last_event(events).await;

    let info = setup.info(&id);
    assert_eq!((info.title.as_str(), info.usage.turns), ("My name", 3));
    assert_eq!(info.model.as_deref(), Some("claude-sonnet-5-5"));
    assert!(info.is_pinned && info.is_archived);
    assert_eq!(setup.ai.requests()[2]["model"], MODEL, "the new model is for the next task");
}

#[tokio::test]
async fn marks_do_not_move_a_session() {
    let setup = Setup::new("marks", vec![]).await;
    let id = setup.new_session();
    let before = setup.info(&id);
    tokio::time::sleep(Duration::from_millis(10)).await;
    setup.backend.rename_session(&id, "Name").unwrap();
    setup.backend.pin_session(&id, true).unwrap();
    setup.backend.archive_session(&id, true).unwrap();
    setup.backend.archive_session(&id, false).unwrap();
    assert!(setup.backend.rename_session(&id, " ").is_err());
    assert_eq!(setup.info(&id), SessionInfo { title: "Name".into(), is_pinned: true, ..before });
}

#[tokio::test]
async fn a_copy_stands_alone() {
    let replies = vec![
        anthropic("Counting.", &["seq 1 5000"]),
        anthropic("Done.", &[]),
        anthropic("Counting.", &["seq 5000 9999"]),
        anthropic("Done.", &[]),
    ];
    let setup = Setup::new("copy", replies).await;
    let settings = Settings { output_limit: 100, ..setup.backend.settings().unwrap() };
    setup.backend.save_settings(&settings).unwrap();
    let id = setup.new_session();
    setup.run(&id, "Count").await;
    let copy = setup.backend.duplicate_session(&id).unwrap();
    setup.backend.delete_session(&id).unwrap();

    assert_eq!((copy.title.as_str(), copy.usage.turns), ("Copy of Count", 0));
    assert!(matches!(copy.last_task, Some(TaskEnd::Done { .. })), "the copy shows how the task ended");
    assert_eq!(copy.model.as_deref(), Some(MODEL));
    setup.run(&copy.id, "Count on").await;
    let request = setup.ai.requests()[2].to_string();
    assert!(request.contains("Counting.") && !request.contains("signed"), "reasoning fits one session only");

    // Each output has its own file, also the ones from before the copy.
    let messages = setup.backend.open_session(&copy.id).unwrap().messages;
    let full = messages.iter().filter_map(|message| match message {
        Message::Output { text, .. } => Some(setup.backend.full_output(&copy.id, text).unwrap().unwrap()),
        _ => None,
    });
    let full: Vec<String> = full.collect();
    assert!(full[0].starts_with("1\n2\n") && full[0].ends_with("\n5000"));
    assert!(full[1].starts_with("5000\n") && full[1].ends_with("\n9999"));
}

#[tokio::test]
async fn a_session_is_deleted_for_good() {
    let setup = Setup::new("delete", vec![anthropic("Waiting.", &["sleep 20"])]).await;
    let (id, other) = (setup.new_session(), setup.new_session());
    let mut events = setup.backend.send(&id, "Wait").unwrap();
    wait_for_command(&mut events).await;
    let problem = setup.backend.delete_session(&id).unwrap_err();
    assert!(problem.to_string().contains("stop the task first"));

    setup.backend.stop(&id);
    last_event(events).await;
    setup.backend.delete_session(&id).unwrap();
    assert_eq!(setup.backend.list_sessions().unwrap().len(), 1);
    assert!(!setup.home.path().join("sessions").join(&id).exists());
    assert!(setup.backend.open_session(&other).is_ok());
    assert!(setup.backend.delete_session(&id).is_err());
}

#[tokio::test]
async fn a_wrong_id_never_leaves_the_sessions_folder() {
    let setup = Setup::new("ids", vec![]).await;
    setup.new_session();
    // Looks like a session, but is outside.
    let outside = setup.home.path().join("outside");
    fs::create_dir_all(outside.join("outputs")).unwrap();
    fs::write(outside.join("session.json"), "{}").unwrap();

    let absolute = outside.display().to_string();
    for id in ["", ".", "..", "../outside", "..\\outside", "x/../../outside", &absolute] {
        let backend = &setup.backend;
        assert!(backend.delete_session(id).is_err(), "deleted {id:?}");
        assert!(backend.open_session(id).is_err());
        assert!(backend.rename_session(id, "x").is_err());
        assert!(backend.duplicate_session(id).is_err());
        assert!(backend.full_output(id, "x").is_err());
        assert!(backend.send(id, "x").is_err());
    }
    assert!(outside.join("session.json").exists());
    assert_eq!(setup.backend.list_sessions().unwrap().len(), 1);
}

#[tokio::test]
async fn sessions_are_found_by_title_and_messages() {
    let replies = vec![anthropic("The Parser is broken.", &["echo secret-output"]), anthropic("Fixed.", &[])];
    let setup = Setup::new("search", replies).await;
    let (first, second) = (setup.new_session(), setup.new_session());
    setup.run(&first, "Look at this").await;
    setup.backend.rename_session(&second, "Parser work").unwrap();

    let find = |text: &str| -> Vec<(String, String)> {
        let hits = setup.backend.search_sessions(text).unwrap();
        hits.into_iter().map(|hit| (hit.session_id, hit.snippet)).collect()
    };
    let by_message = (first.clone(), "The Parser is broken.".into());
    assert_eq!(find("parser"), [by_message, (second, String::new())]);
    assert_eq!(find("echo secret"), [(first, "echo secret-output".into())]);
    assert!(find("[exit 0").is_empty(), "outputs are not searched");
    assert!(find(" ").is_empty());
}

#[tokio::test]
async fn a_conversation_is_written_as_markdown() {
    let setup =
        Setup::new("markdown", vec![anthropic("Looking.", &["echo hi"]), anthropic("All good.", &[])]).await;
    let id = setup.new_session();
    setup.run(&id, "Check it").await;
    let text = setup.backend.session_as_markdown(&id).unwrap();
    assert!(
        text.starts_with(
            "# Check it\n\n## User\n\nCheck it\n\n## Codez\n\nLooking.\n\n```bash\necho hi\n```"
        )
    );
    assert!(text.ends_with("All good.\n") && !text.contains("[codez]"));
}

/// A provider that the user added: its models are loaded, it is saved, used, and removed again.
#[tokio::test]
async fn a_custom_provider_works_from_its_models_to_its_removal() {
    let home = tempfile::tempdir().unwrap();
    let backend = Backend::new(home.path(), test_keys("custom"));
    let reply = openai_with_cost("Hello.", None, Some(0.02));
    let ai = FakeAi::start(vec![model_list(&["qwen-max", "llama"]), reply]).await;
    let office = CustomProvider {
        id: CustomProvider::new_id("Office", &[]),
        name: "Office".into(),
        address: ai.url.clone(),
        models_url: format!("{}/models", ai.url),
        models: vec!["qwen-max".into()],
    };

    let found = backend.find_models(&office, Some("office-key")).await.unwrap();
    assert_eq!(found.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(), ["qwen-max", "llama"]);
    backend.save_provider(office.clone(), Some("office-key"), Some(found.clone())).unwrap();
    assert_eq!(backend.models()[&office.id].models, found);
    assert_eq!(backend.settings().unwrap().custom_providers, std::slice::from_ref(&office));
    for file in files_in(home.path()) {
        assert!(!fs::read_to_string(&file).unwrap().contains("office-key"), "key found in {file:?}");
    }

    let id = backend.create_session(home.path()).unwrap().id;
    backend.set_session_model(&id, "custom.office::qwen-max").unwrap();
    let end = last_event(backend.send(&id, "Hi").unwrap()).await;
    assert_eq!(end, Event::Done { text: "Hello.".into() });
    let requests = ai.requests();
    assert_eq!(requests[0]["get"], "/v1/models");
    assert_eq!(requests[0]["authorization"], "bearer office-key");
    assert_eq!(requests[1]["model"], "qwen-max", "the whole name is sent");
    let info = backend.open_session(&id).unwrap().info;
    assert!(matches!(info.last_task, Some(TaskEnd::Done { reported_cost_usd: Some(0.02), .. })));
    assert_eq!(info.usage.by_model["custom.office::qwen-max"].reported_cost_usd, Some(0.02));

    backend.remove_provider(&office.id).unwrap();
    assert!(!backend.has_api_key("custom.office::any").unwrap());
    let error = backend.send(&id, "Hi").unwrap_err().to_string();
    assert!(error.contains("was removed"), "{error}");
}

#[tokio::test]
async fn a_models_endpoint_that_fails_says_why() {
    let home = tempfile::tempdir().unwrap();
    let backend = Backend::new(home.path(), test_keys("custom-fails"));
    let replies = vec![error(404, "no"), error(401, "no"), model_list(&[])];
    let ai = FakeAi::start(replies).await;
    let office = CustomProvider {
        id: "custom.office".into(),
        name: "Office".into(),
        address: ai.url.clone(),
        models_url: format!("{}/models", ai.url),
        models: Vec::new(),
    };
    for reason in ["404", "refused the API key", "empty list"] {
        let error = backend.find_models(&office, Some("key")).await.unwrap_err();
        assert!(format!("{error:#}").contains(reason), "{error:#}");
    }
    assert!(backend.settings().unwrap().custom_providers.is_empty(), "nothing is saved");
}

/// A key that belongs to the user's own address must not go to the provider's public one.
#[tokio::test]
async fn no_models_are_loaded_while_an_old_custom_address_is_set() {
    let setup = Setup::new("old-address", Vec::new()).await;
    assert!(setup.backend.load_models("anthropic").await.is_err());
    assert_eq!(setup.backend.balance("open_router").await.unwrap(), None);
    assert!(setup.ai.requests().is_empty());
}
