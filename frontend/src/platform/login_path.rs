//! An app started from the Finder or the Dock gets the short `PATH` of the system, without Homebrew,
//! `cargo` or `node`. The commands of the AI inherit it and would not find them. So Codez asks the user's
//! login shell for its `PATH`, once, at the start.

use std::{
    env,
    ffi::OsStr,
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

/// A shell can print a greeting first. The line after this one is the `PATH`.
const MARKER: &str = "__codez_path__";
/// A slow profile must not keep the window away for longer.
const TIME_LIMIT: Duration = Duration::from_secs(3);

/// Call this before any thread starts. A terminal has the right `PATH` already, and sets `TERM`.
pub fn use_login_path() {
    if env::var_os("TERM").is_some() {
        return;
    }
    let shell = env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    if let Some(path) = login_path(&shell, TIME_LIMIT) {
        // SAFETY: no other thread of this program reads the environment: the caller has started none,
        // and the thread in `login_path` only reads a pipe.
        unsafe { env::set_var("PATH", path) };
    }
}

/// `None` if the shell fails or takes too long. Then the `PATH` stays as it is.
pub fn login_path(shell: &OsStr, time_limit: Duration) -> Option<String> {
    // `-l` and `-i`, because people set their `PATH` in `.zprofile` as well as in `.zshrc`. `printenv`
    // writes it the same way in every shell.
    let script = format!("echo {MARKER}; /usr/bin/printenv PATH");
    let mut process = Command::new(shell)
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let output = process.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || sender.send(path_in(output)));
    let path = receiver.recv_timeout(time_limit).ok().flatten();
    // It has nothing more to say. Without `wait` it would stay in the list of processes.
    let _ = process.kill();
    let _ = process.wait();
    path
}

/// Reads only as far as needed: a job that the profile started can keep the pipe open.
pub fn path_in(output: impl Read) -> Option<String> {
    let mut lines = BufReader::new(output).split(b'\n').map_while(Result::ok);
    lines.find(|line| line.ends_with(MARKER.as_bytes()))?;
    let path = String::from_utf8(lines.next()?).ok()?;
    path.starts_with('/').then_some(path)
}
