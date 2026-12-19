//! Story F5: the output pane in a window.

use std::time::{Duration, Instant};

use codez_app::{
    app::AppState,
    bridge::Bridge,
    features::output::{OutputPane, state::Row},
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Event, Message, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{
    Entity, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point,
    prelude::*, px, size,
};
use serde_json::json;
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

const LINES: usize = 100_000;

/// Saves a session with one command that printed a lot.
fn save_session(home: &TempDir) -> String {
    let mut session = SessionStore::new(home.path().join("sessions")).create(home.path()).unwrap();
    let input = json!({ "command": "cargo test" });
    let call = ToolCall { id: "a".into(), tool: "bash".into(), input, signatures: Vec::new() };
    let output: String =
        (0..LINES).map(|line| format!("test number::{line}::checks_something ... ok\n")).collect();
    session.transcript.push(Message::User { text: "Run the tests".into(), attached: Vec::new() });
    session
        .transcript
        .push(Message::Assistant(AssistantMessage { tool_calls: vec![call], ..AssistantMessage::default() }));
    session.transcript.push(Message::Output { call_id: "a".into(), text: format!("{output}[exit 0, 9.8s]") });
    session.save().unwrap();
    session.info.id
}

fn open<'a>(
    home: &TempDir,
    tokio: &Runtime,
    cx: &'a mut TestAppContext,
) -> (Entity<AppState>, Entity<OutputPane>, &'a mut VisualTestContext) {
    let id = save_session(home);
    let bridge = Bridge::new(Backend::new(home.path(), Keys::new("codez-test-pane")), tokio.handle().clone());
    cx.update(gpui_kit::init);
    let app = cx.new(|_| AppState::new(home.path().into(), bridge));
    cx.update(|cx| theme::apply(&app.read(cx).preferences.clone(), cx));
    let (pane, cx) = cx.add_window_view(|_, cx| OutputPane::new(app.clone(), cx));
    cx.simulate_resize(size(px(400.0), px(800.0)));
    app.update(cx, |app, cx| app.open_session(&id, cx));
    cx.run_until_parked();
    (app, pane, cx)
}

fn rows(pane: &Entity<OutputPane>, cx: &mut VisualTestContext) -> Vec<Row> {
    cx.run_until_parked();
    pane.read_with(cx, |pane, _| pane.log.rows.clone())
}

/// A point near the left edge of a row.
fn place(pane: &Entity<OutputPane>, row: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.run_until_parked();
    let bounds = pane.read_with(cx, |pane, _| pane.list.bounds_for_item(row)).expect("it is on screen");
    point(bounds.left() + px(60.0), bounds.bottom() - px(14.0))
}

fn click(place: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_hundred_thousand_lines_stay_fast(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (_, pane, cx) = open(&home, &tokio, cx);
    assert_eq!(rows(&pane, cx).len(), 5, "the folder, the command, the button, the end and the edge");
    let started = Instant::now();
    let more = place(&pane, 2, cx);
    click(more, cx);
    eprintln!("all lines show after {:?}", started.elapsed());
    assert_eq!(rows(&pane, cx).len(), LINES / 100 + 3);

    let started = Instant::now();
    const FRAMES: u32 = 50;
    for _ in 0..FRAMES {
        pane.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }
    let frame = started.elapsed() / FRAMES;
    eprintln!("a frame takes {frame:?}");
    assert!(frame < Duration::from_millis(50), "drawing must not go through every line: {frame:?}");
}

#[gpui_kit::test]
fn a_click_on_a_command_folds_its_card(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (_, pane, cx) = open(&home, &tokio, cx);
    let whole = rows(&pane, cx);

    let output = place(&pane, 3, cx);
    click(output, cx);
    assert_eq!(rows(&pane, cx), whole, "a click on the output folds nothing");

    let head = place(&pane, 1, cx);
    click(head, cx);
    assert!(matches!(rows(&pane, cx)[..], [Row::Folder(_), Row::Head { is_open: Some(false), .. }]));

    let head = place(&pane, 1, cx);
    click(head, cx);
    assert_eq!(rows(&pane, cx), whole);
}

#[gpui_kit::test]
fn live_output_follows_the_end_unless_the_user_scrolled_up(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (app, pane, cx) = open(&home, &tokio, cx);
    let run = |id: &str, cx: &mut VisualTestContext| {
        app.update(cx, |app, cx| {
            let input = json!({ "command": "ls" });
            let call = ToolCall { id: id.into(), tool: "bash".into(), input, signatures: Vec::new() };
            let output = "one\ntwo\nthree\nfour\n[exit 0, 0.1s]".into();
            let session = app.session_mut().unwrap();
            session.apply(Event::ToolStarted { call }, Instant::now());
            session.apply(Event::ToolFinished { call_id: id.into(), output }, Instant::now());
            cx.notify();
        });
        cx.run_until_parked();
    };
    let is_at_end = |cx: &mut VisualTestContext| {
        pane.read_with(cx, |pane, _| pane.list.is_scrolled_to_end()) == Some(true)
    };
    app.update(cx, |app, _| app.session_mut().unwrap().start(&"go".into(), Instant::now()));
    for command in 0..20 {
        run(&format!("b{command}"), cx);
    }
    assert!(is_at_end(cx), "it shows the end");

    let position = point(px(50.0), px(400.0));
    let delta = ScrollDelta::Pixels(point(px(0.0), px(500.0)));
    cx.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    cx.run_until_parked();
    let top = |cx: &mut VisualTestContext| {
        pane.read_with(cx, |pane, _| {
            let top = pane.list.logical_scroll_top();
            (top.item_ix, top.offset_in_item)
        })
    };
    let before = top(cx);
    assert!(!is_at_end(cx), "the user scrolled up");
    run("c", cx);
    assert_eq!(top(cx), before, "what the user reads stays where it is");
}
