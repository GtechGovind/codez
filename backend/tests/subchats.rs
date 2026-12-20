//! Story 9: run agents in parallel.

mod support;

use codez_backend::{
    Backend,
    domain::{Event, Message},
};
use serde_json::{Value, json};
use support::{FakeAi, FakeReply, anthropic, anthropic_calls, test_keys};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedReceiver;

const MODEL: &str = "claude-opus-5-5";
const PARENT: usize = 0;
const SUBCHAT: usize = 1;

/// A request of a subchat goes to its own queue.
fn route(request: &Value) -> usize {
    match request.to_string().contains("You are a subchat") {
        true => SUBCHAT,
        false => PARENT,
    }
}

struct Setup {
    home: TempDir,
    backend: Backend,
    ai: FakeAi,
}

impl Setup {
    async fn new(name: &str, parent: Vec<FakeReply>, subchat: Vec<FakeReply>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), test_keys(name));
        let ai = FakeAi::routed(route, vec![parent, subchat]).await;
        backend.save_settings(&ai.settings(MODEL)).unwrap();
        backend.set_api_key(MODEL, "test-key").unwrap();
        Self { home, backend, ai }
    }

    fn new_session(&self) -> String {
        self.backend.create_session(self.home.path()).unwrap().id
    }

    /// The outputs of the parent's tool calls, in order.
    fn outputs(&self, id: &str) -> Vec<String> {
        let messages = self.backend.open_session(id).unwrap().messages;
        let outputs = messages.into_iter().filter_map(|message| match message {
            Message::Output { text, .. } => Some(text),
            _ => None,
        });
        outputs.collect()
    }

    /// The requests of the parent, or of the subchats.
    fn requests(&self, queue: usize) -> Vec<Value> {
        self.ai.requests().into_iter().filter(|request| route(request) == queue).collect()
    }
}

fn agent(input: Value) -> (&'static str, Value) {
    ("agent", input)
}

/// All events, until the parent and all of its subchats have ended.
async fn all_events(mut events: UnboundedReceiver<Event>) -> Vec<Event> {
    let mut all = Vec::new();
    while let Some(event) = events.recv().await {
        all.push(event);
    }
    all
}

/// The last events of the parent and of each subchat.
fn ends(events: &[Event]) -> (Option<&Event>, Vec<&Event>) {
    let is_end = |event: &&Event| matches!(event, Event::Done { .. } | Event::Stopped | Event::Failed { .. });
    let parent = events.iter().rfind(is_end);
    let subchats = events.iter().filter_map(|event| match event {
        Event::Subchat { event, .. } => Some(event.as_ref()),
        _ => None,
    });
    (parent, subchats.filter(is_end).collect())
}

/// The parent starts one subchat, waits for it, and answers.
async fn one_subchat(name: &str) -> (Setup, String, Vec<Event>) {
    one_subchat_answering(name, "Wrote the README.").await
}

async fn one_subchat_answering(name: &str, answer: &str) -> (Setup, String, Vec<Event>) {
    let parent = vec![
        anthropic_calls(
            "",
            &[agent(json!({ "action": "start", "name": "Docs", "prompt": "Write the docs" }))],
        ),
        anthropic_calls("", &[agent(json!({ "action": "wait" }))]),
        anthropic("All done.", &[]),
    ];
    let setup = Setup::new(name, parent, vec![anthropic(answer, &[])]).await;
    let id = setup.new_session();
    let events = all_events(setup.backend.send(&id, "Document it").unwrap()).await;
    (setup, id, events)
}

#[tokio::test]
async fn a_subchat_works_and_reports_back() {
    let (setup, id, events) = one_subchat("subchat-works").await;
    let (parent, subchats) = ends(&events);
    assert_eq!(parent, Some(&Event::Done { text: "All done.".into() }));
    assert_eq!(subchats, [&Event::Done { text: "Wrote the README.".into() }]);

    let subchat = &setup.backend.subchats_of(&id).unwrap()[0];
    assert_eq!((subchat.title.as_str(), subchat.folder.as_path()), ("Docs", setup.home.path()));
    assert_eq!(subchat.model.as_deref(), Some(MODEL));
    let started = events.iter().find_map(|event| match event {
        Event::SubchatStarted { details, text } => Some((details.info.id.clone(), text.clone())),
        _ => None,
    });
    assert_eq!(started, Some((subchat.id.clone(), "Write the docs".into())));

    let outputs = setup.outputs(&id);
    assert!(outputs[0].contains(&subchat.id), "{}", outputs[0]);
    assert!(outputs[1].contains("## Docs") && outputs[1].contains("Wrote the README."), "{}", outputs[1]);
}

#[tokio::test]
async fn a_long_answer_reaches_the_parent_cut_with_the_place_of_the_rest() {
    let answer = format!("Wrote the README.\n{}", "Details. ".repeat(1000));
    let (setup, id, _) = one_subchat_answering("long-answer", &answer).await;

    let report = &setup.outputs(&id)[1];
    assert!(report.contains("Wrote the README.") && report.len() < 4500, "{report}");
    let place = report.split("last message of ").nth(1).unwrap();
    let transcript = &place[..place.find("transcript.json").unwrap() + "transcript.json".len()];
    let saved = std::fs::read_to_string(transcript).expect(transcript);
    assert!(saved.contains(&"Details. ".repeat(999)), "the transcript has all of the answer");
}

