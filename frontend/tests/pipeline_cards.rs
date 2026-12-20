//! Pipeline phase 1 in the chat: the question card of `ask`, the plan card of `plan submit`, and the plain
//! words of the other `plan` actions.

mod support;

use std::{path::PathBuf, time::Duration, time::Instant};

use codez_app::{
    actions,
    app::AppState,
    bridge::Bridge,
    features::session::{
        SessionView, hints,
        pipeline::{
            ANSWER_PLACEHOLDER, PlanLook, TaskChange, agent_label, change_summary, number_label, plan_chip,
            plan_look, question_number, removed_tasks, run_label, start_choices, task_change,
        },
        state::{Entry, Row, SessionState},
    },
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Event, Message, PlanTask, SessionDetails, SessionInfo, ToolCall, Usage},
    run::{BeforeRun, Preflight},
    session::SessionStore,
};
use gpui_kit::{
    Context, Entity, Modifiers, TestAppContext, VisualTestContext, Window, div, prelude::*, px, size,
};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

fn call(id: &str, tool: &str, input: Value) -> ToolCall {
    ToolCall { id: id.into(), tool: tool.into(), input, signatures: Vec::new() }
}

fn reply(calls: Vec<ToolCall>) -> Message {
    Message::Assistant(AssistantMessage { tool_calls: calls, ..AssistantMessage::default() })
}

fn output(id: &str, text: &str) -> Message {
    Message::Output { call_id: id.into(), text: text.into() }
}

fn question(text: &str, suggested: usize) -> Value {
    json!({
        "question": text,
        "context": "Checked picker/state.rs:56.",
        "options": [{"label": "All of them"}, {"label": "Only OpenRouter", "detail": "The rest keep the fixed list"}],
        "suggested": suggested,
    })
}

fn submit() -> Value {
    json!({
        "action": "submit",
        "size": "big",
        "sees": ["OpenRouter lists its models after you save a key"],
        "risks": ["The provider list moves to saved ones"],
        "baseline": "builds · 537 tests pass",
        "tasks": [
            {"id": "T1", "title": "Load model lists", "files": ["backend/src/llm/*"], "check": "new_test"},
            {"id": "T2", "title": "Picker", "files": ["model_picker/*"], "needs": ["T1"], "check": "you_check"},
        ],
    })
}

fn info() -> SessionInfo {
    SessionInfo {
        id: "1".into(),
        folder: "/nowhere".into(),
        title: "Models".into(),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        parent: None,
        created_at: 0,
        updated_at: 0,
        usage: Usage::default(),
    }
}

fn opened(messages: Vec<Message>) -> SessionState {
    SessionState::new(SessionDetails { info: info(), messages }, PathBuf::new())
}

/// An answered question, a plan, a task move, and a question that waits.
fn transcript() -> Vec<Message> {
    vec![
        Message::user("Load OpenRouter models"),
        reply(vec![call("a1", "ask", question("Which providers?", 0))]),
        output("a1", "Answer: All of them\n[exit 0, 0.0s]"),
        reply(vec![call("p1", "plan", submit())]),
        output("p1", "The user approved plan v1.\n[exit 0, 0.0s]"),
        reply(vec![call("t1", "plan", json!({"action": "task", "id": "T1", "status": "review"}))]),
        output("t1", "T1 is review.\n[exit 0, 0.0s]"),
        reply(vec![call("a2", "ask", question("Show a provider without a key?", 1))]),
    ]
}

