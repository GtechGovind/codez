//! Pipeline phase 1: the Progress tab of the side panel.

use std::{collections::HashSet, time::Instant};

use codez_app::{
    app::AppState,
    bridge::Bridge,
    features::output::{
        OutputPane,
        progress::{ProgressView, icon_of, status_line, tab_label, waves},
        state::Tab,
    },
    theme,
};
use codez_backend::{
    Backend,
    domain::{
        AssistantMessage, Check, Choice, Event, Message, OpenQuestion, Plan, PlanTask, Question, Size,
        TaskStatus, ToolCall,
    },
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, prelude::*, px, size};
use serde_json::json;
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

fn task(id: &str, needs: &[&str], status: TaskStatus) -> PlanTask {
    PlanTask {
        id: id.into(),
        title: format!("task {id}"),
        files: Vec::new(),
        needs: needs.iter().map(|need| (*need).to_owned()).collect(),
        check: Check::NewTest,
        status,
        owner: None,
        note: String::new(),
        redos: 0,
    }
}

fn plan(tasks: Vec<PlanTask>) -> Plan {
    Plan {
        version: 2,
        size: Size::Big,
        sees: vec!["A picker".into()],
        risks: Vec::new(),
        not_included: Vec::new(),
        tasks,
        decisions: Vec::new(),
        baseline: String::new(),
        approved: Some(2),
        is_finished: false,
    }
}

/// The plan of the design: T1 done, T2 in review, T3 redo, T4 building, T5 blocked by T3.
fn design_plan() -> Plan {
    let mut tasks = vec![
        task("T1", &[], TaskStatus::Done),
        task("T2", &[], TaskStatus::Review),
        task("T3", &["T1"], TaskStatus::Redo),
        task("T4", &["T1", "T2"], TaskStatus::Building),
        task("T5", &["T3"], TaskStatus::Blocked),
    ];
    tasks[2].redos = 1;
    tasks[2].note = "reviewer: check 2 has no screenshot".into();
    tasks[2].owner = Some("sde-3".into());
    plan(tasks)
}

fn question(id: &str, session_id: &str, times_out_at: Option<u64>) -> OpenQuestion {
    OpenQuestion {
        id: id.into(),
        session_id: session_id.into(),
        question: Question {
            question: "providers without a key?".into(),
            context: String::new(),
            options: vec![Choice { label: "Hide them".into(), detail: String::new() }],
            multi: false,
            suggested: Some(0),
            risky: false,
            from: String::new(),
        },
        asked_at: 0,
        times_out_at,
    }
}

#[test]
fn the_label_counts_done_tasks_of_those_not_dropped() {
    assert_eq!(tab_label(&design_plan()), "Progress 1/5");
    let mut plan = design_plan();
    plan.tasks[4].status = TaskStatus::Dropped;
    plan.tasks[1].status = TaskStatus::Done;
    assert_eq!(tab_label(&plan), "Progress 2/4");
}

#[test]
fn waves_come_from_the_needs() {
    assert_eq!(waves(&design_plan()), Some(vec![vec![0, 1], vec![2, 3], vec![4]]));
    // A task later in the list may be needed by an earlier one.
    let plan = plan(vec![task("T1", &["T2"], TaskStatus::Todo), task("T2", &[], TaskStatus::Todo)]);
    assert_eq!(waves(&plan), Some(vec![vec![1], vec![0]]));
    let round = plan_with_round();
    assert_eq!(waves(&round), None, "needs that go round have no waves");
    let view = ProgressView::new(&round, &[], "s", 0, |_| None);
    assert_eq!(view.groups.len(), 1, "then one list");
    assert_eq!(view.groups[0].title.as_ref(), "TASKS");
    assert_eq!(view.groups[0].tasks.len(), 2);

    let view = ProgressView::new(&design_plan(), &[], "s", 0, |_| None);
    let titles: Vec<&str> = view.groups.iter().map(|group| group.title.as_ref()).collect();
    assert_eq!(titles, ["WAVE 1", "WAVE 2", "WAVE 3"]);
    assert_eq!(view.groups[1].tasks[0].title.as_ref(), "T3  task T3");
    assert_eq!(view.groups[1].tasks[0].owner.as_ref(), "sde-3");
    assert_eq!(view.title.as_ref(), "Plan v2 · Big");
}

