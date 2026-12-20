//! Stories F4 and F6: events go in, rows and endings come out.

use std::time::{Duration, Instant};

use codez_app::{
    app::{Command, CommandResult, Ending, Entry, Failure, Row, SessionState, Status},
    features::session::{
        attachments::Draft,
        follow_ups::follow_ups,
        hints,
        recall::{Arrow, recall},
        words,
    },
};
use codez_backend::domain::{
    AssistantMessage, Event, Message, Question, SessionDetails, SessionInfo, TaskEnd, ToolCall, Usage,
};
use serde_json::json;

fn opened(messages: Vec<Message>) -> SessionState {
    let info = SessionInfo {
        id: "1".into(),
        folder: "F:/AI/Codez".into(),
        title: String::new(),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        parent: None,
        created_at: 0,
        updated_at: 0,
        usage: Usage::default(),
    };
    SessionState::new(SessionDetails { info, messages }, Default::default())
}

/// A new session where the user just sent a message.
fn started(now: Instant) -> SessionState {
    let mut session = opened(Vec::new());
    session.start(&"Add retry to the client".into(), now);
    session
}

fn call(id: &str, command: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        tool: "bash".into(),
        input: json!({ "command": command }),
        signatures: Vec::new(),
    }
}

fn text(text: &str) -> Event {
    Event::Text { text: text.into() }
}

fn run(id: &str, command: &str, output: &str) -> [Event; 2] {
    let finished = Event::ToolFinished { call_id: id.into(), output: output.into() };
    [Event::ToolStarted { call: call(id, command) }, finished]
}

fn usage(turns: u64, cost_usd: f64) -> Event {
    let usage =
        Usage { turns, input_tokens: 1_000 * turns, reported_cost_usd: Some(cost_usd), ..Usage::default() };
    Event::UsageUpdated { usage }
}

fn done() -> Event {
    Event::Done { text: String::new() }
}

fn apply(session: &mut SessionState, events: impl IntoIterator<Item = Event>, now: Instant) {
    events.into_iter().for_each(|event| session.apply(event, now));
}

#[test]
fn a_message_shows_at_once() {
    let session = started(Instant::now());

    assert_eq!(session.entries, [Entry::User("Add retry to the client".into())]);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Thinking]);
    assert_eq!(session.info.title, "Add retry to the client");
    assert!(session.is_working());
}

#[test]
fn events_render_in_order() {
    let now = Instant::now();
    let mut session = started(now);

    apply(&mut session, [text("I'll look "), text("first.")], now);
    assert_eq!(session.entries[1], Entry::Reply("I'll look first.".into()));
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1)]);

    apply(&mut session, [Event::ToolStarted { call: call("a", "ls") }], now);
    assert_eq!(session.running_command().map(|command| command.text.as_str()), Some("ls"));
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Entry(2)]);

    let finished = Event::ToolFinished { call_id: "a".into(), output: "src\n[exit 0, 0.1s]".into() };
    apply(&mut session, [finished], now + Duration::from_secs(3));
    let task = session.task.as_ref().expect("the task still runs");
    assert_eq!(task.waiting_since, now + Duration::from_secs(3), "it thinks since the command ended");
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Entry(2), Row::Thinking]);

    apply(&mut session, run("b", "cat src", "[exit 1, 0.3s]"), now);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Commands(2..4), Row::Thinking]);
    let commands: Vec<&Command> = session.commands().collect();
    assert_eq!(words::failed_count(&commands).as_deref(), Some("1 failed"));

    apply(&mut session, [text("Done.")], now);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Commands(2..4), Row::Entry(4)]);
}

#[test]
fn esc_stops_the_task() {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, [Event::ToolStarted { call: call("a", "cargo test") }], now);

    // What the backend sends after Esc.
    apply(&mut session, [Event::Stopped], now + Duration::from_secs(41));

    let Entry::Command(command) = &session.entries[1] else { panic!("the command is gone") };
    assert_eq!(command.result, Some(CommandResult::Stopped));
    assert_eq!(session.entries[2], Entry::Ending(Ending::Stopped { seconds: 41.0 }));
    assert_eq!(words::stopped_line(41.0, true), "Stopped after 0:41. The running command was ended.");
    assert!(!session.is_working(), "the composer can send again");
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Entry(2)]);
}

