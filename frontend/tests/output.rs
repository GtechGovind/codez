//! Story F5: the text of the terminal, and the files that Codez wrote.

use std::{path::PathBuf, time::Instant};

use codez_app::{
    actions::{SHORTCUTS, UserAction},
    app::SessionState,
    features::{
        output::{
            state::{
                Change, Extra, LEFT_OUT, Log, Mark, Parts, Placed, Row, SHORT_LINES, lines_text, ran_parts,
                result_text, turn_parts, turn_result, whole_text, written_files,
            },
            text::chunks,
        },
        session::state::{LIVE_OUTPUT, NOTICE_TIME},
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
        parent: None,
        created_at: 0,
        updated_at: 0,
        usage: Usage::default(),
    };
    let mut session = SessionState::new(SessionDetails { info, messages: Vec::new() }, Default::default());
    session.start(&"run the tests".into(), Instant::now());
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

/// What the rows show, one line for each.
fn shown(log: &Log) -> Vec<String> {
    let sign = |is_open: Option<bool>| match is_open {
        Some(true) => " v",
        Some(false) => " >",
        None => "",
    };
    let text = |row: &Row| match row {
        Row::Turn { title, is_open, .. } => format!("# {title}{}", sign(Some(*is_open))),
        Row::Head { title, command, is_open, .. } => format!("• {title} | {command}{}", sign(*is_open)),
        Row::Top { .. } => "[".into(),
        Row::Command { text, .. } => format!("$ {text}"),
        Row::Lines { lines, .. } => lines.text.to_string(),
        Row::Cursor { .. } => "_".into(),
        Row::More { label, .. } => format!("({label})"),
        Row::Foot { .. } => "]".into(),
        Row::Extra { extra, is_open } => format!("+ {extra:?}{}", sign(Some(*is_open))),
        Row::ExtraOutput { .. } => "+ output".into(),
    };
    log.rows.iter().map(text).collect()
}

/// Makes the last command older, so that it is seen to run.
fn wait(session: &mut SessionState) {
    let place = session.commands().count() - 1;
    let started = &mut session.command_mut(place).unwrap().started;
    *started = started.and_then(|started| started.checked_sub(NOTICE_TIME));
}

/// A new message of the user, and what it runs.
fn ask(session: &mut SessionState, message: &str) {
    session.start(&message.into(), Instant::now());
}

#[test]
fn a_running_command_shows_its_output_and_a_finished_one_only_its_line() {
    let mut session = session();
    let mut log = Log::default();
    log.update(&session);
    assert!(shown(&log).is_empty(), "no commands, no turn");
    assert_eq!(log.update(&session), None, "nothing is new");

    start(&mut session, "a", "cargo test");
    log.update(&session);
    let turn = "# “run the tests” v";
    assert_eq!(shown(&log), [turn, "• Ran the tests | cargo test"], "a fast command shows no cursor");
    wait(&mut session);
    log.update(&session);
    assert_eq!(
        shown(&log),
        [turn, "• Ran the tests | cargo test v", "[", "_", "]"],
        "it prints at the cursor"
    );

    print(&mut session, "a", "running 2");
    assert_eq!(log.update(&session), Some(Change { old: 3..3, count: 1 }), "the other rows stay");
    assert_eq!(shown(&log), [turn, "• Ran the tests | cargo test v", "[", "running 2", "_", "]"]);

    finish(&mut session, "a", "running 2 tests\n\tfirst ... ok\n[exit 0, 1.2s]");
    start(&mut session, "b", "true");
    finish(&mut session, "b", "[exit 0, 0.1s]");
    log.update(&session);
    let rows = [turn, "• Ran the tests | cargo test >", "• Ran true | true"];
    assert_eq!(shown(&log), rows, "it went well, so only its line; without output there is nothing to open");
    assert_eq!(log.rows, log_of(&session).rows, "step by step gives the same as all at once");
    assert_eq!([log.row_of(0), log.row_of(1), log.row_of(2)], [Some(1), Some(2), None]);
    assert_eq!(whole_text(&session), "C:/project\n\n❯ cargo test\nrunning 2 tests\n\tfirst ... ok\n\n❯ true");

    log.toggle_card(0);
    log.update(&session);
    let open = ["• Ran the tests | cargo test v", "[", "running 2 tests\n    first ... ok", "]"];
    assert_eq!(shown(&log)[1..5], open, "a click opens it");
}

#[test]
fn a_failed_command_shows_its_last_lines_and_a_long_command_whole() {
    let mut session = session();
    let long = "cd /project && cat notes.md\necho done";
    start(&mut session, "a", long);
    finish(&mut session, "a", "one\ntwo\n[exit 0, 0.1s]");
    start(&mut session, "b", "ls missing");
    finish(&mut session, "b", "ls: missing: No such file\n[exit 1, 0.1s]");
    let mut log = log_of(&session);
    let rows = shown(&log);
    assert_eq!(rows[1], "• Read notes.md | cd /project && cat notes.md … >");
    assert_eq!(rows[3..], ["[", "ls: missing: No such file", "]"], "the error shows at once");

    log.toggle_card(0);
    log.update(&session);
    assert_eq!(shown(&log)[2..6], ["[", "$ cd /project && cat notes.md\necho done", "one\ntwo", "]"]);
}

#[test]
fn commands_are_grouped_by_the_message_that_ran_them() {
    let mut session = session();
    start(&mut session, "a", "git status");
    finish(&mut session, "a", "clean\n[exit 0, 0.5s]");
    start(&mut session, "b", "cargo build");
    finish(&mut session, "b", "error: no\n[exit 101, 3.0s]");
    ask(&mut session, "now try");
    start(&mut session, "c", "ls");
    finish(&mut session, "c", "src\n[exit 0, 0.1s]");
    let mut log = log_of(&session);
    assert_eq!(log.turns().len(), 2);
    assert_eq!(log.turns()[0].cards, 0..2);
    assert_eq!(log.turns()[1].message.as_deref(), Some("now try"));
    assert_eq!(shown(&log), ["# “run the tests” >", "# “now try” v", "• Listed files | ls >"]);
    assert_eq!(log.row_of(0), None, "the turn before is folded");

    // A click in the chat on a command of the folded turn opens both.
    log.show(1..2, &session);
    log.update(&session);
    assert_eq!(log.row_of(1), Some(2));
    assert!(log.is_turn_open(0) && log.is_open(1));

    log.fold_all(true);
    log.update(&session);
    assert!(log.is_all_folded());
    assert_eq!(shown(&log), ["# “run the tests” >", "# “now try” >"]);

    let commands: Vec<_> = session.commands().collect();
    let text = |parts: Parts| parts.into_iter().map(|(text, _)| text).collect::<String>();
    assert_eq!(
        text(turn_parts(&commands[..2], false, Some("2:58 pm".into()))),
        "2 commands · 1 failed · 2:58 pm"
    );
    assert_eq!(turn_parts(&commands[..2], true, None)[1], ("1 failed".to_owned(), true), "in red");
    assert_eq!(text(turn_parts(&commands[..1], false, None)), "git");
    assert_eq!(text(turn_parts(&commands[..1], true, None)), "1 command");
    assert_eq!(turn_result(&commands[..1]), "1 ✓ · 0.5s");
    assert_eq!(turn_result(&commands[..2]), "✕ 1 · 3.5s");
}

#[test]
fn the_summary_counts_what_ran_and_what_failed() {
    let mut session = session();
    let text = |session: &SessionState| ran_parts(session.commands());
    assert!(text(&session).is_empty());
    start(&mut session, "a", "true");
    finish(&mut session, "a", "[exit 0, 0.1s]");
    assert_eq!(text(&session), [("1 ran".to_owned(), false)]);
    start(&mut session, "b", "false");
    finish(&mut session, "b", "[exit 1, 0.1s]");
    assert_eq!(text(&session), [("2 ran · ".to_owned(), false), ("1 failed".to_owned(), true)]);
    start(&mut session, "c", "sleep 9");
    assert_eq!(text(&session)[0].0, "3 ran · ", "a running one ran too");
    assert_eq!(text(&session)[1].0, "1 failed");
}

#[test]
fn what_the_user_ran_goes_after_its_turn() {
    let mut session = session();
    start(&mut session, "a", "true");
    finish(&mut session, "a", "[exit 0, 0.1s]");
    ask(&mut session, "again");
    start(&mut session, "b", "true");
    finish(&mut session, "b", "[exit 0, 0.1s]");
    let mut log = Log::default();
    let run = Placed { extra: Extra::Run(0), after: 1, is_running: true, has_failed: false };
    let process = Placed { extra: Extra::Process(1), after: 2, is_running: true, has_failed: false };
    log.set_extras(vec![process, run]);
    log.update(&session);
    let rows = [
        "# “run the tests” >",
        "+ Run(0) v",
        "+ output",
        "# “again” v",
        "• Ran true | true",
        "+ Process(1) >",
    ];
    assert_eq!(shown(&log), rows, "a run shows its output while it runs, a process when asked");
    log.toggle_extra(Extra::Process(1));
    log.update(&session);
    assert_eq!(shown(&log).last().map(String::as_str), Some("+ output"));
}

#[test]
fn a_command_shows_the_end_of_a_long_output() {
    let mut session = session();
    start(&mut session, "a", "seq 1284");
    let numbers: String = (1..=1284).map(|number| format!("{number}\n")).collect();
    finish(&mut session, "a", &format!("{numbers}[exit 0, 0.1s]"));
    let mut log = log_of(&session);
    log.toggle_card(0);
    log.update(&session);
    let rows = shown(&log);
    assert_eq!(rows[3].lines().count(), SHORT_LINES);
    assert!(rows[3].starts_with("1273\n") && rows[3].ends_with("\n1284"));
    assert_eq!(rows[4..], ["(Show all 1,284 lines)", "]"], "the button is below the output");

    log.show_all(0);
    log.update(&session);
    let rows = &shown(&log)[3..];
    assert_eq!(rows.len(), 14, "13 chunks and the foot: each chunk is drawn only when it is on screen");
    assert_eq!(rows[..13].join("\n"), numbers.trim_end());
}

#[test]
fn another_session_starts_a_new_terminal() {
    let mut first = session();
    start(&mut first, "a", "ls");
    let mut log = log_of(&first);
    let mut second = session();
    second.info.id = "two".into();
    assert!(!log.is_of("two"));
    assert_eq!(log.update(&second), Some(Change { old: 0..2, count: 0 }), "the rows of the first go");
    assert_eq!((shown(&log), log.card_count()), (Vec::<String>::new(), 0));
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
    log.toggle_card(0);
    log.update(&session);
    assert_eq!(shown(&log)[3..5], [format!("1\n{LEFT_OUT}\n9"), "(Show all lines)".to_owned()]);

    // A click on the button loads it.
    log.show_all(0);
    session.command_mut(0).unwrap().full_output = Some("1\n2\n3\n".into());
    log.update(&session);
    assert_eq!(shown(&log)[3..], ["1\n2\n3", "]"]);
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

    let mut log = log_of(&session);
    assert_eq!(shown(&log)[1], "• Wrote a.rs | cat > src/a.rs <<'EOF' … >");
    log.toggle_card(0);
    log.update(&session);
    assert_eq!(shown(&log)[1..4], ["• Wrote a.rs | cat > src/a.rs <<'EOF' … v", "[", "… 2 lines"]);

    let files = written_files(&session);
    let shown: Vec<_> = files.iter().map(|file| (file.name.as_str(), file.is_new, file.command)).collect();
    assert_eq!(shown, [("lib.rs", false, 1), ("src/a.rs", true, 2)], "the last change is last");
    assert_eq!(files[1].path, PathBuf::from("C:/project/src/a.rs"));
}

#[test]
fn a_file_written_among_other_steps_is_in_the_files_tab() {
    let mut session = session();
    let write = "mkdir -p src && cat > src/a.py <<'EOF'\nx = 1\nEOF\npython3 -m unittest";
    start(&mut session, "a", write);
    let names = |session: &_| written_files(session).into_iter().map(|file| file.name).collect::<Vec<_>>();
    assert_eq!(names(&session), ["src/a.py"], "while it runs");
    finish(&mut session, "a", "FAILED (failures=1)\n[exit 1, 0.1s]");
    assert_eq!(names(&session), ["src/a.py"], "the tests failed, but the file is there");
    assert_eq!(written_files(&session)[0].content.as_deref().map(str::trim_end), Some("x = 1"));
    start(&mut session, "b", "echo a > b.py");
    finish(&mut session, "b", "[exit 1, 0.1s]");
    assert_eq!(names(&session), ["src/a.py"], "the writing itself failed");
}

#[test]
fn files_with_the_same_name_in_other_folders_are_apart() {
    let mut session = session();
    let commands = [
        ("a", "cd frontend && sed -i s/a/b/ src/main.rs"),
        ("b", "cd backend && sed -i s/a/b/ src/main.rs"),
        ("c", "cat > a.rs <<'EOF'\nx\nEOF"),
        // The same file as the one above.
        ("d", "cd src && sed -i s/x/y/ ../a.rs"),
        // Only the shell knows where `cd -` leads.
        ("e", "cd - && sed -i s/x/y/ b.rs"),
    ];
    for (id, command) in commands {
        start(&mut session, id, command);
        finish(&mut session, id, "[exit 0, 0.1s]");
    }
    let files = written_files(&session);
    let names: Vec<_> = files.iter().map(|file| (file.name.as_str(), file.is_new)).collect();
    let main = |folder: &str| PathBuf::from("C:/project").join(folder).join("src").join("main.rs");
    let expected = [main("frontend"), main("backend")];
    assert_eq!(files[..2].iter().map(|file| file.path.clone()).collect::<Vec<_>>(), expected);
    assert_eq!(names[2..], [("a.rs", true), ("b.rs", false)], "the path is plain, and the name is short");
    assert_eq!(files[2].path, PathBuf::from("C:/project/a.rs"));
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
    let Row::Lines { lines, .. } = &log.rows[3] else { panic!("the output of a failed command shows") };
    let marks: Vec<_> = lines.marks.iter().map(|(range, mark)| (&lines.text[range.clone()], *mark)).collect();
    assert_eq!(
        marks,
        [
            ("ok", Mark::Good),
            ("FAILED", Mark::Bad),
            ("error", Mark::Bad),
            ("src/a.rs", Mark::Path),
            ("12", Mark::Good),
        ]
    );
}

#[test]
fn a_mark_over_two_chunks_is_in_both() {
    let text = format!("{}ab\ncd\n", "\n".repeat(99));
    let chunks = chunks(&text, &[(0..1, 'a'), (100..104, 'b')]);
    assert_eq!([&*chunks[0].text, &*chunks[1].text], [&text[..101], "cd"]);
    assert_eq!(chunks[0].marks, [(0..1, 'a'), (100..101, 'b')]);
    assert_eq!(chunks[1].marks, [(0..2, 'b')]);
}