fn plan_with_round() -> Plan {
    plan(vec![task("T1", &["T2"], TaskStatus::Todo), task("T2", &["T1"], TaskStatus::Todo)])
}

#[test]
fn a_blocked_task_names_the_needs_that_are_not_done() {
    let plan = design_plan();
    assert_eq!(status_line(&plan, &plan.tasks[4]), "waits for T3 to be merged");
    let mut both = plan.clone();
    both.tasks[4].needs = vec!["T1".into(), "T2".into(), "T3".into()];
    assert_eq!(status_line(&both, &both.tasks[4]), "waits for T2 and T3 to be merged", "T1 is done");
    both.tasks[4].needs.push("T4".into());
    assert_eq!(status_line(&both, &both.tasks[4]), "waits for T2, T3 and T4 to be merged");
}

#[test]
fn every_status_has_its_own_icon_and_words() {
    let all = [
        TaskStatus::Todo,
        TaskStatus::Building,
        TaskStatus::Review,
        TaskStatus::Done,
        TaskStatus::Redo,
        TaskStatus::Blocked,
        TaskStatus::Dropped,
    ];
    let icons: HashSet<_> = all.iter().map(|status| icon_of(*status)).collect();
    assert_eq!(icons.len(), all.len(), "no two statuses look the same");

    let plan = design_plan();
    let line = |status: TaskStatus, redos: u32| {
        let mut task = task("T9", &[], status);
        task.redos = redos;
        status_line(&plan, &task)
    };
    assert_eq!(line(TaskStatus::Todo, 0), "todo");
    assert_eq!(line(TaskStatus::Building, 0), "building");
    assert_eq!(line(TaskStatus::Review, 0), "in review");
    assert_eq!(line(TaskStatus::Done, 0), "done");
    assert_eq!(line(TaskStatus::Redo, 1), "redo 1 of 2");
    assert_eq!(line(TaskStatus::Blocked, 0), "blocked");
    assert_eq!(line(TaskStatus::Dropped, 0), "dropped");
    assert_eq!(status_line(&plan, &plan.tasks[2]), "redo 1 of 2 · reviewer: check 2 has no screenshot");
}

#[test]
fn questions_say_who_answers_and_when_they_time_out() {
    let mut plan = design_plan();
    plan.tasks[2].owner = Some("sub-3".into());
    let questions = [question("ask-1", "own", Some(24 * 60_000)), question("ask-2", "sub-3", None)];
    let view = ProgressView::new(&plan, &questions, "own", 0, |id| (id == "ask-1").then_some(7));
    let [own, sub] = &view.questions[..] else { panic!("two questions") };
    assert_eq!(own.title.as_ref(), "providers without a key?");
    assert_eq!(own.line.as_ref(), "waiting for you · safe, suggested in 24 min");
    assert_eq!(own.entry, Some(7), "Answer goes to its card in the chat");
    assert_eq!(sub.title.as_ref(), "T3 · providers without a key?", "the task of the subchat that asks");
    assert_eq!(sub.line.as_ref(), "lead answering");
    assert_eq!(sub.entry, None);
}

/// Saves a session with an `ask` call that waits.
fn save_session(home: &TempDir) -> String {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    let input = json!({ "question": "providers without a key?", "options": [{"label": "Hide them"}] });
    let call = ToolCall { id: "ask-1".into(), tool: "ask".into(), input, signatures: Vec::new() };
    session.transcript.push(Message::User { text: "Make the picker".into(), attached: Vec::new() });
    session
        .transcript
        .push(Message::Assistant(AssistantMessage { tool_calls: vec![call], ..AssistantMessage::default() }));
    session.save().unwrap();
    session.info.id
}