#[test]
fn done_line_shows_the_summary() {
    let now = Instant::now();
    let mut session = opened(Vec::new());
    session.info.usage.reported_cost_usd = Some(0.10);
    session.start(&"Go".into(), now);
    apply(&mut session, run("a", "ls", "[exit 0, 0.1s]"), now);
    apply(&mut session, run("b", "ls", "[exit 0, 0.1s]"), now);
    apply(&mut session, [usage(1, 0.30), text("All good."), usage(2, 0.44)], now);
    apply(&mut session, [done()], now + Duration::from_secs(134));

    let last = session.entries.len() - 1;
    let Entry::Ending(Ending::Done { seconds, commands, tokens, cost_usd }) = &session.entries[last] else {
        panic!("no Done ending")
    };
    assert_eq!(*tokens, 2_000);
    // Only what this task cost, not the whole session.
    assert_eq!(words::done_summary(*seconds, *commands, *cost_usd), "in 2m 14s · 2 commands · $0.34");
    assert_eq!(session.status(), Status::Done);

    assert_eq!(words::done_summary(4.2, 0, None), "in 4s", "an unknown cost is left out");
    assert_eq!(words::done_summary(60.0, 1, Some(0.001)), "in 1m 0s · 1 command · <$0.01");
}

#[test]
fn an_error_offers_a_way_out() {
    let now = Instant::now();
    let mut session = started(now);
    let message = r#"HTTP 401 Unauthorized: {"error": {"message": "invalid x-api-key"}}"#;
    apply(&mut session, [Event::Failed { message: message.into() }], now);

    assert_eq!(session.entries[1], Entry::Ending(Ending::Failed { message: message.into() }));
    assert_eq!(session.status(), Status::Failed);
    assert_eq!(Failure::of(message), Failure::KeyRejected);
    let title = words::failure_title(Failure::KeyRejected, Some("OpenAI"));
    assert_eq!(title, "OpenAI rejected the API key");
    assert_eq!(words::failure_reason(message), "Error 401: invalid x-api-key.");

    // "Try again" goes on without a new message, and the reply takes the place of the error.
    session.start(&Draft::default(), now);
    assert!(session.is_working());
    apply(&mut session, [text("Fixed.")], now);
    assert_eq!(session.entries.len(), 2);
    assert_eq!(session.entries[1], Entry::Reply("Fixed.".into()));
}

#[test]
fn an_empty_account_is_named() {
    let failure = Failure::of(r#"HTTP 402 Payment Required: {"error": {"message": "Insufficient credits"}}"#);
    assert_eq!(failure, Failure::NoCredit);
    assert_eq!(words::failure_title(failure, Some("OpenRouter")), "OpenRouter has too little credit");
}

#[test]
fn a_busy_model_is_named() {
    for message in ["HTTP 429 Too Many Requests: {}", "HTTP 503 Service Unavailable: {}"] {
        assert_eq!(Failure::of(message), Failure::Busy);
    }
    assert_eq!(words::failure_title(Failure::Busy, None), "This model is busy right now");
}

#[test]
fn a_silent_model_is_named_until_it_answers() {
    let now = Instant::now();
    let mut session = started(now);
    let silent = Event::Silent { seconds: 30, limit_s: 120 };
    apply(&mut session, [silent.clone()], now + Duration::from_secs(40));
    let silence = session.task.as_ref().unwrap().silence.unwrap();
    assert_eq!(silence.since, now + Duration::from_secs(10), "it counts from the last sign");
    let line = words::silent_line(45.0, silence.limit_s);
    assert_eq!(line, "No answer from the model yet · 0:45 · Asking again at 2:00");

    for sign in [Event::Answering, text("Hi."), Event::Retrying { reason: "busy".into(), wait_s: 1 }] {
        apply(&mut session, [silent.clone(), sign], now + Duration::from_secs(50));
        assert_eq!(session.task.as_ref().unwrap().silence, None);
    }
    assert_eq!(Failure::of("no answer from the model"), Failure::Busy);
}

#[test]
fn the_free_requests_of_a_day_are_named() {
    let message = r#"HTTP 429 Too Many Requests: {"error":{"message":"Rate limit exceeded: free-models-per-day. Add 10 credits"}}"#;
    assert_eq!(Failure::of(message), Failure::DayLimit);
    let title = words::failure_title(Failure::DayLimit, Some("OpenRouter"));
    assert_eq!(title, "OpenRouter allows no more free requests today");
}

#[test]
fn a_session_of_an_earlier_day_counts_as_today_while_it_works() {
    let now = Instant::now();
    let mut session = started(now);
    session.info.updated_at = 0;
    apply(&mut session, [usage(1, 0.0)], now);
    assert!(session.info.updated_at > 0);
}

#[test]
fn every_error_has_a_readable_reason() {
    assert_eq!(words::failure_reason("HTTP 503 Service Unavailable: <html>"), "Error 503.");
    assert_eq!(words::failure_reason("connection problem: timed out"), "Connection problem: timed out.");
    let title = words::failure_title(Failure::of("connection problem: timed out"), None);
    assert_eq!(title, "The AI provider does not answer");
}

#[test]
fn chips_come_after_a_finished_task() {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, run("a", "ls", "src\n[exit 0, 0.1s]"), now);
    assert!(session.follow_ups().is_empty(), "no chips while it works");
    apply(&mut session, [text("There is one folder."), done()], now);
    assert_eq!(session.follow_ups().len(), 3);

    session.start(&"Go on".into(), now);
    assert!(session.follow_ups().is_empty(), "gone once something was sent");
    apply(&mut session, [Event::Stopped], now);
    assert!(session.follow_ups().is_empty(), "no chips after a stopped task");
}

