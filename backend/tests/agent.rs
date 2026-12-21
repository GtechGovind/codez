//! Story 4: complete a task.

mod support;

use std::{fs, sync::Arc};

use anyhow::Result;
use codez_backend::{
    agent::run_task,
    domain::{Event, Message},
    llm::AiClient,
    project::Project,
    session::{Session, SessionStore},
    tools::Tools,
};
use support::{
    EventLog, FakeAi, FakeReply, anthropic, anthropic_cut_in_call, anthropic_cut_off, error, openai,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const ANTHROPIC: &str = "claude-opus-5-5";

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
        let index = Arc::new(Project::new(self.project.path()));
        let tools = Tools::new(self.project.path(), &settings, index, Default::default())?;
        let (stop, log) = (CancellationToken::new(), &self.log);
        self.session.add_user_message(Message::user(text));
        let answer =
            run_task(&client, &tools, &mut self.session, &Vec::new, &stop, &|event| log.add(event)).await?;
        Ok(answer.expect("the task was not stopped"))
    }
}

#[tokio::test]
async fn works_until_the_final_answer() {
    let replies =
        vec![anthropic("Writing.", &["echo hi > a.txt", "cat a.txt"]), anthropic("Created a.txt.", &[])];
    let mut setup = Setup::new(replies).await;
    let answer = setup.run(ANTHROPIC, "Create a.txt").await.unwrap();

    assert_eq!(answer, "Created a.txt.");
    assert_eq!(fs::read_to_string(setup.project.path().join("a.txt")).unwrap(), "hi\n");
    assert_eq!(setup.session.info.usage.turns, 2);
    assert_eq!(setup.session.info.usage.reported_cost_usd, None, "Anthropic does not say it");
    assert_eq!(setup.session.info.usage.commands, 2);
    assert_eq!(setup.session.info.usage.by_model[ANTHROPIC].output_tokens, 100);

    let events = setup.log.all();
    let mut kinds: Vec<&str> = events
        .iter()
        .map(|event| match event {
            Event::Text { .. } => "text",
            Event::WritingCommand { .. } => "writing",
            Event::ToolStarted { .. } => "started",
            Event::ToolFinished { .. } => "finished",
            Event::UsageUpdated { .. } => "usage",
            _ => "other",
        })
        .collect();
    kinds.dedup(); // Text arrives in pieces.
    let expected =
        ["text", "writing", "started", "finished", "started", "finished", "usage", "text", "usage"];
    assert_eq!(kinds, expected);
}

#[tokio::test]
async fn a_failing_command_does_not_end_the_task() {
    let replies = vec![anthropic("Trying.", &["cat missing.txt"]), anthropic("It is missing.", &[])];
    let mut setup = Setup::new(replies).await;
    assert_eq!(setup.run(ANTHROPIC, "Read it").await.unwrap(), "It is missing.");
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
    let mut setup = Setup::new(vec![anthropic("Looking.", &["echo hi"]), anthropic("Done.", &[])]).await;
    setup.run(ANTHROPIC, "Go").await.unwrap();

    let Message::Output { text, .. } = &setup.session.transcript.messages()[2] else {
        panic!("the third message should be the output");
    };
    let status = text.lines().last().unwrap();
    let expected = "[codez] turn 1 | context 1350 tokens | total in 1300 (cached 1000) out 50 | 0.0 min";
    assert_eq!(status, expected);
}

#[tokio::test]
async fn the_session_works_again_after_an_error() {
    let mut setup = Setup::new(vec![error(401, "wrong key"), anthropic("Hello.", &[])]).await;
    let problem = setup.run(ANTHROPIC, "Hi").await.unwrap_err();
    assert!(problem.to_string().contains("wrong key"));
    assert_eq!(setup.run(ANTHROPIC, "Hi again").await.unwrap(), "Hello.");
}

#[tokio::test]
async fn a_cut_off_reply_is_continued() {
    let mut setup = Setup::new(vec![anthropic_cut_off("One, two"), anthropic("three.", &[])]).await;
    assert_eq!(setup.run(ANTHROPIC, "Count").await.unwrap(), "three.");
    assert!(setup.ai.requests()[1].to_string().contains("cut off by the length limit"));
}

#[tokio::test]
async fn a_call_cut_off_by_the_length_limit_does_not_run() {
    let cut = anthropic_cut_in_call("Writing it.", r#"{"command": "cat > big.txt <<'X'\nline"#);
    let mut setup = Setup::new(vec![cut, anthropic("Done in parts.", &[])]).await;
    assert_eq!(setup.run(ANTHROPIC, "Write a big file").await.unwrap(), "Done in parts.");

    let second = setup.ai.requests()[1].to_string();
    assert!(second.contains("cut off by the length limit while you wrote this call"), "{second}");
    assert!(!second.contains("missing field"), "{second}");
    assert!(!setup.project.path().join("big.txt").exists());
}

#[tokio::test]
async fn a_reply_cut_off_while_thinking_is_continued() {
    let mut setup = Setup::new(vec![anthropic_cut_off(""), anthropic("Here.", &[])]).await;
    assert_eq!(setup.run(ANTHROPIC, "Think hard").await.unwrap(), "Here.");
    assert!(
        setup.ai.requests()[1].to_string().contains("Your reply was cut off by the length limit. Continue.")
    );
}

#[tokio::test]
async fn a_running_command_reports_its_output() {
    let replies = vec![anthropic("Building.", &["echo one; sleep 1; echo two"]), anthropic("Done.", &[])];
    let mut setup = Setup::new(replies).await;
    setup.run(ANTHROPIC, "Build").await.unwrap();

    let events = setup.log.all();
    let started = events.iter().find_map(|event| match event {
        Event::ToolStarted { call } => Some(call.id.clone()),
        _ => None,
    });
    let live = Event::ToolOutput { call_id: started.unwrap(), text: "one\n".into() };
    let live = events.iter().position(|event| *event == live).expect("no live output");
    // "two" can also come as live output when a look at the output lands just before the command ends.
    let finished = events.iter().position(|event| matches!(event, Event::ToolFinished { .. }));
    assert!(live < finished.expect("the command never finished"));
}

/// What each event is, with Text in pieces taken as one.
fn kinds(events: &[Event]) -> Vec<&'static str> {
    let kind = |event: &Event| match event {
        Event::ToolStarted { .. } => Some("started"),
        Event::ToolFinished { .. } => Some("finished"),
        _ => None,
    };
    events.iter().filter_map(kind).collect()
}

