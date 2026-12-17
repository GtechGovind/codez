//! Story F1: started from the Finder, Codez finds the same programs as a terminal.
#![cfg(target_os = "macos")]

use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{Duration, Instant},
};

use codez_app::platform::login_path::{login_path, path_in};
use tempfile::{TempDir, tempdir};

/// A stand-in for the user's shell, so that the test does not run their profile.
fn fake_shell(folder: &TempDir, profile: &str) -> PathBuf {
    let shell = folder.path().join("shell");
    // `$4` is what the real shell gets behind `-l -i -c`.
    fs::write(&shell, format!("#!/bin/sh\n{profile}\neval \"$4\"\n")).unwrap();
    fs::set_permissions(&shell, Permissions::from_mode(0o755)).unwrap();
    shell
}

#[test]
fn path_is_the_line_after_the_marker() {
    let read = |output: &str| path_in(output.as_bytes());
    let path = Some("/opt/homebrew/bin:/usr/bin".to_owned());
    assert_eq!(read("__codez_path__\n/opt/homebrew/bin:/usr/bin\n"), path);
    assert_eq!(read("Welcome back!\n__codez_path__\n/opt/homebrew/bin:/usr/bin\nbye\n"), path);
    assert_eq!(read("no newline__codez_path__\n/opt/homebrew/bin:/usr/bin"), path);
    assert_eq!(read("__codez_path__\n\n"), None, "an empty PATH is of no use");
    assert_eq!(read("/usr/bin\n"), None, "the shell failed before the marker");
    assert_eq!(read(""), None);
}

#[test]
fn path_comes_from_the_profile() {
    let folder = tempdir().unwrap();
    // The job in the background keeps the pipe open, as `ssh-agent` can.
    let shell = fake_shell(&folder, "echo Hello\nsleep 20 &\nexport PATH=/from/profile:/usr/bin:/bin");
    let started = Instant::now();
    let path = login_path(shell.as_os_str(), Duration::from_secs(10));
    assert_eq!(path.as_deref(), Some("/from/profile:/usr/bin:/bin"));
    assert!(started.elapsed() < Duration::from_secs(10), "it does not wait for the job");
}

#[test]
fn slow_or_missing_shell_changes_nothing() {
    let folder = tempdir().unwrap();
    let shell = fake_shell(&folder, "exec sleep 20");
    let started = Instant::now();
    assert_eq!(login_path(shell.as_os_str(), Duration::from_millis(200)), None);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(login_path("/no/such/shell".as_ref(), Duration::from_secs(1)), None);
}