#[test]
fn chips_fit_what_happened() {
    let command = |text: &str, output: &str, code| {
        let result = Some(CommandResult::Exit { code, seconds: 0.1 });
        let (text, output) = (text.into(), output.into());
        Entry::Command(Command { text, output, result, ..Command::default() })
    };
    let reply = |text: &str| Entry::Reply(text.into());
    let write = || command("cat > src/a.rs <<'EOF'\nfn a() {}\nEOF", "", 0);

    assert!(follow_ups(&[reply("Hello! What can I do?")], true).is_empty(), "the AI asked something");
    assert!(follow_ups(&[reply("Hello.")], true).is_empty(), "there is nothing to explain");
    assert_eq!(follow_ups(&[reply(&"word ".repeat(50))], true)[0], "Explain it more simply");
    assert_eq!(follow_ups(&[reply(&"word ".repeat(500))], true)[0], "Make it shorter");

    let edited = follow_ups(&[write(), reply("Done.")], true);
    assert_eq!(edited, ["Run the tests", "Show me the diff", "Commit with a good message"]);
    assert_eq!(follow_ups(&[write(), reply("Done.")], false), ["Run the tests", "Explain the change"]);

    let tested = [write(), command("cargo test", "test result: ok", 0), reply("Done.")];
    let expected = ["Explain the change", "Show me the diff", "Commit with a good message"];
    assert_eq!(follow_ups(&tested, true), expected);
    for failed in [command("npm test", "", 1), command("cargo test | tail", "test result: FAILED", 0)] {
        assert_eq!(follow_ups(&[write(), failed], true)[0], "Fix the failing test");
    }

    let committed = [write(), command("git add -A && git commit -m 'Add a'", "", 0)];
    assert!(!follow_ups(&committed, true).contains(&"Commit with a good message"));
    for look in ["ls 2>&1", "rg 'a -> b' src 2>/dev/null", "awk '$1 >= 3' x", "git diff > /dev/null"] {
        assert!(!follow_ups(&[command(look, "", 0)], true).contains(&"Run the tests"), "{look}");
    }
}

#[test]
fn arrows_bring_back_sent_messages() {
    let user = |text: &str| Message::User { text: text.into(), attached: Vec::new() };
    let session = opened(vec![user("first"), user("second")]);
    let up = |shown, text| recall(&session, shown, text, Arrow::Up);
    let down = |shown, text| recall(&session, shown, text, Arrow::Down);

    assert_eq!(up(None, ""), Some(Some(0)));
    assert_eq!(up(Some(0), "second"), Some(Some(1)));
    assert_eq!(up(Some(1), "first"), Some(Some(1)), "the oldest stays");
    assert_eq!(down(Some(1), "first"), Some(Some(0)));
    assert_eq!(down(Some(0), "second"), Some(None), "then it is empty again");

    assert_eq!(up(Some(0), "second, changed"), None, "the arrow moves the cursor");
    assert_eq!(up(None, "my text"), None);
    assert_eq!(down(None, ""), None);
    assert_eq!(up(Some(1), ""), Some(Some(0)), "emptied by hand: it starts again");
    assert_eq!(recall(&opened(Vec::new()), None, "", Arrow::Up), None);
}