#[test]
fn cards_come_from_the_transcript() {
    let session = opened(transcript());
    let cards: Vec<&Entry> =
        session.entries.iter().filter(|entry| !matches!(entry, Entry::User(_) | Entry::Ending(_))).collect();
    let [Entry::Question(first), Entry::Plan(plan), Entry::Command(moved), Entry::Question(waiting)] =
        cards.as_slice()
    else {
        panic!("two questions, a plan and a command: {cards:#?}");
    };
    assert_eq!(first.answer.as_deref(), Some("All of them"), "the answer without `Answer: `");
    assert!(waiting.is_waiting());
    assert_eq!(waiting.first_pick(), Some(1), "the suggested option is picked");
    assert_eq!(plan.version(), 1);
    assert!(plan.is_approved);
    assert_eq!(plan_chip(&plan.plan), "Big · 2 tasks · 2 waves");
    assert_eq!(hints::line(moved).title, "Moved T1 to review");
    assert!(moved.is_lookup, "not a shell command");
    assert_eq!(plan_look(plan, None, 1), PlanLook::Approved { done: 0, total: 2 });
}

#[test]
fn a_waiting_card_is_the_state_of_the_task() {
    let mut session = opened(vec![Message::user("Load OpenRouter models")]);
    let now = Instant::now();
    session.start(&"Go on".into(), now);
    session.apply(Event::ToolStarted { call: call("a1", "ask", question("Which providers?", 0)) }, now);
    assert!(matches!(session.entries.last(), Some(Entry::Question(card)) if card.is_waiting()));
    assert!(!session.rows().contains(&Row::Thinking), "the card says that it waits, not Thinking");

    session.apply(
        Event::ToolFinished {
            call_id: "a1".into(),
            output: "Answer: Only OpenRouter\n[exit 0, 0.0s]".into(),
        },
        now,
    );
    let Some(Entry::Question(card)) = session.entries.last() else { panic!("still a card") };
    assert_eq!(card.answer.as_deref(), Some("Only OpenRouter"));
    assert!(session.rows().contains(&Row::Thinking), "the agent goes on");

    // A newer submit replaces the older one; a fix of an approved plan is a whole card again.
    session.apply(Event::ToolStarted { call: call("p1", "plan", submit()) }, now);
    session
        .apply(Event::ToolFinished { call_id: "p1".into(), output: "Approved.\n[exit 0, 0.0s]".into() }, now);
    session.apply(Event::ToolStarted { call: call("p2", "plan", submit()) }, now);
    let plans: Vec<_> = session
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Plan(card) => Some(card.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(plans.iter().map(|card| card.version()).collect::<Vec<_>>(), [1, 2]);
    let mut current = plans[1].plan.clone();
    current.approved = Some(1);
    assert_eq!(plan_look(&plans[0], Some(&current), 2), PlanLook::Approved { done: 0, total: 2 });
    assert_eq!(plan_look(&plans[1], Some(&current), 2), PlanLook::Waiting { is_fix: true });
}

#[test]
fn other_plan_actions_are_plain_lines() {
    let actions = [
        (json!({"action": "task", "id": "T3", "status": "review"}), "Moved T3 to review"),
        (json!({"action": "task", "id": "T3", "status": "building"}), "Started T3"),
        (
            json!({"action": "decide", "text": "Grey it", "source": "user", "evidence": "D5"}),
            "Recorded a decision",
        ),
        (json!({"action": "tiny", "reason": "a typo", "files": ["a.rs"]}), "Plan: tiny change"),
        (json!({"action": "finish"}), "Finished the plan"),
        (json!({"action": "show"}), "Read the plan"),
    ];
    for (input, label) in actions {
        let session = opened(vec![reply(vec![call("c", "plan", input)]), output("c", "ok\n[exit 0, 0.0s]")]);
        let Some(Entry::Command(command)) = session.entries.last() else { panic!("a command line") };
        assert_eq!(hints::line(command).title, label);
        assert_eq!(hints::step_title(command), label);
    }
}

struct NoPicker;

impl Render for NoPicker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Chat<'a> {
    app: Entity<AppState>,
    cx: &'a mut VisualTestContext,
    id: String,
    _home: TempDir,
    _tokio: Runtime,
}

