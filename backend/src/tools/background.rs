//! Commands that keep running while the agent goes on, such as a server or a watcher, and the `process`
//! tool that reads or stops them.
//!
//! They belong to a session, not to a task: a server started in one task is still there in the next. They
//! end when the user presses Stop, deletes the session or quits the app. When the bash of one ends by
//! itself, what it left running is killed at once, as for any command (see [`super::bash`]).
//! [`watch`] makes sure this is seen soon.

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError, Weak},
    time::Duration,
};

use anyhow::{Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ToolSpec,
    bash::Process,
    output::{read_end, read_trimmed},
};
use crate::domain::{BackgroundProcess, ProcessState};

/// The most that run at the same time in one session.
const MOST_RUNNING: usize = 8;
/// How much of the end of its output the app gets.
const SHOWN_END: u64 = 16 * 1024;
/// How often [`watch`] looks whether a process has ended.
const WATCH_PERIOD: Duration = Duration::from_millis(250);

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "process",
        description: "Read what a background process printed, or stop it with stop: true. Start one with \
            bash and background: true. Without an id, lists them all.",
        input: json!({
            "type": "object",
            "properties": {
                "id": { "type": "integer", "description": "The process to read or stop. Needed to stop one" },
                "stop": { "type": "boolean" }
            },
            "additionalProperties": false
        }),
    }
}

/// The input described in [`spec`].
#[derive(Deserialize)]
struct Input {
    id: Option<usize>,
    #[serde(default)]
    stop: bool,
}

/// The background processes of one session.
#[derive(Default)]
pub struct Background(Mutex<Vec<Job>>);

struct Job {
    command: String,
    /// Where its output goes.
    file: PathBuf,
    process: Process,
    state: ProcessState,
}

impl Background {
    /// Starts a process with `start` and returns its id.
    pub(crate) fn start(
        &self,
        command: &str,
        file: &Path,
        start: impl FnOnce() -> Result<Process>,
    ) -> Result<usize> {
        let mut jobs = self.lock();
        let running = jobs.iter().filter(|job| job.state == ProcessState::Running).count();
        ensure!(running < MOST_RUNNING, "{MOST_RUNNING} background processes run already. Stop one first.");
        let process = start()?;
        let state = ProcessState::Running;
        jobs.push(Job { command: command.into(), file: file.into(), process, state });
        Ok(jobs.len())
    }

    /// All of them, the first first, with the end of their output.
    pub fn list(&self) -> Vec<BackgroundProcess> {
        let jobs = self.lock();
        let about = |(index, job): (usize, &Job)| BackgroundProcess {
            id: index + 1,
            command: job.command.clone(),
            state: job.state,
            output: read_end(&job.file, SHOWN_END).unwrap_or_default(),
        };
        jobs.iter().enumerate().map(about).collect()
    }

    /// Stops one, with what it started. Does nothing if it was stopped already.
    pub fn stop(&self, id: usize) -> Result<()> {
        let mut jobs = self.lock();
        let Some(job) = id.checked_sub(1).and_then(|index| jobs.get_mut(index)) else {
            bail!("there is no background process {id}");
        };
        job.stop();
        Ok(())
    }

    pub fn stop_all(&self) {
        self.lock().iter_mut().for_each(Job::stop);
    }

    pub fn state(&self, id: usize) -> Option<ProcessState> {
        self.lock().get(id.checked_sub(1)?).map(|job| job.state)
    }

    /// What the AI sees of one: how it is, then its output, cut in the middle if it is longer than `limit`.
    pub fn about(&self, id: usize, limit: usize) -> Result<String> {
        let jobs = self.lock();
        let Some(job) = id.checked_sub(1).and_then(|index| jobs.get(index)) else {
            bail!("there is no background process {id}. Call process without an id to list them.");
        };
        let output = read_trimmed(&job.file, limit).unwrap_or_default();
        Ok(format!(
            "Background process {id}: {}, {}\n{}",
            job.command,
            state_text(job.state),
            output.trim_end()
        ))
    }

    /// Learns which ones ended by themselves. [`Process::try_wait`] kills what those left running.
    fn lock(&self) -> MutexGuard<'_, Vec<Job>> {
        let mut jobs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for job in jobs.iter_mut() {
            let code = job.process.try_wait();
            if let (Some(code), ProcessState::Running) = (code, job.state) {
                job.state = ProcessState::Exited { code };
            }
        }
        jobs
    }
}

/// Looks every moment whether process `id` has ended, until it has or `background` is gone, so that what
/// it left running is killed soon.
pub(crate) async fn watch(background: Weak<Background>, id: usize) {
    loop {
        tokio::time::sleep(WATCH_PERIOD).await;
        let Some(background) = background.upgrade() else { return };
        if background.state(id) != Some(ProcessState::Running) {
            return;
        }
    }
}

impl Job {
    /// Kills its group, if bash still runs. Once bash has ended, the rest was killed already.
    fn stop(&mut self) {
        if self.state == ProcessState::Running {
            self.process.start_kill();
            self.state = ProcessState::Stopped;
        }
    }
}

fn state_text(state: ProcessState) -> String {
    match state {
        ProcessState::Running => "running".into(),
        ProcessState::Exited { code: Some(code) } => format!("ended with exit {code}"),
        ProcessState::Exited { code: None } => "killed from outside".into(),
        ProcessState::Stopped => "stopped".into(),
    }
}

/// Runs the `process` tool.
pub fn call(background: &Background, input: &Value, limit: usize) -> Result<String> {
    let input = Input::deserialize(input)?;
    ensure!(input.id.is_some() || !input.stop, "give the id of the process to stop");
    let Some(id) = input.id else {
        let all = background.list();
        if all.is_empty() {
            return Ok("No background processes in this session.".into());
        }
        let line = |process: &BackgroundProcess| {
            format!("{}: {}, {}", process.id, process.command, state_text(process.state))
        };
        return Ok(all.iter().map(line).collect::<Vec<_>>().join("\n"));
    };
    if input.stop {
        background.stop(id)?;
    }
    background.about(id, limit)
}