#[test]
fn time_limit_row() {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, run("a", "ls", "[exit 0, 0.1s]"), now);
    apply(&mut session, run("b", "npm run dev", "ready\n[killed after 120.0s timeout]"), now);

    // It does not disappear in a folded group.
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Entry(2), Row::Thinking]);
    let Entry::Command(command) = &session.entries[2] else { panic!("no command") };
    let result = command.result.as_ref().expect("the command is finished");
    assert_eq!(*result, CommandResult::TimedOut { seconds: 120.0 });
    assert_eq!(hints::line(command).title, "Stopped a command after 2 min");
    assert_eq!(command.output, "ready");
}

#[test]
fn a_saved_transcript_opens_without_the_notes_for_the_ai() {
    let status = "[codez] turn 1 | context 900 tokens | total in 800 (cached 0) out 100 | $0.01 | 0.1 min";
    let reply = |text: &str, tool_calls| {
        Message::Assistant(AssistantMessage { text: text.into(), tool_calls, ..AssistantMessage::default() })
    };
    let session = opened(vec![
        Message::User { text: "Run the tests".into(), attached: Vec::new() },
        reply("", vec![call("a", "cargo test"), call("b", "ls")]),
        Message::Output { call_id: "a".into(), text: "1 failed\n[exit 1, 0.3s]".into() },
        Message::Output { call_id: "b".into(), text: format!("[stopped before it finished]\n{status}") },
        reply("One test fails.", Vec::new()),
        Message::User { text: status.into(), attached: Vec::new() },
    ]);

    assert_eq!(session.entries.len(), 4, "a message with only a note is hidden");
    assert_eq!(session.entries[0], Entry::User("Run the tests".into()));
    assert_eq!(session.entries[3], Entry::Reply("One test fails.".into()));
    let commands: Vec<&Command> = session.commands().collect();
    assert_eq!(commands[0].output, "1 failed");
    assert_eq!(commands[0].result, Some(CommandResult::Exit { code: 1, seconds: 0.3 }));
    assert_eq!(commands[1].output, "");
    assert_eq!(commands[1].result, Some(CommandResult::Stopped));
    assert_eq!(session.rows(), [Row::Entry(0), Row::Commands(1..3), Row::Entry(3)]);
    assert_eq!(session.status(), Status::Idle);

    let result = commands[0].result.as_ref().expect("a saved command is finished");
    assert_eq!(words::exit_note(result).as_deref(), Some("failed with exit code 1"));
}

#[test]
fn a_retry_discards_the_text_of_the_turn() {
    let now = Instant::now();
    let mut session = started(now);
    // The first turn ends with text only, because the reply was cut off.
    apply(&mut session, [text("The first half"), usage(1, 0.1), text("The sec")], now);

    apply(&mut session, [Event::Retrying { reason: "HTTP 529 : busy".into(), wait_s: 5 }], now);
    assert_eq!(session.entries.len(), 2);
    assert_eq!(session.entries[1], Entry::Reply("The first half".into()), "the turn before is kept");
    let retry = session.task.as_ref().and_then(|task| task.retry.as_ref()).expect("a retry is shown");
    assert_eq!(retry.at, now + Duration::from_secs(5));
    assert_eq!(session.rows().last(), Some(&Row::Thinking), "the line with the retry");

    apply(&mut session, [text("The second half")], now);
    assert_eq!(session.entries[2], Entry::Reply("The second half".into()));
    assert!(session.task.as_ref().is_some_and(|task| task.retry.is_none()));
}

#[test]
fn times_are_short() {
    assert_eq!([words::clock(41.9), words::clock(3723.0)], ["0:41", "1:02:03"]);
    assert_eq!([words::command_time(9.82), words::command_time(134.0)], ["9.8s", "2m 14s"]);
    assert_eq!(words::command_time(0.01), "<0.1s", "a quick command does not say 0.0s");
    assert_eq!([words::time_limit(90.0), words::time_limit(120.0)], ["90 s", "2 min"]);
}

