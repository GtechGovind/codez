//! Story 10: background processes. These tests run real commands.

use std::{fs, sync::Arc, thread::sleep, time::Duration};

use codez_backend::{
    domain::{ProcessState, Settings},
    tools::{
        background::{self, Background},
        bash::{Bash, Control},
    },
};
use serde_json::json;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

/// Starts `command` in the background, and returns what the AI sees.
async fn start(project: &TempDir, background: &Arc<Background>, command: &str, number: usize) -> String {
    let bash = Bash::new(project.path(), &Settings::default(), background.clone()).unwrap();
    let output_file = project.path().join(format!("output-{number}.txt"));
    let control = Control { on_output: &|_| {}, stop: &CancellationToken::new() };
    let input = json!({ "command": command, "background": true });
    bash.call(&input, &output_file, &control).await.unwrap()
}

#[tokio::test]
async fn a_background_process_keeps_running_and_tells_how_it_started() {
    let (project, background) = (tempfile::tempdir().unwrap(), Arc::default());
    let text = start(&project, &background, "echo ready; sleep 30", 1).await;

    assert!(text.starts_with("Background process 1: echo ready; sleep 30, running\nready"), "{text}");
    assert!(text.ends_with("s]") && text.contains("\n[exit 0, 1."), "{text}");
    let all = background.list();
    assert_eq!((all[0].id, all[0].state), (1, ProcessState::Running));
    assert_eq!(all[0].output, "ready\n");
}

#[tokio::test]
async fn a_process_that_fails_at_once_says_so() {
    let (project, background) = (tempfile::tempdir().unwrap(), Arc::default());
    let text = start(&project, &background, "echo broken; exit 3", 1).await;

    assert!(text.contains("ended with exit 3\nbroken\n[exit 3, "), "{text}");
    assert_eq!(background.list()[0].state, ProcessState::Exited { code: Some(3) });
}

#[tokio::test]
async fn the_process_tool_reads_lists_and_stops() {
    let (project, background) = (tempfile::tempdir().unwrap(), Arc::<Background>::default());
    start(&project, &background, "while true; do echo tick >> ticks.txt; sleep 0.1; done", 1).await;
    start(&project, &background, "echo once", 2).await;

    let list = background::call(&background, &json!({}), 10_000).unwrap();
    assert_eq!(
        list,
        "1: while true; do echo tick >> ticks.txt; sleep 0.1; done, running\n2: echo once, ended with exit 0"
    );
    let read = background::call(&background, &json!({ "id": 2 }), 10_000).unwrap();
    assert_eq!(read, "Background process 2: echo once, ended with exit 0\nonce");

    let stopped = background::call(&background, &json!({ "id": 1, "stop": true }), 10_000).unwrap();
    assert!(stopped.contains(", stopped"), "{stopped}");
    sleep(Duration::from_millis(300));
    let ticks = fs::read_to_string(project.path().join("ticks.txt")).unwrap();
    sleep(Duration::from_millis(500));
    assert_eq!(fs::read_to_string(project.path().join("ticks.txt")).unwrap(), ticks, "it no longer runs");

    let missing = background::call(&background, &json!({ "id": 7 }), 10_000).unwrap_err();
    assert!(missing.to_string().contains("there is no background process 7"));
}

#[tokio::test]
async fn stop_all_and_dropping_end_every_process() {
    let project = tempfile::tempdir().unwrap();
    let background = Arc::<Background>::default();
    start(&project, &background, "while true; do echo a >> a.txt; sleep 0.1; done", 1).await;
    background.stop_all();
    assert_eq!(background.list()[0].state, ProcessState::Stopped);

    let dropped = Arc::<Background>::default();
    start(&project, &dropped, "while true; do echo b >> b.txt; sleep 0.1; done", 2).await;
    drop(dropped);

    sleep(Duration::from_millis(300));
    let before =
        (fs::read(project.path().join("a.txt")).unwrap(), fs::read(project.path().join("b.txt")).unwrap());
    sleep(Duration::from_millis(500));
    let after =
        (fs::read(project.path().join("a.txt")).unwrap(), fs::read(project.path().join("b.txt")).unwrap());
    assert_eq!(before, after, "neither one runs");
}

#[tokio::test]
async fn at_most_eight_run_at_once() {
    let (project, background) = (tempfile::tempdir().unwrap(), Arc::default());
    let bash = Bash::new(project.path(), &Settings::default(), Arc::clone(&background)).unwrap();
    let control = Control { on_output: &|_| {}, stop: &CancellationToken::new() };
    for number in 1..=9 {
        let input = json!({ "command": "sleep 30", "background": true });
        let result = bash.call(&input, &project.path().join(format!("{number}.txt")), &control).await;
        assert_eq!(result.is_ok(), number <= 8, "process {number}");
    }
    background.stop_all();
}

#[tokio::test]
async fn what_a_process_leaves_running_is_killed_when_its_bash_ends() {
    let (project, background) = (tempfile::tempdir().unwrap(), Arc::<Background>::default());
    start(&project, &background, "(while true; do echo c >> c.txt; sleep 0.1; done) & sleep 1.5", 1).await;
    assert_eq!(background.list()[0].state, ProcessState::Running);

    // No one looks at the list in between: the watcher sees bash end.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let before = fs::read(project.path().join("c.txt")).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fs::read(project.path().join("c.txt")).unwrap(), before, "it no longer runs");
    assert_eq!(background.list()[0].state, ProcessState::Exited { code: Some(0) });
    background.stop(1).unwrap();
    assert_eq!(background.list()[0].state, ProcessState::Exited { code: Some(0) }, "not marked stopped");
}

#[test]
fn stopping_needs_an_id() {
    let error = background::call(&Background::default(), &json!({ "stop": true }), 10_000).unwrap_err();
    assert!(error.to_string().contains("give the id"), "{error}");
}
