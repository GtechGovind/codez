//! Runs bash commands.
//!
//! Output goes to a file instead of a pipe. That keeps the full output for later, and a process the
//! command leaves behind cannot keep us waiting for the end of a pipe.
//!
//! When bash ends, everything it started and left running is killed too. A server must be started with
//! `background: true`, see [`super::background`].

use std::{
    env,
    fs::File,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use process_wrap::tokio::{ChildWrapper, CommandWrap};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Instant as Tick, interval_at, sleep};
use tokio_util::sync::CancellationToken;

use super::{
    ToolSpec,
    background::{Background, watch},
    output::{LiveOutput, read_trimmed},
};
use crate::{
    domain::{ProcessState, Settings},
    run::Workdir,
};

/// How often the app gets new output of a running command.
const LIVE_PERIOD: Duration = Duration::from_millis(250);
/// How long a background process runs before the AI hears how it starts.
const FIRST_LOOK: Duration = Duration::from_secs(1);

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "bash",
        description: "Run a bash command in the project folder. Returns stdout and stderr together, \
            and the exit code. The command and everything it started is killed after timeout_s \
            seconds, or when bash ends. For a server or a watcher, set background: true: it keeps running with no time \
            limit, you get its id and first output, and the process tool reads or stops it later.",
        input: json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" },
                "timeout_s": { "type": "integer", "description": "Seconds before the command is killed. Without it, or with 0: the limit set in the settings" },
                "background": { "type": "boolean", "description": "Keep it running and go on" }
            },
            "required": ["command"],
            "additionalProperties": false
        }),
    }
}

/// The input described in [`spec`].
#[derive(Deserialize)]
struct Input {
    command: String,
    timeout_s: Option<u64>,
    #[serde(default)]
    background: bool,
}

pub struct Bash {
    program: PathBuf,
    folder: Workdir,
    default_timeout: Duration,
    output_limit: usize,
    background: Arc<Background>,
}

/// How a running command is followed, and stopped.
pub struct Control<'a> {
    /// Gets what the command prints, a few times a second. See [`LiveOutput`] for what is left out.
    pub on_output: &'a (dyn Fn(String) + Send + Sync),
    pub stop: &'a CancellationToken,
}

/// What happened when a command ran.
#[derive(Debug)]
pub struct BashResult {
    /// stdout and stderr together, cut in the middle if too long.
    pub output: String,
    /// `None` if the command was killed.
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    /// The user stopped it.
    pub stopped: bool,
    pub duration: Duration,
}

impl Bash {
    pub fn new(folder: impl Into<Workdir>, settings: &Settings, background: Arc<Background>) -> Result<Self> {
        let program = match &settings.bash_path {
            Some(path) => path.clone(),
            None => find_bash()?,
        };
        Ok(Self {
            program,
            folder: folder.into(),
            default_timeout: Duration::from_secs(settings.command_timeout_s),
            output_limit: settings.output_limit,
            background,
        })
    }

    /// Runs a command the AI asked for, and returns the text it sees.
    pub async fn call(&self, input: &Value, output_file: &Path, control: &Control<'_>) -> Result<String> {
        let input = Input::deserialize(input).context("the input is not valid")?;
        if input.background {
            return self.start_in_background(&input.command, output_file, control).await;
        }
        let time_limit = input.timeout_s.filter(|&seconds| seconds > 0).map(Duration::from_secs);
        let result = self.run(&input.command, time_limit, output_file, control).await?;
        Ok(result.to_text())
    }

    /// Runs `command` and writes its full output to `output_file`.
    ///
    /// A command that fails is a normal result. `Err` means that it could not be run at all.
    /// Stopping it, or dropping the returned future, kills the command and everything it started.
    pub async fn run(
        &self,
        command: &str,
        time_limit: Option<Duration>,
        output_file: &Path,
        control: &Control<'_>,
    ) -> Result<BashResult> {
        let time_limit = time_limit.unwrap_or(self.default_timeout);
        let started = Instant::now();

        let mut process = self.start(command, output_file)?;
        let mut live = LiveOutput::open(output_file)?;
        let mut look = interval_at(Tick::now() + LIVE_PERIOD, LIVE_PERIOD);
        let too_long = sleep(time_limit);
        tokio::pin!(too_long);
        let (mut timed_out, mut stopped) = (false, false);
        let exit_code = loop {
            tokio::select! {
                exit_code = process.wait() => break exit_code?,
                () = control.stop.cancelled() => stopped = true,
                () = &mut too_long => timed_out = true,
                _ = look.tick() => {
                    if let Some(text) = live.read_new() {
                        (control.on_output)(text);
                    }
                    continue;
                }
            }
            process.kill().await?;
            break None;
        };

        Ok(BashResult {
            output: read_trimmed(output_file, self.output_limit)?,
            exit_code,
            timed_out,
            stopped,
            duration: started.elapsed(),
        })
    }

