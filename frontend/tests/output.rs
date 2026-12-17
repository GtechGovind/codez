//! Story F5: the output pane.

use std::{path::PathBuf, time::Instant};

use codez_app::{
    actions::{SHORTCUTS, UserAction},
    app::{CommandResult, SessionState},
    features::output::state::{OutputState, Tab, Verdict, result_text, verdict},
    preferences::Preferences,
};
use codez_backend::domain::{Event, SessionDetails, SessionInfo, ToolCall, Usage};
use serde_json::json;

fn session() -> SessionState {
    let info = SessionInfo {
        id: "one".into(),
        folder: PathBuf::from("C:/project"),
        title: String::new(),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        created_at: 0,
        updated_at: 0,
        usage: Usage::default(),
    };
    let mut session = SessionState::new(SessionDetails { info, messages: Vec::new() });
    session.start("run the tests", Instant::now());
    session
}

fn start(session: &mut SessionState, id: &str, command: &str) {
    let input = json!({ "command": command });
    let call = ToolCall { id: id.into(), tool: "bash".into(), input, signatures: Vec::new() };
    session.apply(Event::ToolStarted { call }, Instant::now());
}

fn finish(session: &mut SessionState, id: &str, output: &str) {
    let finished = Event::ToolFinished { call_id: id.into(), output: output.into() };
    session.apply(finished, Instant::now());
}

#[test]
fn main_key_j_toggles_the_pane() {
    let shortcut = SHORTCUTS.iter().find(|shortcut| shortcut.binding == "secondary-j").unwrap();
    assert_eq!(shortcut.action, UserAction::ToggleOutputPane);

    // What `AppState::run` does for this action needs a window, so this is only its effect.
    let home = tempfile::tempdir().unwrap();
    let mut preferences = Preferences::default();
    for is_open in [true, false] {
        preferences.output_pane_open ^= true;
        preferences.save(home.path()).unwrap();
        assert_eq!(Preferences::load(home.path()).output_pane_open, is_open, "it is remembered");
    }
}

#[test]
fn output_streams_into_the_pane() {
    let mut session = session();
    let mut pane = OutputState::default();
    assert_eq!(pane.shown(&session), None);

    start(&mut session, "a", "cargo test");
    pane.read_lines(&session);
    let shown = session.commands().nth(pane.shown(&session).unwrap()).unwrap();
    assert_eq!(shown.text, "cargo test");
    assert_eq!(result_text(shown), None, "it still runs");
    assert!(pane.lines.is_empty());

    finish(&mut session, "a", "running 2 tests\n\tfirst ... ok\nsecond ... ok\n[exit 0, 1.2s]");
    assert!(pane.read_lines(&session));
    let lines: Vec<&str> = pane.lines.iter().map(AsRef::as_ref).collect();
    assert_eq!(lines, ["running 2 tests", "    first ... ok", "second ... ok"]);
    let shown = session.commands().nth(pane.shown(&session).unwrap()).unwrap();
    assert_eq!(result_text(shown).unwrap(), "exit 0 · 1.2s");
    assert!(!pane.read_lines(&session), "the lines are split only once");
}

#[test]
fn a_click_shows_that_command() {
    let mut session = session();
    for id in ["a", "b", "c"] {
        start(&mut session, id, id);
        finish(&mut session, id, "\n[exit 0, 0.1s]");
    }
    let mut pane = OutputState::default();
    pane.tab = Tab::AllCommands;
    assert_eq!((pane.shown(&session), pane.others(&session)), (Some(2), vec![0, 1]));

    pane.pick(&session, 0);
    assert_eq!((pane.shown(&session), pane.tab), (Some(0), Tab::Output));
    assert_eq!(pane.others(&session), [1, 2]);

    start(&mut session, "d", "d");
    assert_eq!(pane.shown(&session), Some(3), "a command that starts is shown");
    pane.pick(&session, 1);
    assert_eq!(pane.shown(&session), Some(1), "also while another command runs");
}

#[test]
fn results_and_verdicts_are_readable() {
    let mut session = session();
    start(&mut session, "a", "sleep 500");
    finish(&mut session, "a", "[killed after 120s timeout]");
    let command = session.commands().next().unwrap();
    assert_eq!(command.result, Some(CommandResult::TimedOut { seconds: 120.0 }));
    assert_eq!(result_text(command).unwrap(), "timed out · 120.0s");

    assert_eq!(verdict("test a ... ok"), Some((11..13, Verdict::Good)));
    assert_eq!(verdict("test a ... FAILED"), Some((11..17, Verdict::Bad)));
    assert_eq!(verdict("error[E0308]: mismatched types"), Some((0..5, Verdict::Bad)));
    assert_eq!(verdict("a book"), None);
}
