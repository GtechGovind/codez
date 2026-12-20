//! Story F5: the output pane in a window.

use std::time::{Duration, Instant};

use codez_app::{
    app::{AppEvent, AppState},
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
    assert_eq!(rows(&pane, cx).len(), 2, "the turn and the command, which went well and is closed");
    click(place(&pane, 1, cx), cx);
    assert_eq!(rows(&pane, cx).len(), 6, "the box: its top, the end of the output, the button and its foot");
    let started = Instant::now();
    let more = place(&pane, 4, cx);
    click(more, cx);
    eprintln!("all lines show after {:?}", started.elapsed());
    assert_eq!(rows(&pane, cx).len(), LINES / 100 + 4);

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
fn a_click_on_a_command_opens_it_and_a_click_on_a_turn_folds_it(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (_, pane, cx) = open(&home, &tokio, cx);
    let closed = rows(&pane, cx);
    assert!(matches!(closed[..], [Row::Turn { is_open: true, .. }, Row::Head { is_open: Some(false), .. }]));

    click(place(&pane, 1, cx), cx);
    let open = rows(&pane, cx);
    assert!(matches!(open[1], Row::Head { is_open: Some(true), .. }));
    click(place(&pane, 3, cx), cx);
    assert_eq!(rows(&pane, cx), open, "a click on the output closes nothing");

    click(place(&pane, 1, cx), cx);
    assert_eq!(rows(&pane, cx), closed);

    click(place(&pane, 0, cx), cx);
    assert!(matches!(rows(&pane, cx)[..], [Row::Turn { is_open: false, .. }]));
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

#[gpui_kit::test]
fn a_command_clicked_in_the_chat_opens_its_folded_turn(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (app, pane, cx) = open(&home, &tokio, cx);
    app.update(cx, |app, cx| {
        let session = app.session_mut().unwrap();
        session.start(&"go on".into(), Instant::now());
        let call = ToolCall {
            id: "b".into(),
            tool: "bash".into(),
            input: json!({ "command": "ls" }),
            signatures: Vec::new(),
        };
        session.apply(Event::ToolStarted { call }, Instant::now());
        session.apply(
            Event::ToolFinished { call_id: "b".into(), output: "src\n[exit 0, 0.1s]".into() },
            Instant::now(),
        );
        cx.notify();
    });
    assert!(matches!(rows(&pane, cx)[0], Row::Turn { is_open: false, .. }), "the turn before is folded");

    app.update(cx, |app, cx| app.show_commands(0..1, cx));
    let rows = rows(&pane, cx);
    assert!(matches!(rows[0], Row::Turn { is_open: true, .. }));
    assert!(matches!(rows[1], Row::Head { card: 0, is_open: Some(true), .. }), "{rows:?}");
}

#[gpui_kit::test]
fn in_chat_on_an_open_turn_asks_the_chat_and_keeps_the_turn_open(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (app, pane, cx) = open(&home, &tokio, cx);
    let asked = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = asked.clone();
    cx.update(|_, cx| {
        cx.subscribe(&app, move |_, event: &AppEvent, _| {
            if let AppEvent::ShowInChat(entry) = event {
                seen.set(Some(*entry));
            }
        })
        .detach()
    });
    cx.run_until_parked();
    let bounds = pane.read_with(cx, |pane, _| pane.list.bounds_for_item(0)).expect("the turn is on screen");
    click(point(bounds.right() - px(55.0), bounds.top() + px(20.0)), cx);
    assert_eq!(asked.get(), Some(0), "the message of the turn is the first entry");
    assert!(matches!(rows(&pane, cx)[0], Row::Turn { is_open: true, .. }), "the turn did not fold");
}