/// The only command of a session in which it just ran.
fn command_after(events: impl IntoIterator<Item = Event>) -> Command {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, events, now);
    session.commands().next().expect("a command ran").clone()
}

#[test]
fn a_stopped_command_keeps_its_output() {
    let start = || Event::ToolStarted { call: call("a", "cargo test") };
    let output = "Compiling\n[stopped by the user, 4.2s]".into();
    let stopped = command_after([start(), Event::ToolFinished { call_id: "a".into(), output }]);
    assert_eq!((stopped.output.as_str(), stopped.result), ("Compiling", Some(CommandResult::Stopped)));

    // Without a last word from the backend, what was printed so far stays.
    let printed = Event::ToolOutput { call_id: "a".into(), text: "Compiling\n".into() };
    let stopped = command_after([start(), printed, Event::Stopped]);
    assert_eq!((stopped.output.as_str(), stopped.result), ("Compiling\n", Some(CommandResult::Stopped)));
}

#[test]
fn a_cut_output_says_so() {
    let cut = "start\n...[70 bytes cut; full output: /tmp/a.txt]...\nend";
    let mut command = command_after(run("a", "seq 100", &format!("{cut}\n[exit 0, 0.1s]")));
    assert_eq!(&cut[command.cut().expect("it is cut")], "...[70 bytes cut; full output: /tmp/a.txt]...");

    command.full_output = Some("start\nmiddle\nend".into());
    assert_eq!((command.cut(), command.shown_output()), (None, "start\nmiddle\nend"));

    let similar = command_after(run("a", "cat x", "...[a] and [b]...\n[exit 0, 0.1s]"));
    assert_eq!(similar.cut(), None);
}

#[test]
fn progress_shows_while_a_command_is_written() {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, [text("I'll write it."), Event::WritingCommand { characters: 2_134 }], now);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Thinking]);
    assert_eq!(words::writing_command(2_134), "Writing a command, 2.1k characters");
    assert_eq!(words::writing_command(90), "Writing a command, 90 characters");
}

#[test]
fn a_quiet_reply_shows_that_we_wait() {
    let Some(earlier) = Instant::now().checked_sub(Duration::from_secs(10)) else { return };
    let mut session = started(earlier);
    apply(&mut session, [text("First.")], earlier);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Thinking]);
    apply(&mut session, [text(" Second.")], Instant::now());
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1)]);
    apply(&mut session, [usage(1, 0.01)], Instant::now());
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Thinking], "the turn is over");
}

fn ask(id: &str) -> ToolCall {
    let choices = json!([{ "answer": "Rupee" }, { "answer": "Dollar" }]);
    let input = json!({ "question": "Which currency?", "choices": choices, "why": "It sells in India." });
    ToolCall { id: id.into(), tool: Question::TOOL.into(), input, signatures: Vec::new() }
}

#[test]
fn a_question_waits_for_the_answer() {
    let now = Instant::now();
    let mut session = started(now);
    let shown = format!("{}\n[exit 0, 0.0s]", Question::SHOWN);
    let asked =
        [Event::ToolStarted { call: ask("a") }, Event::ToolFinished { call_id: "a".into(), output: shown }];
    apply(&mut session, asked, now);
    assert!(session.open_question().is_none(), "the task has not ended yet");
    apply(&mut session, [Event::Done { text: "Which currency?".into() }], now);
    assert_eq!(session.status(), Status::Asks);
    assert_eq!(session.open_question().unwrap().1.question, "Which currency?");
    assert!(session.follow_ups().is_empty(), "the choices are what comes next");

    session.start(&"Rupee".into(), now);
    assert!(session.open_question().is_none());
    assert!(matches!(session.entries[1], Entry::Question(_)), "it stays in the chat");
}

#[test]
fn a_question_can_be_answered_after_a_later_command_and_a_stop() {
    let now = Instant::now();
    for (end, status) in
        [(Event::Done { text: "Which currency?".into() }, Status::Asks), (Event::Stopped, Status::Idle)]
    {
        let mut session = started(now);
        let asked = [
            Event::ToolStarted { call: ask("a") },
            Event::ToolFinished { call_id: "a".into(), output: Question::SHOWN.into() },
            Event::ToolStarted { call: ToolCall { tool: "bash".into(), ..ask("b") } },
            Event::ToolFinished { call_id: "b".into(), output: "[exit 0, 0.0s]".into() },
            end,
        ];
        apply(&mut session, asked, now);
        assert_eq!(session.open_question().unwrap().0, 1);
        assert_eq!(session.status(), status);
        assert!(session.follow_ups().is_empty());
    }
}

