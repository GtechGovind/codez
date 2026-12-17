//! Story 4: complete a task.

mod support;

use std::fs;

use anyhow::Result;
use codez_backend::{
    agent::run_task,
    domain::{Event, Message},
    llm::AiClient,
    session::{Session, SessionStore},
    tools::Tools,
};
use support::{EventLog, FakeAi, FakeReply, claude, claude_cut_off, error, openai};
use tempfile::TempDir;

const CLAUDE: &str = "claude-opus-5-5";

/// A session in a temporary project folder, talking to a fake AI.
struct Setup {
    project: TempDir,
    _home: TempDir,
    ai: FakeAi,
    session: Session,
    log: EventLog,
}

impl Setup {
    async fn new(replies: Vec<FakeReply>) -> Self {
        let (project, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let session = SessionStore::new(home.path().into()).create(project.path()).unwrap();
        let ai = FakeAi::start(replies).await;
        Self { project, _home: home, ai, session, log: EventLog::default() }
    }

    async fn run(&mut self, model: &str, text: &str) -> Result<String> {
        let settings = self.ai.settings(model);
        let client = AiClient::new(&settings, Some("test-key".into()))?;
        let tools = Tools::new(self.project.path(), &settings)?;
        run_task(&client, &tools, &mut self.session, text, &|event| self.log.add(event)).await
    }
}

#[tokio::test]
async fn works_until_the_final_answer() {
    let replies = vec![claude("Writing.", &["echo hi > a.txt", "cat a.txt"]), claude("Created a.txt.", &[])];
    let mut setup = Setup::new(replies).await;
    let answer = setup.run(CLAUDE, "Create a.txt").await.unwrap();

    assert_eq!(answer, "Created a.txt.");
    assert_eq!(fs::read_to_string(setup.project.path().join("a.txt")).unwrap(), "hi\n");
    assert_eq!(setup.session.info.usage.turns, 2);
    assert!(setup.session.info.usage.cost_usd.unwrap() > 0.0);

    let events = setup.log.all();
    let mut kinds: Vec<&str> = events
        .iter()
        .map(|event| match event {
            Event::Text { .. } => "text",
            Event::ToolStarted { .. } => "started",
            Event::ToolFinished { .. } => "finished",
            Event::UsageUpdated { .. } => "usage",
            _ => "other",
        })
        .collect();
    kinds.dedup(); // Text arrives in pieces.
    assert_eq!(kinds, ["text", "started", "finished", "started", "finished", "usage", "text", "usage"]);
}

#[tokio::test]
async fn a_failing_command_does_not_end_the_task() {
    let replies = vec![claude("Trying.", &["cat missing.txt"]), claude("It is missing.", &[])];
    let mut setup = Setup::new(replies).await;
    assert_eq!(setup.run(CLAUDE, "Read it").await.unwrap(), "It is missing.");
    assert!(setup.ai.requests()[1].to_string().contains("[exit 1, "));
}

#[tokio::test]
async fn an_unknown_tool_is_reported_to_the_ai() {
    let replies = vec![
        openai("Hm.", "python", r#"{"code":"1"}"#),
        openai("Hm.", "bash", r#"{"cmd":"ls"}"#),
        openai("Hm.", "bash", r#"{"command":"echo finally"}"#),
        error(401, "end of test"),
    ];
    let mut setup = Setup::new(replies).await;
    setup.run("openai::my-model", "Go").await.unwrap_err();

    let requests = setup.ai.requests();
    assert!(requests[1].to_string().contains("There is no tool named"));
    assert!(requests[2].to_string().contains("missing field `command`"));
    assert!(requests[3].to_string().contains("finally\\n[exit 0"));
}

#[tokio::test]
async fn the_ai_sees_the_status_line() {
    let mut setup = Setup::new(vec![claude("Looking.", &["echo hi"]), claude("Done.", &[])]).await;
    setup.run(CLAUDE, "Go").await.unwrap();

    let Message::Output { text, .. } = &setup.session.transcript.messages()[2] else {
        panic!("the third message should be the output");
    };
    let status = text.lines().last().unwrap();
    let expected =
        "[codez] turn 1 | context 1350 tokens | total in 1300 (cached 1000) out 50 | $0.00 | 0.0 min";
    assert_eq!(status, expected);
}

#[tokio::test]
async fn the_session_works_again_after_an_error() {
    let mut setup = Setup::new(vec![error(401, "wrong key"), claude("Hello.", &[])]).await;
    let problem = setup.run(CLAUDE, "Hi").await.unwrap_err();
    assert!(problem.to_string().contains("wrong key"));
    assert_eq!(setup.run(CLAUDE, "Hi again").await.unwrap(), "Hello.");
}

#[tokio::test]
async fn a_cut_off_reply_is_continued() {
    let mut setup = Setup::new(vec![claude_cut_off("One, two"), claude("three.", &[])]).await;
    assert_eq!(setup.run(CLAUDE, "Count").await.unwrap(), "three.");
    assert!(setup.ai.requests()[1].to_string().contains("cut off by the length limit"));
}
