//! Stories 11, 12 and 13: pictures, files and messages sent while a task runs.

mod support;

use std::{io::Cursor, sync::Arc, time::Duration};

use codez_backend::{
    Backend,
    domain::{Attached, Attachment, Event, Message, Picture, Prompt},
};
use serde_json::Value;
use support::{FakeAi, FakeReply, anthropic, error, test_keys};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const MODEL: &str = "claude-opus-5-5";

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
        // These tests are not about the plan: their commands run without one.
        backend
            .save_settings(&codez_backend::domain::Settings { plan_first: false, ..ai.settings(MODEL) })
            .unwrap();
        backend.set_api_key(MODEL, "test-key").unwrap();
        Self { home, backend, ai }
    }

    fn new_session(&self) -> String {
        self.backend.create_session(self.home.path()).unwrap().id
    }

    /// The messages of the last request, as one text, in order.
    fn last_request(&self) -> String {
        let requests = self.ai.requests();
        requests.last().unwrap()["messages"].to_string()
    }
}

async fn all_events(mut events: UnboundedReceiver<Event>) -> Vec<Event> {
    let mut all = Vec::new();
    while let Some(event) = events.recv().await {
        all.push(event);
    }
    all
}

async fn wait_for_command(events: &mut UnboundedReceiver<Event>) {
    while !matches!(events.recv().await.unwrap(), Event::ToolStarted { .. }) {}
}

fn png(width: u32, height: u32) -> Picture {
    let image = image::DynamicImage::new_rgb8(width, height);
    let mut bytes = Vec::new();
    image.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    Picture { mime: "image/png", bytes: Arc::from(bytes), width, height }
}

fn reads(events: &[Event]) -> Vec<Vec<u64>> {
    let reads = events.iter().filter_map(|event| match event {
        Event::MessagesRead { ids } => Some(ids.clone()),
        _ => None,
    });
    reads.collect()
}

// ---- Story 13: send while it works ----