    /// Starts a background process, and tells how it started after a moment.
    async fn start_in_background(
        &self,
        command: &str,
        output_file: &Path,
        control: &Control<'_>,
    ) -> Result<String> {
        let started = Instant::now();
        let id = self.background.start(command, output_file, || self.start(command, output_file))?;
        tokio::spawn(watch(Arc::downgrade(&self.background), id));
        tokio::select! {
            () = sleep(FIRST_LOOK) => {}
            () = control.stop.cancelled() => self.background.stop(id)?,
        }
        let about = self.background.about(id, self.output_limit)?;
        let seconds = started.elapsed().as_secs_f32();
        // The same last line as a command that ran, so that the app reads it the same way.
        let ending = match self.background.state(id) {
            Some(ProcessState::Exited { code: Some(code) }) => format!("[exit {code}, {seconds:.1}s]"),
            Some(ProcessState::Exited { code: None }) => format!("[killed by a signal, {seconds:.1}s]"),
            Some(ProcessState::Stopped) => format!("[stopped by the user, {seconds:.1}s]"),
            _ => format!("[exit 0, {seconds:.1}s]"),
        };
        Ok(format!("{about}\n{ending}"))
    }

    pub(crate) fn start(&self, command: &str, output_file: &Path) -> Result<Process> {
        let file = File::create(output_file)
            .with_context(|| format!("could not create {}", output_file.display()))?;
        let stderr = file.try_clone()?;

        let folder = self.folder.now();
        // `-c`, not `-lc`: loading the login profile adds about half a second on Windows.
        let mut process = CommandWrap::with_new(&self.program, |process| {
            process
                .args(["-c", command])
                .current_dir(&folder)
                .stdin(Stdio::null())
                .stdout(file)
                .stderr(stderr);
        });
        // Group the command with everything it starts, so that all of it can be killed.
        #[cfg(windows)]
        process.wrap(process_wrap::tokio::JobObject);
        #[cfg(unix)]
        process.wrap(process_wrap::tokio::ProcessGroup::leader());

        let child = process.spawn().with_context(|| format!("could not start {}", self.program.display()))?;
        Ok(Process { child, ended: None })
    }
}

impl BashResult {
    /// The text the AI sees: the output, then one line saying how the command ended.
    pub fn to_text(&self) -> String {
        let seconds = self.duration.as_secs_f32();
        let ending = match self.exit_code {
            _ if self.stopped => format!("[stopped by the user, {seconds:.1}s]"),
            _ if self.timed_out => format!("[killed after {seconds:.1}s timeout]"),
            Some(code) => format!("[exit {code}, {seconds:.1}s]"),
            None => format!("[killed by a signal, {seconds:.1}s]"),
        };
        match self.output.trim_end() {
            "" => ending,
            output => format!("{output}\n{ending}"),
        }
    }
}

/// A running command. Dropping it before it finishes kills it.
pub(crate) struct Process {
    child: Box<dyn ChildWrapper>,
    /// The exit code once bash has ended. Inside `Some`, `None` means it was killed.
    ended: Option<Option<i32>>,
}

impl Process {
    /// Waits for bash alone (`inner_mut`): waiting for the group would also wait for what it left running.
    async fn wait(&mut self) -> Result<Option<i32>> {
        if let Some(code) = self.ended {
            return Ok(code);
        }
        let status = self.child.inner_mut().wait().await?;
        Ok(self.end(status.code()))
    }

    /// The exit code if bash has ended, without waiting. Inside `Some`, `None` means it was killed.
    pub(crate) fn try_wait(&mut self) -> Option<Option<i32>> {
        if self.ended.is_none() {
            let status = self.child.inner_mut().try_wait().ok()??;
            self.end(status.code());
        }
        self.ended
    }

    /// Notes that bash has ended, and kills what it left running, such as `server &`. This happens only
    /// once and right away: when the group is empty, its id can soon belong to another program.
    fn end(&mut self, code: Option<i32>) -> Option<i32> {
        // Fails when nothing is left (macOS answers EPERM for an empty group).
        let _ = self.child.start_kill();
        self.ended = Some(code);
        code
    }

    /// Kills the command and everything it started, without waiting for it. Does nothing once bash has
    /// ended, as [`Self::end`] killed the rest then.
    pub(crate) fn start_kill(&mut self) {
        if self.try_wait().is_none() {
            // Fails only when it has just ended.
            let _ = self.child.start_kill();
        }
    }

    /// Kills the command and everything it started.
    async fn kill(&mut self) -> Result<()> {
        self.start_kill();
        self.wait().await?;
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // Nothing more can be done here if it fails.
        self.start_kill();
    }
}

/// On Windows, `bash` on the PATH is usually WSL's, which sees a different file system. So this
/// looks for the bash that ships with Git, next to the `git.exe` on the PATH.
fn find_bash() -> Result<PathBuf> {
    if !cfg!(windows) {
        return Ok("bash".into());
    }
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|folder| folder.join("git.exe").is_file())
        .find_map(|folder| bash_of_git(&folder))
        .context("Git Bash was not found. Install Git for Windows, or set the bash path in the settings.")
}

/// `C:\Program Files\Git\cmd` -> `C:\Program Files\Git\bin\bash.exe`
fn bash_of_git(git_folder: &Path) -> Option<PathBuf> {
    git_folder.ancestors().map(|folder| folder.join("bin").join("bash.exe")).find(|bash| bash.is_file())
}

/// A path the AI can use in bash, also on Windows: `C:/work/file.txt`.
pub fn bash_path(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
