//! Runs bash commands.
//!
//! Output goes to a file instead of a pipe. That keeps the full output for later, and lets a
//! command leave a background job running (`nohup server > log 2>&1 &`) without blocking us.

use std::{
    env,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use process_wrap::tokio::{ChildWrapper, CommandWrap};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::timeout;

use super::ToolSpec;
use crate::domain::Settings;

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "bash",
        description: "Run a bash command in the project folder. Returns stdout and stderr together, \
            and the exit code. The command and everything it started is killed after timeout_s \
            seconds. To keep something running, start it in the background and write to a file: \
            nohup CMD > LOG 2>&1 &",
        input: json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" },
                "timeout_s": { "type": "integer", "description": "Seconds before the command is killed" }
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
}

pub struct Bash {
    program: PathBuf,
    folder: PathBuf,
    default_timeout: Duration,
    output_limit: usize,
}

/// What happened when a command ran.
#[derive(Debug)]
pub struct BashResult {
    /// stdout and stderr together, cut in the middle if too long.
    pub output: String,
    /// `None` if the command was killed.
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration: Duration,
}

impl Bash {
    pub fn new(folder: &Path, settings: &Settings) -> Result<Self> {
        let program = match &settings.bash_path {
            Some(path) => path.clone(),
            None => find_bash()?,
        };
        Ok(Self {
            program,
            folder: folder.into(),
            default_timeout: Duration::from_secs(settings.command_timeout_s),
            output_limit: settings.output_limit,
        })
    }

    /// Runs a command the AI asked for, and returns the text it sees.
    pub async fn call(&self, input: &Value, output_file: &Path) -> Result<String> {
        let input = Input::deserialize(input).context("the input is not valid")?;
        let time_limit = input.timeout_s.map(Duration::from_secs);
        let result = self.run(&input.command, time_limit, output_file).await?;
        Ok(result.to_text())
    }

    /// Runs `command` and writes its full output to `output_file`.
    ///
    /// A command that fails is a normal result. `Err` means that it could not be run at all.
    /// Dropping the returned future kills the command.
    pub async fn run(
        &self,
        command: &str,
        time_limit: Option<Duration>,
        output_file: &Path,
    ) -> Result<BashResult> {
        let time_limit = time_limit.unwrap_or(self.default_timeout);
        let started = Instant::now();

        let mut process = self.start(command, output_file)?;
        let finished = timeout(time_limit, process.wait()).await;
        let (exit_code, timed_out) = match finished {
            Ok(exit_code) => (exit_code?, false),
            Err(_) => {
                process.kill().await?;
                (None, true)
            }
        };

        Ok(BashResult {
            output: read_trimmed(output_file, self.output_limit)?,
            exit_code,
            timed_out,
            duration: started.elapsed(),
        })
    }

    fn start(&self, command: &str, output_file: &Path) -> Result<Process> {
        let file = File::create(output_file)
            .with_context(|| format!("could not create {}", output_file.display()))?;
        let stderr = file.try_clone()?;

        // `-c`, not `-lc`: loading the login profile adds about half a second on Windows.
        let mut process = CommandWrap::with_new(&self.program, |process| {
            process
                .args(["-c", command])
                .current_dir(&self.folder)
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
        Ok(Process { child, finished: false })
    }
}

impl BashResult {
    /// The text the AI sees: the output, then one line saying how the command ended.
    pub fn to_text(&self) -> String {
        let seconds = self.duration.as_secs_f32();
        let ending = match self.exit_code {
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

/// A running command. Dropping it before it finishes kills it; this is how Stop works.
struct Process {
    child: Box<dyn ChildWrapper>,
    finished: bool,
}

impl Process {
    /// Waits for bash alone (`inner_mut`). Waiting for the group would also wait for background jobs.
    async fn wait(&mut self) -> Result<Option<i32>> {
        let status = self.child.inner_mut().wait().await?;
        self.finished = true;
        Ok(status.code())
    }

    /// Kills the command and everything it started.
    async fn kill(&mut self) -> Result<()> {
        self.child.start_kill()?;
        self.wait().await?;
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !self.finished {
            // Nothing more can be done here if it fails.
            let _ = self.child.start_kill();
        }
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

/// Reads a file, keeping only its start and end if it is longer than `limit` bytes. The middle is
/// never loaded, so a command that prints gigabytes is safe.
fn read_trimmed(path: &Path, limit: usize) -> Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let limit = limit as u64;

    if size <= limit {
        return read_text(&mut file, size);
    }
    let half = limit / 2;
    let start = read_text(&mut file, half)?;
    file.seek(SeekFrom::Start(size - half))?;
    let end = read_text(&mut file, half)?;
    let removed = size - 2 * half;
    let path = bash_path(path);
    Ok(format!("{start}\n...[{removed} bytes cut; full output: {path}]...\n{end}"))
}

/// Reads up to `bytes` bytes. Anything that is not valid UTF-8 becomes `�`.
fn read_text(file: &mut File, bytes: u64) -> Result<String> {
    let mut buffer = Vec::new();
    file.take(bytes).read_to_end(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

/// A path the AI can use in bash, also on Windows: `C:/work/file.txt`.
pub fn bash_path(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
