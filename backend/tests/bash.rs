//! Story 1: run commands. These tests run real commands.

use std::{
    fs,
    time::{Duration, Instant},
};

use codez_backend::{
    domain::Settings,
    tools::bash::{Bash, BashResult},
};
use tempfile::TempDir;

/// Runs a command in a temporary project folder. The output goes to `output.txt` in there.
async fn run_with(settings: &Settings, project: &TempDir, command: &str, seconds: u64) -> BashResult {
    let bash = Bash::new(project.path(), settings).unwrap();
    let output_file = project.path().join("output.txt");
    bash.run(command, Some(Duration::from_secs(seconds)), &output_file).await.unwrap()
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
async fn background_job_keeps_running_without_blocking() {
    let project = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let result = run(&project, "nohup bash -c 'sleep 4; echo done > job.txt' > log 2>&1 &", 30).await;
    assert_eq!(result.exit_code, Some(0));
    assert!(started.elapsed() < Duration::from_secs(3), "waited for the background job");

    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(project.path().join("job.txt").exists());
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