#[tokio::test]
async fn a_waiting_message_is_read_at_the_next_step() {
    let replies = vec![anthropic("Working.", &["sleep 1"]), anthropic("Both done.", &[])];
    let setup = Setup::new("waiting-read", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Change it").unwrap();
    wait_for_command(&mut events).await;

    let first = setup.backend.add_to_task(&id, "also add a test").unwrap();
    let second = setup.backend.add_to_task(&id, "and docs").unwrap();
    let events = all_events(events).await;

    assert_eq!(reads(&events), [vec![first, second]], "read once, in order");
    assert_eq!(events.last(), Some(&Event::Done { text: "Both done.".into() }));
    let request = setup.last_request();
    let (output, test, docs) = (
        request.find("tool_result").unwrap(),
        request.find("also add a test").unwrap(),
        request.find("and docs").unwrap(),
    );
    assert!(output < test && test < docs, "after the command's output, in order: {request}");
    assert_eq!(setup.ai.requests().len(), 2, "the command ended first, then one request");
}

#[tokio::test]
async fn a_message_sent_with_the_final_answer_goes_on_with_the_task() {
    let replies =
        vec![anthropic("First.", &[]).after(Duration::from_millis(1500)), anthropic("Second.", &[])];
    let setup = Setup::new("waiting-final", replies).await;
    let id = setup.new_session();
    let events = setup.backend.send(&id, "Go").unwrap();
    // Sent while the AI writes its final answer: after its request, not after a fixed time, which a busy
    // machine can stretch past the answer.
    for _ in 0..500 {
        if !setup.ai.requests().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let added = setup.backend.add_to_task(&id, "one more thing").unwrap();
    let events = all_events(events).await;

    assert_eq!(reads(&events), [vec![added]]);
    let ends: Vec<_> = events.iter().filter(|event| matches!(event, Event::Done { .. })).collect();
    assert_eq!(ends, [&Event::Done { text: "Second.".into() }], "one task, one end");
    assert!(setup.last_request().contains("one more thing"));
    assert!(!setup.backend.is_working(&id));
}

#[tokio::test]
async fn stopping_drops_waiting_messages() {
    let replies = vec![anthropic("Working.", &["sleep 10"])];
    let setup = Setup::new("waiting-stop", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Go").unwrap();
    wait_for_command(&mut events).await;
    setup.backend.add_to_task(&id, "never read").unwrap();

    setup.backend.stop(&id);
    assert!(setup.backend.add_to_task(&id, "too late").is_err(), "a stopping task takes nothing more");
    let events = all_events(events).await;

    assert!(reads(&events).is_empty());
    assert_eq!(events.last(), Some(&Event::Stopped));
    let details = setup.backend.open_session(&id).unwrap();
    assert!(!serde_json::to_string(&details.messages).unwrap().contains("never read"));
}

#[tokio::test]
async fn a_waiting_message_can_be_taken_back() {
    let replies = vec![anthropic("Working.", &["sleep 1"]), anthropic("Done.", &[])];
    let setup = Setup::new("waiting-back", replies).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Go").unwrap();
    wait_for_command(&mut events).await;

    let added = setup.backend.add_to_task(&id, "forget this").unwrap();
    assert!(setup.backend.take_back(&id, added));
    assert!(!setup.backend.take_back(&id, added), "only once");
    let events = all_events(events).await;

    assert!(reads(&events).is_empty());
    assert!(!setup.last_request().contains("forget this"));
}

#[tokio::test]
async fn a_message_needs_a_running_task() {
    let setup = Setup::new("waiting-none", vec![]).await;
    let id = setup.new_session();
    let error = setup.backend.add_to_task(&id, "Hi").unwrap_err();
    assert!(error.to_string().contains("no task is running"));
}

// ---- Story 11: pictures ----

#[tokio::test]
async fn a_picture_reaches_the_ai_and_stays() {
    let setup = Setup::new("picture", vec![anthropic("A red square.", &[])]).await;
    let id = setup.new_session();
    let prompt = Prompt { text: String::new(), attachments: vec![Attachment::Picture(png(16, 16))] };
    let events = all_events(setup.backend.send(&id, prompt).unwrap()).await;
    assert_eq!(events.last(), Some(&Event::Done { text: "A red square.".into() }));

    let content = &setup.ai.requests()[0]["messages"][0]["content"];
    let kinds: Vec<&str> =
        content.as_array().unwrap().iter().filter_map(|part| part["type"].as_str()).collect();
    assert_eq!(kinds, ["image"], "one picture and no text: {content}");
    assert_eq!(content[0]["source"]["media_type"], Value::from("image/png"));

    let details = setup.backend.open_session(&id).unwrap();
    let Message::User { attached, .. } = &details.messages[0] else { panic!() };
    let [Attached::Picture { file }] = attached.as_slice() else { panic!("{attached:?}") };
    assert!(setup.backend.attachments_folder(&id).unwrap().join(file).is_file());
    assert_eq!(details.info.title, "Picture", "named after the picture");
}

#[tokio::test]
async fn at_most_ten_pictures() {
    let setup = Setup::new("pictures", vec![]).await;
    let id = setup.new_session();
    let attachments = (0..11).map(|size| Attachment::Picture(png(4 + size, 4))).collect();
    let error = setup.backend.send(&id, Prompt { text: "Look".into(), attachments }).unwrap_err();
    assert!(error.to_string().contains("at most 10 pictures"));
    assert!(!setup.backend.is_working(&id));
}

// ---- Story 12: files and context ----

#[tokio::test]
async fn files_pastes_and_pages_reach_the_ai_marked() {
    let setup = Setup::new("files", vec![anthropic("Read them.", &[])]).await;
    std::fs::write(setup.home.path().join("main.rs"), "fn main() {}").unwrap();
    let id = setup.new_session();
    let attachments = vec![
        Attachment::Path(setup.home.path().join("main.rs")),
        Attachment::Paste("a\nb".into()),
        Attachment::Page { url: "https://example.com".into(), text: "Example".into() },
    ];
    let prompt = Prompt { text: "What does this do?".into(), attachments };
    all_events(setup.backend.send(&id, prompt).unwrap()).await;

    let request = setup.last_request();
    for part in [
        "What does this do?",
        r#"<file path=\"main.rs\">\nfn main() {}\n</file>"#,
        r#"<pasted>\na\nb\n</pasted>"#,
        r#"<page url=\"https://example.com\">\nExample\n</page>"#,
    ] {
        assert!(request.contains(part), "{part} in {request}");
    }
}

#[tokio::test]
async fn a_file_that_is_gone_is_not_sent() {
    let setup = Setup::new("files-gone", vec![]).await;
    let id = setup.new_session();
    let prompt = Prompt { text: "Look".into(), attachments: vec![Attachment::Path("gone.rs".into())] };
    let error = setup.backend.send(&id, prompt).unwrap_err();
    assert!(error.to_string().contains("gone.rs is gone"), "{error:#}");
    assert!(!setup.backend.is_working(&id), "the session is free again");
}

#[test]
fn an_old_transcript_still_loads() {
    let old: Message = serde_json::from_str(r#"{"role":"user","text":"Hi"}"#).unwrap();
    assert_eq!(old, Message::user("Hi"));
    assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"role":"user","text":"Hi"}"#, "stays small");
}

// ---- Try again ----

#[tokio::test]
async fn try_again_goes_on_without_a_new_message() {
    let replies = vec![error(400, "bad request"), anthropic("Again.", &[])];
    let setup = Setup::new("retry", replies).await;
    let id = setup.new_session();
    let events = all_events(setup.backend.send(&id, "Fix the build").unwrap()).await;
    assert!(matches!(events.last(), Some(Event::Failed { .. })), "{events:?}");

    let events = all_events(setup.backend.retry(&id).unwrap()).await;
    assert!(matches!(events.last(), Some(Event::Done { .. })), "{events:?}");
    let request = setup.last_request();
    assert_eq!(request.matches("Fix the build").count(), 1, "the message is not sent twice");
    assert!(!request.contains("Continue"));
    let error = setup.backend.retry(&id).unwrap_err();
    assert!(error.to_string().contains("already answered"), "nothing to go on with after the answer");
    let fresh = setup.new_session();
    assert!(setup.backend.retry(&fresh).is_err(), "nothing to try again");
}