/// `plan`: the plan the session keeps, as the `plan` tool writes it.
fn open(messages: Vec<Message>, plan: Option<Value>, cx: &mut TestAppContext) -> Chat<'_> {
    let home = tempdir().unwrap();
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    for message in messages {
        session.transcript.push(message);
    }
    session.save().unwrap();
    let id = session.info.id.clone();
    if let Some(plan) = plan {
        let file = home.path().join("sessions").join(&id).join("plan.json");
        std::fs::write(file, plan.to_string()).unwrap();
    }
    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), support::test_keys("pipeline-cards"));
    // A model that needs no key, so that a message the app sends starts a task. Nothing answers it.
    let mut settings = backend.settings().unwrap();
    settings.model = "ollama::qwen3-coder:30b".into();
    backend.save_settings(&settings).unwrap();
    let bridge = Bridge::new(backend, tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| {
        actions::bind_keys(cx);
        theme::apply(&app.read(cx).preferences.clone(), cx);
    });
    let (_, cx) = cx.add_window_view(|window, cx| {
        let picker = cx.new(|_| NoPicker).into();
        SessionView::new(app.clone(), picker, window, cx)
    });
    cx.simulate_resize(size(px(900.0), px(1400.0)));
    app.update(cx, |app, cx| app.open_session(&id, cx));
    cx.run_until_parked();
    Chat { app, cx, id, _home: home, _tokio: tokio }
}

