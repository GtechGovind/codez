//! Story F5: the text of the terminal, and the files that Codez wrote.

use std::{path::PathBuf, time::Instant};

use codez_app::{
    actions::{SHORTCUTS, UserAction},
    app::SessionState,
    features::{
        output::state::{LEFT_OUT, Log, Mark, PROMPT, lines_text, result_text, written_files},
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

/// The whole log again, as it looks when the session is opened now.
fn log_of(session: &SessionState) -> Log {
    let mut log = Log::default();
    log.update(session);
    log
}

#[test]
fn the_terminal_shows_every_command_with_its_output() {
    let mut session = session();
    let mut log = Log::default();
    assert!(log.update(&session));
    assert_eq!(log.text, "C:/project");
    assert!(!log.update(&session), "nothing is new");

    start(&mut session, "a", "cargo test");
    assert!(log.update(&session));
    assert_eq!(log.text, "C:/project\n❯ cargo test\n", "the cursor stands in the last line");

    print(&mut session, "a", "running 2");
    assert!(log.update(&session));
    assert_eq!(log.text, "C:/project\n❯ cargo test\nrunning 2\n");

    finish(&mut session, "a", "running 2 tests\n\tfirst ... ok\n[exit 0, 1.2s]");
    start(&mut session, "b", "ls");
    finish(&mut session, "b", "src\n[exit 0, 0.1s]");
    assert!(log.update(&session));
    assert_eq!(log.text, "C:/project\n❯ cargo test\nrunning 2 tests\n\tfirst ... ok\n\n❯ ls\nsrc");
    assert_eq!(log.text, log_of(&session).text, "step by step gives the same as all at once");

    let lines: Vec<&str> = log.text.lines().collect();
    assert_eq!([&log.blocks[0].rows, &log.blocks[1].rows], [&(1..4), &(5..7)]);
    assert_eq!([lines[1], lines[5]], ["❯ cargo test", "❯ ls"], "a click in the chat finds its command");
}

#[test]
fn a_folded_command_is_one_line() {
    let mut session = session();
    start(&mut session, "a", "cd /project && cat notes.md\necho done");
    finish(&mut session, "a", "one\ntwo\n[exit 0, 0.1s]");
    start(&mut session, "b", "ls");
    finish(&mut session, "b", "src\n[exit 0, 0.1s]");
    let mut log = log_of(&session);
    let whole = log.text.clone();
    assert_eq!(log.blocks[0].head, 2, "a click on each line of the command folds it");

    log.fold(0..1, true);
    assert!(log.update(&session));
    assert_eq!(log.text, "C:/project\n❯ cat notes.md …\n\n❯ ls\nsrc");
    assert_eq!((log.blocks[0].rows.clone(), log.blocks[1].rows.clone()), (1..2, 3..5));
    assert_eq!(Log::whole_text(&session), whole, "a copy has everything");

    start(&mut session, "c", "pwd");
    assert!(log.update(&session));
    assert!(log.blocks[0].is_folded() && !log.blocks[2].is_folded(), "a new command is open");
    log.fold(2..3, true);
    assert!(log.update(&session));
    print(&mut session, "c", "/project");
    log.update(&session);
    assert!(log.text.ends_with("❯ pwd"), "what it prints stays hidden: {}", log.text);

    log.fold(0..3, true);
    log.update(&session);
    assert!(log.is_all_folded());
    log.fold(0..3, false);
    log.update(&session);
    assert_eq!(log.text, log_of(&session).text);
}

#[test]
fn another_session_starts_a_new_terminal() {
    let mut first = session();
    start(&mut first, "a", "ls");
    let mut log = log_of(&first);
    let mut second = session();
    second.info.id = "two".into();
    assert!(!log.is_of("two"));
    assert!(log.update(&second));
    assert_eq!((log.text.as_str(), log.blocks.len()), ("C:/project", 0));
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
}

#[test]
fn rows_left_out_are_not_hidden() {
    let mut session = session();
    start(&mut session, "a", "seq 9");
    finish(&mut session, "a", "1\n...[14 bytes cut; full output: C:/a.txt]...\n9\n[exit 0, 0.1s]");
    let mut log = log_of(&session);
    assert!(log.text.ends_with(&format!("1\n{LEFT_OUT}\n9")));

    // A click on the command loads it.
    session.command_mut(0).unwrap().full_output = Some("1\n2\n3\n".into());
    assert!(log.update(&session));
    assert!(log.text.ends_with("❯ seq 9\n1\n2\n3"));
}

#[test]
fn the_text_of_a_written_file_is_in_the_files_tab() {
    let mut session = session();
    let write = "cat > src/a.rs <<'EOF'\nfn a() {}\nfn b() {}\nEOF";
    for (id, command) in [("a", write), ("b", "sed -i s/a/b/ lib.rs"), ("c", "sed -i s/a/c/ src/a.rs")] {
        start(&mut session, id, command);
        finish(&mut session, id, "[exit 0, 0.1s]");
    }
    start(&mut session, "d", "cat > no.rs <<'EOF'\nx\nEOF");
    finish(&mut session, "d", "bash: no.rs: Permission denied\n[exit 1, 0.1s]");

    assert!(log_of(&session).text.starts_with("C:/project\n❯ cat > src/a.rs <<'EOF'\n… 2 lines\n\n❯ sed"));

    let files = written_files(&session);
    let shown: Vec<_> = files.iter().map(|file| (file.name.as_str(), file.is_new, file.command)).collect();
    assert_eq!(shown, [("lib.rs", false, 1), ("src/a.rs", true, 2)], "the last change is last");
    assert_eq!(files[1].path, PathBuf::from("C:/project/src/a.rs"));
}

#[test]
fn results_are_short() {
    let result = |output: &str| {
        let mut session = session();
        start(&mut session, "a", "sleep 500");
        finish(&mut session, "a", output);
        result_text(session.commands().next().unwrap())
    };
    assert_eq!(result("[exit 0, 0.2s]"), "0.2s");
    assert_eq!(result("[exit 1, 0.3s]"), "exit 1 · 0.3s");
    assert_eq!(result("[killed after 120s timeout]"), "timed out · 2m 0s");
    assert_eq!([lines_text(1), lines_text(12_345)], ["1 line", "12,345 lines"]);
}

#[test]
fn verdicts_and_places_have_a_colour() {
    let mut session = session();
    start(&mut session, "a", "x");
    finish(&mut session, "a", "t ... ok\nt ... FAILED\nerror: no\na book\nsrc/a.rs:12: text\n[exit 1, 0.1s]");
    let log = log_of(&session);
    let marks: Vec<_> = log.marks().map(|(range, mark)| (&log.text[range.clone()], *mark)).collect();
    assert_eq!(
        marks,
        [
            (PROMPT, Mark::Prompt),
            ("x", Mark::Command),
            ("ok", Mark::Good),
            ("FAILED", Mark::Bad),
            ("error", Mark::Bad),
            ("src/a.rs", Mark::Path),
            ("12", Mark::Good),
        ]
    );
}
