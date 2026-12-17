//! Story F5: the output pane in a window.

use std::time::{Duration, Instant};

use codez_app::{
    app::AppState,
    bridge::Bridge,
    features::output::{OutputPane, text::OutputText},
    preferences::Preferences,
    theme,
};
use codez_backend::{
    Backend,
    domain::{AssistantMessage, Message, ToolCall},
    keys::Keys,
    session::SessionStore,
};
use gpui_kit::{
    Context, Entity, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, Window, black,
    div, point, prelude::*, px, size,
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
    session.transcript.push(Message::User { text: "Run the tests".into() });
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
    let (pane, cx) = cx.add_window_view(|window, cx| OutputPane::new(app.clone(), window, cx));
    cx.simulate_resize(size(px(400.0), px(800.0)));
    app.update(cx, |app, cx| app.open_session(&id, cx));
    cx.run_until_parked();
    (app, pane, cx)
}

#[gpui_kit::test]
fn a_hundred_thousand_lines_stay_fast(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (_, pane, cx) = open(&home, &tokio, cx);
    assert_eq!(
        pane.read_with(cx, |pane, _| pane.terminal.line_count),
        LINES + 2,
        "with the folder and the command"
    );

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
fn a_click_on_a_command_folds_it(cx: &mut TestAppContext) {
    let (home, tokio) = (tempdir().unwrap(), Runtime::new().unwrap());
    let (_, pane, cx) = open(&home, &tokio, cx);
    pane.update(cx, |pane, cx| pane.terminal.scroll_to_row(0, cx));
    cx.run_until_parked();
    let command = |cx: &mut VisualTestContext| {
        pane.read_with(cx, |pane, cx| pane.terminal.area.read(cx).row_bounds(1).unwrap().center())
    };
    let shown = |cx: &mut VisualTestContext| pane.read_with(cx, |pane, cx| pane.terminal.shown(cx));
    let whole = shown(cx);

    let place = command(cx);
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
    assert!(shown(cx).ends_with("\n❯ cargo test"), "only the command is left");

    let place = command(cx);
    cx.simulate_click(place, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shown(cx), whole);

    let output = place + point(px(0.0), px(60.0));
    cx.simulate_click(output, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shown(cx), whole, "a click on the output folds nothing");
}

struct Log(OutputText);

impl Render for Log {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(300.0)).h(px(200.0)).child(self.0.element(black()))
    }
}

/// How many pixels are hidden below what is on screen.
fn hidden_below(log: &Entity<Log>, cx: &mut VisualTestContext) -> f64 {
    cx.run_until_parked();
    log.read_with(cx, |log, cx| log.0.hidden_below(cx))
}

#[gpui_kit::test]
fn live_output_follows_the_end_unless_the_user_scrolled_up(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| theme::apply(&Preferences::default(), cx));
    let (log, cx) = cx.add_window_view(|window, cx| Log(OutputText::new(window, cx)));
    let lines = |count: usize| (0..count).map(|line| format!("line {line}\n")).collect::<String>();
    let follow = |count: usize, cx: &mut VisualTestContext| {
        log.update_in(cx, |log, window, cx| log.0.follow(lines(count), window, cx));
    };

    log.update_in(cx, |log, window, cx| log.0.show(lines(50), true, window, cx));
    assert!(hidden_below(&log, cx) < 1.0, "a running command shows its end");
    follow(100, cx);
    assert!(hidden_below(&log, cx) < 1.0, "and stays there");

    let position = point(px(50.0), px(50.0));
    let delta = ScrollDelta::Pixels(point(px(0.0), px(500.0)));
    cx.simulate_event(ScrollEvent { position, delta, ..ScrollEvent::default() });
    let hidden = hidden_below(&log, cx);
    assert!(hidden > 100.0, "the user scrolled up: {hidden}");
    let line = log.read_with(cx, |log, cx| log.0.line_height(cx));
    follow(110, cx);
    let after = hidden_below(&log, cx);
    assert!((after - hidden - 10.0 * line).abs() < 1.0, "what the user reads stays where it is");

    log.update_in(cx, |log, window, cx| {
        log.0.show("one\ntwo".into(), true, window, cx);
        log.0.follow("one\n2\nthree".into(), window, cx);
    });
    assert_eq!(log.read_with(cx, |log, cx| log.0.shown(cx)), "one\n2\nthree", "a changed end is replaced");

    log.update_in(cx, |log, window, cx| log.0.show(lines(80), false, window, cx));
    assert!(hidden_below(&log, cx) > 1000.0, "a finished command shows its start");
}

#[gpui_kit::test]
fn the_output_can_be_selected_and_copied(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| theme::apply(&Preferences::default(), cx));
    let (log, cx) = cx.add_window_view(|window, cx| Log(OutputText::new(window, cx)));
    log.update_in(cx, |log, window, cx| log.0.show("one\ntwo\nthree".into(), false, window, cx));
    cx.run_until_parked();

    cx.simulate_click(point(px(20.0), px(20.0)), Modifiers::default());
    cx.simulate_keystrokes("secondary-a secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("one\ntwo\nthree"));

    cx.simulate_input("typed");
    assert_eq!(log.read_with(cx, |log, cx| log.0.shown(cx)), "one\ntwo\nthree", "it is read-only");
}
