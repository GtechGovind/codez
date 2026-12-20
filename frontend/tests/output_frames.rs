//! Story F5: a frame of a running task does not make the terminal again.

use std::{path::PathBuf, time::Instant};

use codez_app::{
    app::SessionState,
    features::{
        output::state::{Change, Log, Row},
        session::state::NOTICE_TIME,
    },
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

fn apply(session: &mut SessionState, event: Event) {
    session.apply(event, Instant::now());
}

fn start(session: &mut SessionState, id: &str) {
    let input = json!({ "command": "cargo test" });
    apply(
        session,
        Event::ToolStarted {
            call: ToolCall { id: id.into(), tool: "bash".into(), input, signatures: Vec::new() },
        },
    );
}

#[test]
fn a_running_task_without_news_changes_nothing() {
    let mut session = session();
    for id in ["a", "b", "c"] {
        start(&mut session, id);
        apply(&mut session, Event::ToolOutput { call_id: id.into(), text: "line\n".repeat(50) });
        apply(
            &mut session,
            Event::ToolFinished { call_id: id.into(), output: "done\n[exit 0, 0.1s]".into() },
        );
    }
    start(&mut session, "d");
    let mut log = Log::default();
    log.update(&session);
    let rows = log.rows.clone();
    for _ in 0..3 {
        assert_eq!(log.update(&session), None, "a frame alone changes nothing");
    }
    assert_eq!(log.rows, rows);

    // The quick command becomes a running one with time only, without news from the backend.
    let place = session.commands().count() - 1;
    let started = &mut session.command_mut(place).unwrap().started;
    *started = started.and_then(|started| started.checked_sub(NOTICE_TIME));
    let change = log.update(&session).expect("the cursor comes");
    assert_eq!(change, Change { old: rows.len() - 1..rows.len(), count: 4 }, "only the last command changes");
    assert!(matches!(log.rows[log.rows.len() - 2], Row::Cursor { card: 3 }));
    assert_eq!(log.update(&session), None, "once it is there, nothing more changes");
}
