//! Story 16: work by a plan, and ask only what matters.

mod support;

use std::{fs, time::Duration};

use codez_backend::{
    Backend,
    domain::{Event, Question, TaskEnd},
};
use serde_json::{Value, json};
use support::{FakeAi, FakeReply, anthropic, anthropic_calls, test_keys};
use tempfile::TempDir;

const MODEL: &str = "claude-opus-5-5";

struct Setup {
    home: TempDir,
    backend: Backend,
    ai: FakeAi,
}

impl Setup {
    /// A request of a subchat goes to the second queue.
    async fn new(name: &str, parent: Vec<FakeReply>, subchat: Vec<FakeReply>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let backend = Backend::new(home.path(), test_keys(name));
        let route = |request: &Value| usize::from(request.to_string().contains("You are a subchat"));
        let ai = FakeAi::routed(route, vec![parent, subchat]).await;
        backend.save_settings(&ai.settings(MODEL)).unwrap();
        backend.set_api_key(MODEL, "test-key").unwrap();
        Self { home, backend, ai }
    }

    fn new_session(&self) -> String {
        self.backend.create_session(self.home.path()).unwrap().id
    }

    async fn run(&self, id: &str, text: &str) -> Event {
        let mut events = self.backend.send(id, text).unwrap();
        let mut last = None;
        while let Some(event) = events.recv().await {
            last = Some(event);
        }
        last.unwrap()
    }

    fn end(&self, id: &str) -> Option<TaskEnd> {
        self.backend.open_session(id).unwrap().info.last_task
    }
}

fn currency() -> (&'static str, Value) {
    let choices = json!([{ "answer": "Rupee" }, { "answer": "Dollar" }]);
    ("ask", json!({ "question": "Which currency?", "choices": choices, "why": "The shop sells in India." }))
}

#[tokio::test]
async fn a_question_ends_the_task_and_the_answer_goes_on() {
    let parent = vec![anthropic_calls("One thing.", &[currency()]), anthropic("Prices are in rupees.", &[])];
    let setup = Setup::new("ask", parent, vec![]).await;
    let id = setup.new_session();

    assert_eq!(setup.run(&id, "Add prices").await, Event::Done { text: "Which currency?".into() });
    assert!(matches!(setup.end(&id), Some(TaskEnd::Done { asks: true, commands: 0, .. })));
    let messages = setup.backend.open_session(&id).unwrap().messages;
    assert_eq!(Question::open_in(&messages).unwrap().choices[0].answer, "Rupee");
    let error = setup.backend.retry(&id).unwrap_err().to_string();
    assert!(error.contains("answer the question"), "{error}");

    assert_eq!(setup.run(&id, "Rupee").await, Event::Done { text: "Prices are in rupees.".into() });
    assert!(matches!(setup.end(&id), Some(TaskEnd::Done { asks: false, .. })));
    assert!(setup.ai.requests()[1].to_string().contains(Question::SHOWN));
}

#[tokio::test]
async fn a_question_without_choices_goes_back_to_the_ai() {
    let bad = ("ask", json!({ "question": "Which?", "choices": [], "why": "Because." }));
    let parent = vec![anthropic_calls("", &[bad]), anthropic("Never mind.", &[])];
    let setup = Setup::new("bad-ask", parent, vec![]).await;
    let id = setup.new_session();
    assert_eq!(setup.run(&id, "Go").await, Event::Done { text: "Never mind.".into() });
    assert!(setup.ai.requests()[1].to_string().contains("give 2 to 4 choices"));
}

#[tokio::test]
async fn only_the_first_question_of_a_reply_is_asked() {
    let choices = json!([{ "answer": "English" }, { "answer": "Hindi" }]);
    let language =
        ("ask", json!({ "question": "Which language?", "choices": choices, "why": "It is usual." }));
    let parent = vec![anthropic_calls("", &[currency(), language]), anthropic("Done.", &[])];
    let setup = Setup::new("two-asks", parent, vec![]).await;
    let id = setup.new_session();
    assert_eq!(setup.run(&id, "Go").await, Event::Done { text: "Which currency?".into() });
    assert_eq!(setup.run(&id, "Rupee").await, Event::Done { text: "Done.".into() });
    assert!(setup.ai.requests()[1].to_string().contains("one question at a time"));
}

#[tokio::test]
async fn a_question_waits_until_the_subchats_have_ended() {
    let start = json!({ "action": "start", "name": "Prices", "prompt": "Do step 1" });
    let parent = vec![
        anthropic_calls("", &[("agent", start), currency()]),
        anthropic_calls("", &[("agent", json!({ "action": "wait" })), currency()]),
    ];
    let subchat = vec![anthropic("Step 1 is done.", &[]).after(Duration::from_millis(500))];
    let setup = Setup::new("ask-early", parent, subchat).await;
    let id = setup.new_session();
    assert_eq!(setup.run(&id, "Go").await, Event::Done { text: "Which currency?".into() });
    let subchats = setup.backend.subchats_of(&id).unwrap();
    assert!(matches!(subchats[0].last_task, Some(TaskEnd::Done { .. })), "nothing stopped it");
    let requests = setup.ai.requests();
    assert!(requests.iter().any(|request| request.to_string().contains("subchats are still working")));
}

#[tokio::test]
async fn a_subchat_knows_the_plan_and_cannot_ask_the_user() {
    let start = json!({ "action": "start", "name": "Prices", "prompt": "Do step 1" });
    let parent = vec![
        anthropic_calls("", &[("agent", start)]),
        anthropic_calls("", &[("agent", json!({ "action": "wait" }))]),
        anthropic("Done.", &[]),
    ];
    let subchat = vec![anthropic_calls("", &[currency()]), anthropic("Open: which currency?", &[])];
    let setup = Setup::new("plan", parent, subchat).await;
    let id = setup.new_session();
    assert_eq!(setup.run(&id, "Add prices").await, Event::Done { text: "Done.".into() });

    let requests = setup.ai.requests();
    let (subchats, parents): (Vec<_>, Vec<_>) =
        requests.iter().partition(|request| request.to_string().contains("You are a subchat"));
    let plan = format!("sessions/{id}/plan.md");
    assert!(parents[0]["system"].to_string().contains(&plan), "the parent writes the plan there");
    assert!(subchats[0]["system"].to_string().contains(&plan), "the subchat reads the same one");
    assert!(subchats[1].to_string().contains("There is no tool named"), "only the parent asks");
}

#[tokio::test]
async fn a_copy_has_the_plan_and_the_question() {
    let setup = Setup::new("copy-plan", vec![anthropic_calls("", &[currency()])], vec![]).await;
    let id = setup.new_session();
    setup.run(&id, "Add prices").await;
    let plan = |id: &str| setup.home.path().join("sessions").join(id).join("plan.md");
    fs::write(plan(&id), "# Plan").unwrap();
    let copy = setup.backend.duplicate_session(&id).unwrap();
    assert_eq!(fs::read_to_string(plan(&copy.id)).unwrap(), "# Plan");
    assert!(matches!(copy.last_task, Some(TaskEnd::Done { asks: true, .. })));
}
