//! Story F5: which command the output pane shows, and its text.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use codez_app::{
    actions::{SHORTCUTS, UserAction},
    app::{Command, CommandResult, SessionState},
    features::{
        output::state::{
            Change, LEFT_OUT, OutputState, Tab, Verdict, result_text, size_note, text_of, verdict, verdicts,
        },
        session::state::LIVE_OUTPUT,
    },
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

fn print(session: &mut SessionState, id: &str, text: &str) {
    session.apply(Event::ToolOutput { call_id: id.into(), text: text.into() }, Instant::now());
}

fn shown<'a>(pane: &OutputState, session: &'a SessionState) -> &'a Command {
    session.commands().nth(pane.shown(session).unwrap()).unwrap()
}

#[test]
fn output_streams_into_the_pane() {
    let mut session = session();
    let mut pane = OutputState::default();
    assert_eq!(pane.shown(&session), None);

    start(&mut session, "a", "cargo test");
    assert_eq!(pane.update(&session), Change::Command);
    assert_eq!(result_text(shown(&pane, &session)), None, "it still runs");

    for (chunk, so_far) in [("running 2", "running 2"), (" tests\n\tfirst", "running 2 tests\n\tfirst")] {
        print(&mut session, "a", chunk);
        assert_eq!(pane.update(&session), Change::Output);
        assert_eq!(text_of(shown(&pane, &session)), so_far);
        assert_eq!(pane.update(&session), Change::Nothing, "the text is read only once");
    }

    finish(&mut session, "a", "running 2 tests\n\tfirst ... ok\n[exit 0, 1.2s]");
    assert_eq!(pane.update(&session), Change::Output);
    let command = shown(&pane, &session);
    assert_eq!(text_of(command), "running 2 tests\n\tfirst ... ok");
    assert_eq!(size_note(command, 2), "2 lines");
    assert_eq!(result_text(command).unwrap(), "exit 0 · 1.2s");
}

#[test]
fn a_command_that_prints_for_hours_keeps_only_the_end() {
    let mut session = session();
    start(&mut session, "a", "yes");
    for line in 0..100_000 {
        print(&mut session, "a", &format!("line {line}\n"));
    }
    let command = session.commands().next().unwrap();
    assert!((LIVE_OUTPUT - 20..=2 * LIVE_OUTPUT).contains(&command.output.len()));
    assert!(command.output.starts_with("line "), "it starts with a whole line");
    assert!(command.output.ends_with("line 99999\n"));
    assert_eq!(size_note(command, 30_000), "Only the last part is shown");

    finish(&mut session, "a", "line 0\n[exit 0, 1.0s]");
    assert_eq!(size_note(session.commands().next().unwrap(), 1), "1 line");
}

#[test]
fn rows_left_out_are_not_hidden() {
    let mut session = session();
    start(&mut session, "a", "seq 9");
    finish(&mut session, "a", "1\n...[14 bytes cut; full output: C:/a.txt]...\n9\n[exit 0, 0.1s]");
    let command = session.command_mut(0).unwrap();
    assert_eq!(text_of(command), format!("1\n{LEFT_OUT}\n9"));
    assert_eq!(size_note(command, 3), "Rows in the middle are left out");

    // "Show all" loads it.
    let mut pane = OutputState::default();
    pane.update(&session);
    session.command_mut(0).unwrap().full_output = Some("1\n2\n3\n".into());
    assert_eq!(pane.update(&session), Change::Output);
    let command = shown(&pane, &session);
    assert_eq!((text_of(command).as_str(), size_note(command, 12_345).as_str()), ("1\n2\n3", "12,345 lines"));
}

#[test]
fn a_click_shows_that_command() {
    let mut session = session();
    for id in ["a", "b", "c"] {
        start(&mut session, id, id);
        finish(&mut session, id, "[exit 0, 0.1s]");
    }
    let mut pane = OutputState::default();
    pane.tab = Tab::AllCommands;
    assert_eq!((pane.shown(&session), pane.others(&session)), (Some(2), vec![0, 1]));

    pane.pick(&session, 0);
    assert_eq!((pane.shown(&session), pane.tab), (Some(0), Tab::Output));
    assert_eq!(pane.others(&session), [1, 2]);
    assert!(!pane.is_newest(&session), "a link leads back");
    pane.follow_newest();
    assert_eq!(pane.shown(&session), Some(2));
}

#[test]
fn a_new_command_is_shown_unless_the_user_reads() {
    let mut session = session();
    let mut pane = OutputState::default();
    start(&mut session, "a", "a");
    finish(&mut session, "a", "[exit 0, 0.1s]");
    start(&mut session, "b", "b");
    pane.update(&session);
    assert_eq!(pane.shown(&session), Some(1), "it follows the newest");

    // Picked during this task: it stays, also when the task ends.
    pane.pick(&session, 0);
    finish(&mut session, "b", "[exit 0, 0.1s]");
    start(&mut session, "c", "c");
    pane.update(&session);
    assert_eq!((pane.shown(&session), pane.is_newest(&session)), (Some(0), false));
    session.apply(Event::Done { text: String::new() }, Instant::now());
    pane.update(&session);
    assert_eq!(pane.shown(&session), Some(0));

    // The first command of the next task is shown again, and stays after that task.
    session.start("again", Instant::now() + Duration::from_secs(1));
    pane.update(&session);
    start(&mut session, "d", "d");
    pane.update(&session);
    assert_eq!(pane.shown(&session), Some(3));
    session.apply(Event::Stopped, Instant::now());
    pane.update(&session);
    assert_eq!(pane.shown(&session), Some(3), "the old pick does not come back");

    pane.pick(&session, 3);
    session.start("more", Instant::now() + Duration::from_secs(2));
    start(&mut session, "e", "e");
    assert_eq!(pane.shown(&session), Some(4), "picking the newest is the same as following");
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

    let found = verdicts("a ... ok\nerror: no\n");
    assert_eq!(found, [(6..8, Verdict::Good), (9..14, Verdict::Bad)]);
}