#[test]
fn a_question_that_was_not_shown_is_a_step() {
    let now = Instant::now();
    let mut session = started(now);
    let output = "The tool could not run: give 2 to 4 choices\n[exit 1, 0.0s]".to_owned();
    let asked = [Event::ToolStarted { call: ask("a") }, Event::ToolFinished { call_id: "a".into(), output }];
    apply(&mut session, asked, now);
    assert!(matches!(session.entries[1], Entry::Command(_)));
}

#[test]
fn a_reopened_session_still_asks() {
    let reply = AssistantMessage { tool_calls: vec![ask("a")], ..AssistantMessage::default() };
    let messages = vec![
        Message::user("Add prices"),
        Message::Assistant(reply),
        Message::Output { call_id: "a".into(), text: Question::SHOWN.into() },
    ];
    let done = TaskEnd::Done { seconds: 3.0, commands: 0, tokens: 10, reported_cost_usd: None, asks: true };
    let session = reopened(messages, done);
    assert_eq!(session.status(), Status::Asks);
    assert!(session.follow_ups().is_empty());
}

fn reopened(messages: Vec<Message>, last_task: TaskEnd) -> SessionState {
    let mut info = opened(Vec::new()).info;
    info.last_task = Some(last_task);
    SessionState::new(SessionDetails { info, messages }, Default::default())
}

#[test]
fn a_reopened_session_shows_how_it_ended() {
    let user = Message::User { text: "Do it".into(), attached: Vec::new() };
    let reply = Message::Assistant(AssistantMessage {
        text: "It works now. ".repeat(20),
        ..AssistantMessage::default()
    });
    let done = TaskEnd::Done { seconds: 3.0, commands: 0, tokens: 10, reported_cost_usd: None, asks: false };

    let session = reopened(vec![user.clone(), reply.clone()], done.clone());
    assert_eq!(session.status(), Status::Done);
    assert!(!session.follow_ups().is_empty());

    let session = reopened(vec![user.clone(), reply.clone(), user.clone()], done);
    assert_eq!(session.status(), Status::Idle, "the last message was never answered");
    assert!(session.follow_ups().is_empty());

    let session = reopened(vec![user], TaskEnd::Failed { message: "HTTP 401".into() });
    assert!(matches!(session.entries.last(), Some(Entry::Ending(Ending::Failed { .. }))));
    assert!(session.follow_ups().is_empty());
}

#[test]
fn a_missing_model_is_told_apart() {
    let message = r#"The model "x" does not exist at Anthropic. Pick another model."#;
    assert_eq!(Failure::of(message), Failure::NoSuchModel);
    assert_eq!(words::failure_title(Failure::NoSuchModel, None), "This model does not exist");
    // A 404 alone can be a wrong address too.
    assert_eq!(Failure::of("HTTP 404 Not Found: <html>"), Failure::Other);
}

#[test]
fn a_quick_command_after_another_does_not_flash() {
    let now = Instant::now();
    let mut session = started(now);
    apply(&mut session, run("a", "ls", "x\n[exit 0, 0.1s]"), now);
    let before = session.rows();
    assert_eq!(before, [Row::Entry(0), Row::Entry(1), Row::Thinking]);

    let call = call("b", "pwd");
    apply(&mut session, [Event::ToolStarted { call }], Instant::now());
    assert_eq!(session.rows(), before, "nothing moves while it may still be quick");
    session.command_mut(1).unwrap().started = Instant::now().checked_sub(Duration::from_secs(1));
    assert_eq!(session.rows(), [Row::Entry(0), Row::Entry(1), Row::Entry(2)], "now it has its line");
    apply(&mut session, [Event::ToolFinished { call_id: "b".into(), output: "[exit 0, 1.0s]".into() }], now);
    assert_eq!(session.rows(), [Row::Entry(0), Row::Commands(1..3), Row::Thinking]);
}