#[tokio::test]
async fn only_the_parent_manages() {
    let (setup, ..) = one_subchat("only-parent").await;
    let tools = |request: &Value| -> Vec<String> {
        let tools = request["tools"].as_array().unwrap();
        tools.iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect()
    };
    let parent = &setup.requests(PARENT)[0];
    assert_eq!(tools(parent), ["bash", "search", "remember", "process", "ask", "plan", "run", "agent"]);
    let agent = parent["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "agent").unwrap();
    assert!(agent.to_string().contains("Give every file to one subchat only"), "{agent}");

    let subchat = &setup.requests(SUBCHAT)[0];
    assert_eq!(tools(subchat), ["bash", "search", "remember", "process", "ask"]);
    assert!(subchat["system"].to_string().contains("Change only the files your task names"));
}

#[tokio::test]
async fn at_most_six_subchats_work_at_once() {
    let start = |number: usize| {
        agent(json!({ "action": "start", "name": format!("Part {number}"), "prompt": "Wait" }))
    };
    let starts: Vec<_> = (1..=7).map(start).collect();
    let parent = vec![anthropic_calls("", &starts), anthropic("Enough.", &[])];
    let subchats = (0..6).map(|_| anthropic("", &["sleep 30"])).collect();
    let setup = Setup::new("six", parent, subchats).await;
    let id = setup.new_session();
    let events = all_events(setup.backend.send(&id, "Split it").unwrap()).await;

    let outputs = setup.outputs(&id);
    assert!(outputs[..6].iter().all(|output| output.contains("Started subchat")), "{outputs:?}");
    assert!(outputs[6].contains("6 subchats are working already"), "{}", outputs[6]);
    assert_eq!(setup.backend.subchats_of(&id).unwrap().len(), 6);
    // The parent's task ended, so the subchats were stopped.
    let (parent, subchats) = ends(&events);
    assert_eq!(parent, Some(&Event::Done { text: "Enough.".into() }));
    assert_eq!(subchats, [&Event::Stopped; 6]);
}

#[tokio::test]
async fn stopping_the_parent_stops_its_subchats() {
    let parent = vec![
        anthropic_calls("", &[agent(json!({ "action": "start", "name": "Slow", "prompt": "Wait" }))]),
        anthropic_calls("", &[agent(json!({ "action": "wait" }))]),
    ];
    let setup = Setup::new("stop", parent, vec![anthropic("", &["sleep 30"])]).await;
    let id = setup.new_session();
    let mut events = setup.backend.send(&id, "Go").unwrap();
    loop {
        let event = events.recv().await.unwrap();
        if matches!(&event, Event::Subchat { event, .. } if matches!(**event, Event::ToolStarted { .. })) {
            break;
        }
    }
    setup.backend.stop(&id);
    let events = all_events(events).await;
    let (parent, subchats) = ends(&events);
    assert_eq!(parent, Some(&Event::Stopped));
    assert_eq!(subchats, [&Event::Stopped]);
}

#[tokio::test]
async fn the_parent_can_message_and_list_subchats() {
    let (setup, id, _) = one_subchat("message").await;
    let subchat = setup.backend.subchats_of(&id).unwrap()[0].id.clone();
    let wrong = agent(json!({ "action": "message", "id": "nope", "text": "Hi" }));
    setup.ai.add(
        PARENT,
        vec![
            anthropic_calls("", &[agent(json!({ "action": "message", "id": subchat, "text": "Add tests" }))]),
            anthropic_calls("", &[agent(json!({ "action": "wait", "ids": [subchat] }))]),
            anthropic_calls("", &[agent(json!({ "action": "list" })), wrong]),
            anthropic("Tests too.", &[]),
        ],
    );
    setup.ai.add(SUBCHAT, vec![anthropic("Added the tests.", &[])]);
    let events = all_events(setup.backend.send(&id, "And tests").unwrap()).await;
    assert_eq!(ends(&events).0, Some(&Event::Done { text: "Tests too.".into() }));

    let outputs = setup.outputs(&id)[2..].to_vec();
    assert!(outputs[0].contains("Sent to"), "{}", outputs[0]);
    assert!(outputs[1].contains("Added the tests."), "{}", outputs[1]);
    assert!(outputs[2].contains(&format!("{subchat}  Docs: done")), "{}", outputs[2]);
    assert!(outputs[3].contains("is not a subchat of this session"), "{}", outputs[3]);
}

#[tokio::test]
async fn deleting_the_parent_deletes_its_subchats() {
    let (setup, id, _) = one_subchat("delete").await;
    assert_eq!(setup.backend.list_sessions().unwrap().len(), 2);
    setup.backend.delete_session(&id).unwrap();
    assert!(setup.backend.list_sessions().unwrap().is_empty());
}