fn open<'a>(
    home: &TempDir,
    tokio: &Runtime,
    cx: &'a mut TestAppContext,
) -> (Entity<AppState>, Entity<OutputPane>, String, &'a mut VisualTestContext) {
    let id = save_session(home);
    let bridge =
        Bridge::new(Backend::new(home.path(), Keys::new("codez-test-progress")), tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
    let (pane, cx) = cx.add_window_view(|_, cx| OutputPane::new(app.clone(), cx));
    cx.simulate_resize(size(px(400.0), px(800.0)));
    app.update(cx, |app, cx| app.open_session(&id, cx));
    cx.run_until_parked();
    (app, pane, id, cx)
}

fn send(app: &Entity<AppState>, event: Event, cx: &mut VisualTestContext) {
    app.update(cx, |app, cx| {
        app.session_mut().expect("a session is open").apply(event, Instant::now());
        cx.notify();
    });
    cx.run_until_parked();
}

fn labels(pane: &Entity<OutputPane>, cx: &mut VisualTestContext) -> Vec<String> {
    pane.update(cx, |pane, cx| pane.tab_labels(cx))
}

#[gpui_kit::test]
fn the_tab_shows_with_a_plan_and_follows_its_events(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (app, pane, id, cx) = open(&home, &tokio, cx);
    assert_eq!(labels(&pane, cx), ["Terminal", "Files"], "no plan, no tab");

    send(&app, Event::PlanUpdated { plan: Box::new(design_plan()) }, cx);
    assert_eq!(labels(&pane, cx), ["Terminal", "Files", "Progress 1/5"]);
    pane.update(cx, |pane, cx| pane.select_tab(Tab::Progress, cx));
    cx.run_until_parked();
    let view = pane.read_with(cx, |pane, _| pane.progress_view().cloned()).expect("drawn");
    assert_eq!(view.groups.len(), 3);
    assert!(view.questions.is_empty());

    // A question comes, and its card in the chat is the `ask` call.
    let asked = question("ask-1", &id, Some(u64::MAX));
    send(&app, Event::QuestionAsked { question: Box::new(asked) }, cx);
    let view = pane.read_with(cx, |pane, _| pane.progress_view().cloned()).unwrap();
    assert_eq!(view.questions.len(), 1);
    assert!(view.questions[0].entry.is_some(), "Answer scrolls to the card");

    // A task is done: the label and the rows change.
    let mut done = design_plan();
    done.tasks[1].status = TaskStatus::Done;
    send(&app, Event::PlanUpdated { plan: Box::new(done) }, cx);
    assert_eq!(labels(&pane, cx), ["Terminal", "Files", "Progress 2/5"]);
    let view = pane.read_with(cx, |pane, _| pane.progress_view().cloned()).unwrap();
    assert_eq!(view.groups[0].tasks[1].line.as_ref(), "done");

    send(&app, Event::QuestionAnswered { id: "ask-1".into(), answer: "Hide them".into() }, cx);
    let view = pane.read_with(cx, |pane, _| pane.progress_view().cloned()).unwrap();
    assert!(view.questions.is_empty());

    // Drawing again without a change is cheap: the view is not made again.
    let started = Instant::now();
    for _ in 0..50 {
        pane.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    eprintln!("a frame of the Progress tab takes {:?}", started.elapsed() / 50);

    // The plan goes away: so does the tab, and the terminal shows.
    app.update(cx, |app, cx| {
        app.session_mut().unwrap().plan = None;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(labels(&pane, cx), ["Terminal", "Files"]);
    assert_eq!(pane.read_with(cx, |pane, _| pane.tab()), Tab::Terminal);
}