#[tokio::test]
async fn reads_run_together_and_writes_run_alone_in_order() {
    let commands = ["ls", "cat a.txt", "echo new > b.txt", "cat b.txt", "git status"];
    let replies = vec![anthropic("Looking.", &commands), anthropic("Done.", &[])];
    let mut setup = Setup::new(replies).await;
    fs::write(setup.project.path().join("a.txt"), "old\n").unwrap();
    setup.run(ANTHROPIC, "Go").await.unwrap();

    let expected =
        ["started", "started", "finished", "finished", "started", "finished", "started", "started"];
    assert_eq!(kinds(&setup.log.all())[..8], expected, "two reads, the write alone, then two reads");

    // The outputs come back in the order of the calls, and the read after the write sees it.
    let outputs: Vec<&str> = setup.session.transcript.messages()[2..7]
        .iter()
        .map(|message| match message {
            Message::Output { text, .. } => text.as_str(),
            other => panic!("expected an output, got {other:?}"),
        })
        .collect();
    assert!(outputs[1].starts_with("old\n[exit 0"));
    assert!(outputs[2].starts_with("[exit 0"));
    assert!(outputs[3].starts_with("new\n[exit 0"));
    assert_eq!(setup.session.info.usage.commands, 5);
}

#[tokio::test]
async fn at_most_four_calls_run_at_once() {
    let commands = ["ls", "ls", "ls", "ls", "ls", "ls"];
    let mut setup = Setup::new(vec![anthropic("Looking.", &commands), anthropic("Done.", &[])]).await;
    setup.run(ANTHROPIC, "Go").await.unwrap();

    let (mut running, mut most) = (0, 0);
    for kind in kinds(&setup.log.all()) {
        running += if kind == "started" { 1 } else { -1 };
        most = most.max(running);
    }
    assert_eq!(most, 4);
}

#[tokio::test]
async fn a_stop_ends_reads_that_run_together() {
    let replies = vec![anthropic("Looking.", &["tail -f a.txt", "tail -f a.txt", "rm a.txt"])];
    let mut setup = Setup::new(replies).await;
    fs::write(setup.project.path().join("a.txt"), "").unwrap();
    let settings = setup.ai.settings(ANTHROPIC);
    let client = AiClient::new(&settings, Some("test-key".into())).unwrap();
    let index = Arc::new(Project::new(setup.project.path()));
    let tools = Tools::new(setup.project.path(), &settings, index, Default::default()).unwrap();
    let stop = CancellationToken::new();
    let log = &setup.log;
    let on_event = |event: Event| {
        if kinds(&log.all()).len() == 1 && matches!(event, Event::ToolStarted { .. }) {
            stop.cancel(); // Both reads have started.
        }
        log.add(event);
    };
    setup.session.add_user_message(Message::user("Go"));
    let answer = run_task(&client, &tools, &mut setup.session, &Vec::new, &stop, &on_event).await.unwrap();

    assert_eq!(answer, None);
    let outputs: Vec<String> = setup.session.transcript.messages()[2..]
        .iter()
        .filter_map(|message| match message {
            Message::Output { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(outputs[0].contains("[stopped by the user, "), "{}", outputs[0]);
    assert!(outputs[1].contains("[stopped by the user, "), "{}", outputs[1]);
    assert!(outputs[2].contains("before this command ran"));
    assert!(setup.project.path().join("a.txt").exists(), "the write after the stop did not run");
}

/// Story 15: a long task sends its older outputs shortened, except to Anthropic, whose thinking needs them as
/// they were. The transcript keeps them whole.
#[tokio::test]
async fn older_outputs_are_sent_shortened_except_to_anthropic() {
    const STEPS: usize = 12;
    let command = r#"{"command":"head -c 15000 /dev/zero | tr '\\0' 'x'"}"#;
    let mut replies: Vec<_> = (0..STEPS).map(|_| openai("Next.", "bash", command)).collect();
    replies.push(error(401, "end of test"));
    let mut setup = Setup::new(replies).await;
    setup.run("openai::my-model", "Go").await.unwrap_err();
    let last = setup.ai.requests().last().unwrap().to_string();
    assert!(last.contains("bytes of this older text are left out"), "older outputs are shortened");
    let Message::Output { text, .. } = &setup.session.transcript.messages()[2] else { panic!("an output") };
    assert!(text.len() > 15_000, "the transcript keeps the output whole");

    let command = "head -c 15000 /dev/zero | tr '\\0' 'x'";
    let mut replies: Vec<_> = (0..STEPS).map(|_| anthropic("Next.", &[command])).collect();
    replies.push(error(401, "end of test"));
    let mut setup = Setup::new(replies).await;
    setup.run(ANTHROPIC, "Go").await.unwrap_err();
    let last = setup.ai.requests().last().unwrap().to_string();
    assert!(!last.contains("left out"), "Anthropic gets the history whole");
}
