//! Story 1: run commands. These tests run real commands.

use std::{
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};

use codez_backend::{
    domain::Settings,
    tools::bash::{Bash, BashResult, Control},
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

/// Runs a command in a temporary project folder. The output goes to `output.txt` in there.
async fn run_with(settings: &Settings, project: &TempDir, command: &str, seconds: u64) -> BashResult {
    let bash = Bash::new(project.path(), settings, Default::default()).unwrap();
    let output_file = project.path().join("output.txt");
    let control = Control { on_output: &|_| {}, stop: &CancellationToken::new() };
    bash.run(command, Some(Duration::from_secs(seconds)), &output_file, &control).await.unwrap()
}

async fn run(project: &TempDir, command: &str, seconds: u64) -> BashResult {
    run_with(&Settings::default(), project, command, seconds).await
}

#[tokio::test]
async fn returns_stdout_stderr_and_exit_code() {
    let project = tempfile::tempdir().unwrap();
    let result = run(&project, "echo out; echo err >&2; exit 3", 30).await;
    assert_eq!(result.output, "out\nerr\n");
    assert_eq!(result.exit_code, Some(3));
    assert!(result.to_text().starts_with("out\nerr\n[exit 3, "));
}

#[tokio::test]
async fn runs_in_the_project_folder() {
    let project = tempfile::tempdir().unwrap();
    run(&project, "echo hello > made.txt", 30).await;
    assert_eq!(fs::read_to_string(project.path().join("made.txt")).unwrap(), "hello\n");
}

#[tokio::test]
async fn timeout_kills_the_command_and_its_children() {
    let project = tempfile::tempdir().unwrap();
    // The child would write the file 4 seconds in, if it survived the timeout at 1 second.
    let result = run(&project, "(sleep 4; echo alive > child.txt) & echo started; wait", 1).await;
    assert!(result.timed_out);
    assert_eq!(result.output, "started\n");
    assert!(result.to_text().contains("[killed after 1."));

    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!project.path().join("child.txt").exists());
}

#[tokio::test]
async fn what_a_command_leaves_running_is_killed_when_it_ends() {
    let project = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let result = run(&project, "nohup bash -c 'sleep 2; echo done > job.txt' > log 2>&1 &", 30).await;
    assert_eq!(result.exit_code, Some(0));
    assert!(started.elapsed() < Duration::from_secs(1), "waited for the job it left");

    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!project.path().join("job.txt").exists(), "the job it left still ran");
}

#[tokio::test]
async fn long_output_is_cut_in_the_middle_but_kept_in_the_file() {
    let project = tempfile::tempdir().unwrap();
    let settings = Settings { output_limit: 100, ..Settings::default() };
    let result = run_with(&settings, &project, "echo first; seq 1 5000; echo last", 30).await;
    assert!(result.output.starts_with("first\n"));
    assert!(result.output.ends_with("last\n"));
    assert!(result.output.contains("bytes cut; full output: "));
    assert!(result.output.len() < 500);

    let full = fs::read_to_string(project.path().join("output.txt")).unwrap();
    assert!(full.contains("\n2500\n"));
}

#[tokio::test]
async fn output_is_reported_while_the_command_runs() {
    let project = tempfile::tempdir().unwrap();
    let bash = Bash::new(project.path(), &Settings::default(), Default::default()).unwrap();
    let pieces = Mutex::new(Vec::new());
    let control =
        Control { on_output: &|text| pieces.lock().unwrap().push(text), stop: &CancellationToken::new() };
    let command = "echo one; sleep 1; echo two; sleep 1; echo three";
    let result = bash.run(command, None, &project.path().join("output.txt"), &control).await.unwrap();

    // "one" and "two" come while it runs. "three" comes as it ends, so a slow machine may still report it.
    let pieces = pieces.lock().unwrap();
    assert!(pieces.len() >= 2 && pieces[..2] == ["one\n", "two\n"], "{pieces:?}");
    assert!(result.output.starts_with(&pieces.concat()), "{pieces:?}");
    assert_eq!(result.output, "one\ntwo\nthree\n");
}

#[tokio::test]
async fn a_stop_kills_the_command_and_its_children_but_keeps_the_output() {
    let project = tempfile::tempdir().unwrap();
    let bash = Bash::new(project.path(), &Settings::default(), Default::default()).unwrap();
    let stop = CancellationToken::new();
    let control = Control { on_output: &|_| stop.cancel(), stop: &stop };
    let command = "(sleep 3; echo alive > child.txt) & echo started; wait";
    let started = Instant::now();
    let result = bash.run(command, None, &project.path().join("output.txt"), &control).await.unwrap();

    assert!(result.stopped && started.elapsed() < Duration::from_secs(2));
    assert!(result.to_text().starts_with("started\n[stopped by the user, 0."), "{}", result.to_text());
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!project.path().join("child.txt").exists());
}