impl Chat<'_> {
    /// Waits for what runs on the threads of tokio.
    fn wait_for(&mut self, done: impl Fn(&SessionState) -> bool) -> bool {
        for _ in 0..200 {
            self.cx.run_until_parked();
            let id = self.id.clone();
            if self.app.read_with(self.cx, |app, _| {
                app.session().filter(|session| session.info.id == id).is_some_and(&done)
            }) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    fn click(&mut self, selector: &'static str) {
        let bounds = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is on screen"));
        self.cx.simulate_click(bounds.center(), Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_question_card_shows_the_suggested_answer_picked(cx: &mut TestAppContext) {
    let chat = open(transcript(), None, cx);
    assert!(chat.cx.debug_bounds("question-card").is_some(), "the waiting question is a card");
    assert!(chat.cx.debug_bounds("question-answered").is_some(), "the answered one is a line");
    assert!(chat.cx.debug_bounds("question-option-1-picked").is_some(), "the suggested option is picked");
    assert!(chat.cx.debug_bounds("question-option-0").is_some());
    assert!(chat.cx.debug_bounds("plan-folded").is_some(), "the approved plan folds");
}

#[gpui_kit::test]
fn picking_and_answering_with_no_agent_waiting_sends_a_message(cx: &mut TestAppContext) {
    let mut chat = open(transcript(), None, cx);
    chat.cx.executor().allow_parking();
    chat.click("question-option-0");
    assert!(chat.cx.debug_bounds("question-option-0-picked").is_some(), "a click picks");
    chat.cx.simulate_keystrokes("down enter");
    let message = "Answer to “Show a provider without a key?”: Only OpenRouter";
    let is_sent =
        chat.wait_for(|session| session.entries.iter().any(|entry| *entry == Entry::User(message.into())));
    assert!(is_sent, "↓ moved the pick, Enter answered, and the answer went as a message");
}

#[gpui_kit::test]
fn approve_sends_a_message_when_no_task_waits(cx: &mut TestAppContext) {
    let messages = vec![Message::user("Load OpenRouter models"), reply(vec![call("p1", "plan", submit())])];
    // The plan as the tool kept it, after a restart: no task waits for the answer.
    let mut plan = submit();
    plan["version"] = json!(1);
    plan.as_object_mut().unwrap().remove("action");
    let mut chat = open(messages, Some(plan), cx);
    let loaded = chat.wait_for(|session| session.plan.as_ref().is_some_and(|plan| plan.version == 1));
    assert!(loaded, "the plan is read when the session opens");
    chat.cx.executor().allow_parking();
    assert!(chat.cx.debug_bounds("plan-card").is_some(), "the plan waits on its card");
    chat.click("plan-approve");
    let is_sent = chat.wait_for(|session| {
        let sent =
            session.entries.iter().any(|entry| *entry == Entry::User("Approved plan v1. Start.".into()));
        let approved =
            session.entries.iter().any(|entry| matches!(entry, Entry::Plan(card) if card.is_approved));
        sent && approved
    });
    assert!(is_sent, "approve_plan returns false, so the approval goes as a message");
    let approved =
        chat.wait_for(|session| session.plan.as_ref().is_some_and(|plan| plan.approved == Some(1)));
    assert!(approved, "the plan is read again after the approval");
    assert!(chat.cx.debug_bounds("plan-folded").is_some(), "the approved plan folds");
}

#[gpui_kit::test]
fn esc_answers_with_the_suggested_option(cx: &mut TestAppContext) {
    let mut chat = open(transcript(), None, cx);
    chat.cx.executor().allow_parking();
    chat.click("question-option-0");
    chat.cx.simulate_keystrokes("escape");
    let message = "Answer to “Show a provider without a key?”: Only OpenRouter";
    let is_sent =
        chat.wait_for(|session| session.entries.iter().any(|entry| *entry == Entry::User(message.into())));
    assert!(is_sent, "Esc skips: the suggested answer is used, not the picked one");
    assert!(chat.cx.debug_bounds("question-card").is_none(), "the card folded");
}

/// The index of the question card of this call.
fn question_at(session: &SessionState, call_id: &str) -> usize {
    session
        .entries
        .iter()
        .position(|entry| matches!(entry, Entry::Question(card) if card.call_id == call_id))
        .unwrap()
}

#[test]
fn questions_are_numbered_within_their_turn() {
    let session = opened(vec![
        Message::user("Load OpenRouter models"),
        reply(vec![call("a1", "ask", question("Which providers?", 0))]),
        output("a1", "Answer: All of them\n[exit 0, 0.0s]"),
        reply(vec![call("a2", "ask", question("Cache the lists?", 0))]),
        output("a2", "Answer: All of them\n[exit 0, 0.0s]"),
        reply(vec![call("a3", "ask", question("Show a provider without a key?", 1))]),
    ]);
    let numbers: Vec<_> = ["a1", "a2", "a3"]
        .iter()
        .map(|id| question_number(&session.entries, question_at(&session, id)))
        .collect();
    assert_eq!(numbers, [Some((1, 3)), Some((2, 3)), Some((3, 3))]);
    assert_eq!(number_label((3, 3)), Some("Question 3".into()), "the newest: how many follow is not known");
    assert_eq!(number_label((1, 3)), Some("Question 1 of 3".into()));
    assert_eq!(number_label((1, 1)), None, "the only question is just a Question");

    let next_turn = opened(vec![
        Message::user("Load OpenRouter models"),
        reply(vec![call("a1", "ask", question("Which providers?", 0))]),
        output("a1", "Answer: All of them\n[exit 0, 0.0s]"),
        Message::user("Now the picker"),
        reply(vec![call("a2", "ask", question("Cache the lists?", 0))]),
    ]);
    let at = question_at(&next_turn, "a2");
    assert_eq!(question_number(&next_turn.entries, at), Some((1, 1)), "a message of the user starts again");

    let mut relayed = question("Which file?", 0);
    relayed["from"] = json!("SDE · T2 picker");
    let askers = opened(vec![
        Message::user("Load OpenRouter models"),
        reply(vec![call("a1", "ask", question("Which providers?", 0))]),
        output("a1", "Answer: All of them\n[exit 0, 0.0s]"),
        reply(vec![call("a2", "ask", relayed)]),
    ]);
    let at = question_at(&askers, "a2");
    assert_eq!(question_number(&askers.entries, at), Some((1, 1)), "counted per asker");
}

#[test]
fn a_waiting_question_changes_the_composer_placeholder() {
    let session = opened(transcript());
    assert!(session.waits_for_answer());
    assert_eq!(ANSWER_PLACEHOLDER, "Reply, or pick an answer above…");
    let mut answered = transcript();
    answered.push(output("a2", "Answer: Only OpenRouter\n[exit 0, 0.0s]"));
    assert!(!opened(answered).waits_for_answer(), "answered: the usual placeholder");
}

fn task(id: &str, title: &str, files: &[&str]) -> PlanTask {
    serde_json::from_value(json!({"id": id, "title": title, "files": files, "check": "new_test"})).unwrap()
}

#[test]
fn a_plan_fix_marks_what_it_adds_changes_keeps_and_removes() {
    let approved = [
        task("T1", "Load model lists", &["llm/*"]),
        task("T2", "Picker", &["picker/*"]),
        task("T3", "Docs", &["README.md"]),
    ];
    let fix = [
        task("T1", "Load model lists", &["llm/*"]),
        task("T2", "Picker", &["picker/*", "theme.rs"]),
        task("T4", "Cache", &["cache.rs"]),
    ];
    let changes: Vec<_> = fix.iter().map(|task| task_change(&approved, task)).collect();
    assert_eq!(changes, [TaskChange::Same, TaskChange::Changed, TaskChange::Added]);
    let removed: Vec<&str> = removed_tasks(&approved, &fix).iter().map(|task| task.id.as_str()).collect();
    assert_eq!(removed, ["T3"]);
    let marks: Vec<_> = [TaskChange::Added, TaskChange::Changed, TaskChange::Same, TaskChange::Removed]
        .map(TaskChange::mark)
        .to_vec();
    assert_eq!(marks, ["+", "~", "=", "−"]);
    assert_eq!(change_summary(&approved, &fix), "1 new · 1 changed · 1 removed · 1 the same");
}

#[gpui_kit::test]
fn a_plan_fix_shows_its_changes_against_the_approved_plan(cx: &mut TestAppContext) {
    let mut fix = submit();
    fix["tasks"][1]["files"] = json!(["model_picker/*", "theme.rs"]);
    let messages = vec![
        Message::user("Load OpenRouter models"),
        reply(vec![call("p1", "plan", submit())]),
        output("p1", "The user approved plan v1.\n[exit 0, 0.0s]"),
        Message::user("Also change the theme"),
        reply(vec![call("p2", "plan", fix.clone())]),
    ];
    let mut plan = fix;
    plan["version"] = json!(2);
    plan["approved"] = json!(1);
    plan.as_object_mut().unwrap().remove("action");
    let mut chat = open(messages, Some(plan), cx);
    let loaded = chat.wait_for(|session| session.plan.as_ref().is_some_and(|plan| plan.version == 2));
    assert!(loaded, "the plan is read when the session opens");
    assert!(chat.cx.debug_bounds("plan-card").is_some(), "v2 waits on its card");
    assert!(chat.cx.debug_bounds("plan-fix-summary").is_some(), "with what it changes");
}

#[test]
fn a_risky_question_without_a_suggestion_starts_with_nothing_picked() {
    let mut risky = question("Delete the price table?", 0);
    risky["risky"] = json!(true);
    risky.as_object_mut().unwrap().remove("suggested");
    let session = opened(vec![Message::user("Prices"), reply(vec![call("r1", "ask", risky.clone())])]);
    let Some(Entry::Question(card)) = session.entries.last() else { panic!("a card") };
    assert_eq!(card.first_pick(), None, "one Enter must not choose for the user");
    assert_eq!(card.key_hint(), "↑↓ move · Enter answers", "Esc has no suggested answer to use");

    risky["suggested"] = json!(1);
    let session = opened(vec![Message::user("Prices"), reply(vec![call("r1", "ask", risky)])]);
    let Some(Entry::Question(card)) = session.entries.last() else { panic!("a card") };
    assert_eq!(card.first_pick(), Some(1), "a risky question may still suggest");

    let session = opened(transcript());
    let Some(Entry::Question(safe)) = session.entries.last() else { panic!("a card") };
    assert!(safe.key_hint().contains("Esc skips"));
}

#[gpui_kit::test]
fn a_risky_question_is_answered_only_after_a_pick(cx: &mut TestAppContext) {
    let mut risky = question("Delete the price table?", 0);
    risky["risky"] = json!(true);
    risky.as_object_mut().unwrap().remove("suggested");
    let messages = vec![Message::user("Prices"), reply(vec![call("r1", "ask", risky)])];
    let mut chat = open(messages, None, cx);
    chat.cx.executor().allow_parking();
    assert!(chat.cx.debug_bounds("question-option-0-picked").is_none(), "nothing picked");
    chat.click("question-option-1");
    assert!(chat.cx.debug_bounds("question-option-1-picked").is_some(), "a click picks");
    chat.cx.simulate_keystrokes("enter");
    let message = "Answer to “Delete the price table?”: Only OpenRouter";
    let is_sent =
        chat.wait_for(|session| session.entries.iter().any(|entry| *entry == Entry::User(message.into())));
    assert!(is_sent, "Enter answers with the picked option");
}

#[test]
fn the_plan_card_says_where_the_work_happens() {
    let ready = start_choices(Some(&Preflight::Ready), false, false, 1);
    assert_eq!(ready.approve, ("Approve and start".into(), BeforeRun::Nothing));
    assert_eq!((ready.notice, ready.other), (None, None));
    assert!(ready.note.contains("your folder stays as it is"));

    let files = vec!["a.rs".to_owned(), "b.rs".into(), "c.rs".into()];
    let dirty = start_choices(Some(&Preflight::Uncommitted { files }), false, false, 1);
    assert_eq!(
        dirty.notice.as_deref(),
        Some("You have changes in 3 files (a.rs, b.rs, …) that are not committed.")
    );
    assert_eq!(dirty.approve.1, BeforeRun::CommitChanges);
    assert_eq!(dirty.other.map(|other| other.1), Some(BeforeRun::Nothing));

    let no_git = start_choices(Some(&Preflight::NotGit), false, false, 1);
    assert_eq!(no_git.approve.1, BeforeRun::InitGit);
    assert_eq!(no_git.other.map(|other| other.1), Some(BeforeRun::NoRun));

    let fix = start_choices(Some(&Preflight::NotGit), true, true, 2);
    assert_eq!(fix.approve, ("Approve v2".into(), BeforeRun::Nothing), "the run has started: only approve");
}

#[gpui_kit::test]
fn without_git_the_user_chooses_how_to_start(cx: &mut TestAppContext) {
    let messages = vec![Message::user("Load OpenRouter models"), reply(vec![call("p1", "plan", submit())])];
    let mut plan = submit();
    plan["version"] = json!(1);
    plan.as_object_mut().unwrap().remove("action");
    let mut chat = open(messages, Some(plan), cx);
    let loaded = chat.wait_for(|session| session.preflight == Some(Preflight::NotGit));
    assert!(loaded, "the card knows the folder has no git");
    chat.cx.executor().allow_parking();
    assert!(chat.cx.debug_bounds("plan-folder-notice").is_some(), "and says so");
    chat.click("plan-approve-other");
    let approved =
        chat.wait_for(|session| session.plan.as_ref().is_some_and(|plan| plan.approved == Some(1)));
    assert!(approved, "Start without git approves");
    assert!(chat.wait_for(|session| session.run.is_none()), "with no run");
}

#[test]
fn run_and_agent_calls_say_what_they_did() {
    assert_eq!(run_label(&json!({"action": "merge", "task": "T1"})), "Merged T1");
    assert_eq!(run_label(&json!({"action": "worktree", "task": "T2"})), "Made a worktree for T2");
    assert_eq!(run_label(&json!({"action": "status"})), "Checked the run");
    assert_eq!(
        agent_label(&json!({"action": "start", "name": "Cache", "task": "T2"})),
        "Started helper Cache for T2"
    );
    assert_eq!(agent_label(&json!({"action": "start", "name": "Reviewer"})), "Started helper Reviewer");
    assert_eq!(agent_label(&json!({"action": "wait"})), "Waited for helpers");
}
