//! A run: the work on an approved plan, on its own branch `codez/run-N` in its own git worktree, so that the
//! user's folder, branch and edits are never changed. Each task of a helper can have a worktree of its own,
//! from the run branch, merged back when the lead says so. See `.context/pipeline.md`, section 0.
//!
//! The run gives the agents tools, and decides nothing for them: they choose when to make a worktree and
//! when to merge. Every git step is written to `log.jsonl` before it runs and again when it ends.

pub mod checks;
pub mod git;

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub use checks::{Baseline, CheckResult, Commands, TestRun};
pub use git::{Git, Merged};

use crate::{
    files::{read_json, write_json},
    questions::now_ms,
};

/// The name of the run's file in the session's folder, next to `plan.json`.
pub const RUN_FILE: &str = "run.json";
/// Runs are branches `codez/run-1`, `codez/run-2`, …
pub const BRANCH_PREFIX: &str = "codez/run-";
const LOG_FILE: &str = "log.jsonl";
const BASELINE_FILE: &str = "baseline.json";
const CHECK_FILE: &str = "last_check.json";

/// Held while a run file is read and written.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub number: u32,
    pub branch: String,
    /// The commit the run started from.
    pub start_commit: String,
    /// The branch the user was on, where Accept merges. `None` on a detached head.
    pub target: Option<String>,
    /// The user's folder.
    pub folder: PathBuf,
    /// The worktree of the run branch: the lead works here.
    pub worktree: PathBuf,
    /// Where the user's folder is in the repository: empty at its top. Commands run in the same place of a
    /// worktree.
    #[serde(default)]
    pub subfolder: PathBuf,
    #[serde(default)]
    pub tasks: Vec<TaskWork>,
}

/// A task's own worktree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskWork {
    /// `T1`, …
    pub id: String,
    pub worktree: PathBuf,
    /// The run branch's commit it started from.
    pub base: String,
    /// The subchat that works in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The merge commit on the run branch, once merged. The worktree is gone then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<String>,
}

/// Whether a run can start in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Preflight {
    /// Not in a git repository: a run needs one.
    NotGit,
    /// These files have changes that are not committed. The run starts from the last commit without them,
    /// unless the user commits them first.
    Uncommitted {
        files: Vec<String>,
    },
    Ready,
}

/// What the user chose on the plan card before the run starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeforeRun {
    /// Start the run from the last commit. Changes not committed stay in the folder, out of the run.
    Nothing,
    /// Commit the user's changes on their branch first, so that the run has them.
    CommitChanges,
    /// `git init` and a first commit, in a folder without git.
    InitGit,
    /// No run: the agents work in the user's folder.
    NoRun,
}

/// The run of one session.
#[derive(Debug, Clone)]
pub struct Runs {
    /// `<session>/run.json`
    file: PathBuf,
    /// `<home>/runs/<session>`: the worktrees and the log.
    place: PathBuf,
}

impl Runs {
    pub fn new(file: PathBuf, place: PathBuf) -> Self {
        Self { file, place }
    }

    /// The run, if one started.
    pub fn load(&self) -> Result<Option<Run>> {
        let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        self.read()
    }

    fn read(&self) -> Result<Option<Run>> {
        match self.file.exists() {
            true => read_json(&self.file).map(Some),
            false => Ok(None),
        }
    }

    pub fn preflight(folder: &Path) -> Result<Preflight> {
        let git = Git::new(folder);
        if !git.is_repo() {
            return Ok(Preflight::NotGit);
        }
        let files = git.uncommitted()?;
        Ok(match files.is_empty() {
            true => Preflight::Ready,
            false => Preflight::Uncommitted { files },
        })
    }

    /// Commits the user's own changes on their branch, with their OK, before a run starts from them.
    pub fn commit_user_changes(&self, folder: &Path, message: &str) -> Result<Option<String>> {
        let git = Git::new(folder);
        self.step("commit your changes", || git.commit_all(message))
    }

    /// `git init` in the user's folder, with their OK, and a first commit of what is there.
    pub fn init_repo(&self, folder: &Path) -> Result<()> {
        let git = Git::new(folder);
        self.step("git init", || {
            git.run(&["init", "--quiet"])?;
            git.commit_all("First commit, before Codez changes anything").map(drop)
        })
    }

    /// Starts the run from the commit the user is on: a new branch in a new worktree. The run there already,
    /// if one started.
    pub fn start(&self, folder: &Path) -> Result<Run> {
        let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(run) = self.read()? {
            return Ok(run);
        }
        let git = Git::new(folder);
        ensure!(git.is_repo(), "{} is not a git repository: a run needs one", folder.display());
        let start_commit = git.head().context("the folder has no commit yet")?;
        let taken: Vec<u32> = git
            .branches(BRANCH_PREFIX)?
            .iter()
            .filter_map(|branch| branch.strip_prefix(BRANCH_PREFIX)?.parse().ok())
            .collect();
        let number = taken.iter().max().map_or(1, |most| most + 1);
        let branch = format!("{BRANCH_PREFIX}{number}");
        let worktree = self.place.join("run");
        let subfolder = subfolder_of(&git, folder)?;
        fs::create_dir_all(&self.place)?;
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent)?;
        }
        self.step(&format!("start {branch}"), || git.add_worktree(&worktree, &branch, &start_commit))?;
        let run = Run {
            number,
            branch,
            start_commit,
            target: git.branch()?,
            folder: folder.into(),
            worktree,
            subfolder,
            tasks: Vec::new(),
        };
        write_json(&self.file, &run)?;
        Ok(run)
    }

    /// A worktree of its own for task `id`, from the run branch as it is now. The one it has, if any.
    pub fn task_worktree(&self, id: &str, owner: Option<&str>) -> Result<TaskWork> {
        let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut run = self.read()?.context("no run has started: the plan is not approved yet")?;
        if let Some(work) = run.tasks.iter_mut().find(|work| work.id == id && work.merged.is_none()) {
            if owner.is_some() {
                work.owner = owner.map(str::to_owned);
            }
            let work = work.clone();
            write_json(&self.file, &run)?;
            return Ok(work);
        }
        let lead = Git::new(&run.worktree);
        let base = lead.head()?;
        let worktree = self.place.join("tasks").join(safe_name(id));
        let git = Git::new(&run.folder);
        if worktree.exists() {
            // Left by a task that was rolled back or merged before a crash.
            let _ = git.remove_worktree(&worktree);
            let _ = fs::remove_dir_all(&worktree);
        }
        self.step(&format!("worktree for {id}"), || git.add_detached_worktree(&worktree, &base))?;
        let work = TaskWork { id: id.into(), worktree, base, owner: owner.map(str::to_owned), merged: None };
        run.tasks.retain(|other| other.id != id || other.merged.is_some());
        run.tasks.push(work.clone());
        write_json(&self.file, &run)?;
        Ok(work)
    }

    /// Commits task `id` and merges it into the run branch. Work the lead left uncommitted in the run worktree
    /// is committed first, as its own commit. A task without a worktree of its own was built in the run
    /// worktree, and is committed there. A conflict stays in the run worktree, for the lead to resolve.
    pub fn merge_task(&self, id: &str, title: &str) -> Result<Merged> {
        let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let mut run = self.read()?.context("no run has started: the plan is not approved yet")?;
        let lead = Git::new(&run.worktree);
        let message = format!("{id}: {}", title.trim());
        let Some(index) = run.tasks.iter().position(|work| work.id == id && work.merged.is_none()) else {
            let commit = self.step(&format!("commit {id}"), || lead.commit_all(&message))?;
            return Ok(commit.map_or(Merged::Nothing, Merged::Done));
        };
        let work = run.tasks[index].clone();
        let task = Git::new(&work.worktree);
        let commit = self.step(&format!("commit {id}"), || task.commit_all(&message))?;
        let commit = match commit {
            Some(commit) => commit,
            // Nothing changed in the task's worktree: the commit it may have made itself.
            None => task.head()?,
        };
        self.step("commit the lead's edits", || lead.commit_all("Lead: edits at the join"))?;
        let merged =
            self.step(&format!("merge {id}"), || lead.merge(&commit, &format!("Merge {message}")))?;
        if let Merged::Done(merge) = &merged {
            run.tasks[index].merged = Some(merge.clone());
        }
        if matches!(merged, Merged::Done(_) | Merged::Nothing) {
            if run.tasks[index].merged.is_none() {
                run.tasks[index].merged = Some(lead.head()?);
            }
            let git = Git::new(&run.folder);
            self.step(&format!("remove the worktree of {id}"), || git.remove_worktree(&work.worktree))?;
        }
        write_json(&self.file, &run)?;
        Ok(merged)
    }

    /// Where an agent's commands run: the task worktree of a helper, else the run worktree. `None` before a
    /// run starts: then the user's folder.
    pub fn workdir_of(&self, owner: Option<&str>) -> Option<PathBuf> {
        let run = self.load().ok()??;
        let task = owner.and_then(|owner| {
            run.tasks.iter().find(|work| work.merged.is_none() && work.owner.as_deref() == Some(owner))
        });
        let worktree = task.map_or(&run.worktree, |work| &work.worktree);
        Some(worktree.join(&run.subfolder))
    }

    /// `(files, lines)` the run changed from its start, committed or not.
    pub fn size(&self) -> Result<(usize, usize)> {
        let run = self.load()?.context("no run has started")?;
        Git::new(&run.worktree).changed_size(&run.start_commit)
    }

    /// Runs `work` between two lines of the log: what starts, then how it ended.
    fn step<T: std::fmt::Debug>(&self, name: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.log(json!({"step": name, "state": "start"}));
        let result = work();
        match &result {
            Ok(value) => self.log(json!({"step": name, "state": "end", "result": format!("{value:?}")})),
            Err(error) => self.log(json!({"step": name, "state": "failed", "error": format!("{error:#}")})),
        }
        result
    }

    /// One line of the log. A log that cannot be written must not stop the work.
    fn log(&self, mut line: serde_json::Value) {
        line["at"] = json!(now_ms());
        let _ = fs::create_dir_all(&self.place);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(self.place.join(LOG_FILE)) {
            let _ = writeln!(file, "{line}");
        }
    }
}

impl Runs {
    /// A worktree of the commit the run starts from (the user's commit before a run), for the baseline. The
    /// user's folder is never used: their uncommitted changes are not part of the baseline. Returns the folder
    /// to run in and the commit.
    pub fn baseline_worktree(&self, folder: &Path) -> Result<(PathBuf, String)> {
        let git = Git::new(folder);
        ensure!(git.is_repo(), "{} is not a git repository: the baseline needs a commit", folder.display());
        let commit = match self.load()? {
            Some(run) => run.start_commit,
            None => git.head().context("the folder has no commit yet")?,
        };
        let worktree = self.place.join("baseline");
        self.remove_baseline_worktree(folder);
        fs::create_dir_all(&self.place)?;
        self.step("worktree for the baseline", || git.add_detached_worktree(&worktree, &commit))?;
        Ok((worktree.join(subfolder_of(&git, folder)?), commit))
    }

    pub fn remove_baseline_worktree(&self, folder: &Path) {
        let worktree = self.place.join("baseline");
        if worktree.exists() {
            let _ = Git::new(folder).remove_worktree(&worktree);
            let _ = fs::remove_dir_all(&worktree);
        }
    }

    /// Where a check of `task` runs: its worktree while it has one, else the run worktree.
    pub fn check_folder(&self, task: Option<&str>) -> Result<PathBuf> {
        let run = self.load()?.context("no run has started: check after the user approves the plan")?;
        let work = task.and_then(|task| run.tasks.iter().find(|work| work.id == task && work.merged.is_none()));
        Ok(work.map_or(&run.worktree, |work| &work.worktree).join(&run.subfolder))
    }

    pub fn baseline(&self) -> Result<Option<Baseline>> {
        let file = self.place.join(BASELINE_FILE);
        match file.exists() {
            true => read_json(&file).map(Some),
            false => Ok(None),
        }
    }

    pub fn save_baseline(&self, baseline: &Baseline) -> Result<()> {
        fs::create_dir_all(&self.place)?;
        self.log(json!({"step": "baseline", "state": "end", "result": baseline.summary()}));
        write_json(&self.place.join(BASELINE_FILE), baseline)
    }

    /// The last full check, for the report.
    pub fn last_check(&self) -> Result<Option<CheckResult>> {
        let file = self.place.join(CHECK_FILE);
        match file.exists() {
            true => read_json(&file).map(Some),
            false => Ok(None),
        }
    }

    pub fn save_check(&self, check: &CheckResult, what: &str) -> Result<()> {
        fs::create_dir_all(&self.place)?;
        self.log(json!({"step": format!("check {what}"), "state": "end", "result": check.summary()}));
        write_json(&self.place.join(CHECK_FILE), check)
    }
}

/// Where `folder` is in its repository: empty at the top.
fn subfolder_of(git: &Git, folder: &Path) -> Result<PathBuf> {
    let top = PathBuf::from(git.run(&["rev-parse", "--show-toplevel"])?);
    Ok(match (fs::canonicalize(folder), fs::canonicalize(&top)) {
        (Ok(folder), Ok(top)) => folder.strip_prefix(top).map(Path::to_path_buf).unwrap_or_default(),
        _ => PathBuf::new(),
    })
}

/// A task id as a folder name.
fn safe_name(id: &str) -> String {
    id.chars()
        .map(|letter| if letter.is_ascii_alphanumeric() || letter == '-' { letter } else { '_' })
        .collect()
}

/// Where an agent's commands run, looked up for each command: a run can start, and a task worktree can be
/// made, while the agent works.
#[derive(Debug, Clone)]
pub struct Workdir {
    /// The user's folder: before a run, and without one.
    folder: PathBuf,
    /// The run of the session, and the agent's session id if it is a helper.
    run: Option<(Runs, Option<String>)>,
}

impl Workdir {
    pub fn fixed(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), run: None }
    }

    /// In the run of `runs` once it starts. `helper`: the session id of a subchat, which works in its task's
    /// worktree once it has one.
    pub fn in_run(self, runs: Runs, helper: Option<String>) -> Self {
        Self { run: Some((runs, helper)), ..self }
    }

    pub fn now(&self) -> PathBuf {
        let in_run = self.run.as_ref().and_then(|(runs, helper)| runs.workdir_of(helper.as_deref()));
        in_run.filter(|folder| folder.is_dir()).unwrap_or_else(|| self.folder.clone())
    }
}

impl From<&Path> for Workdir {
    fn from(folder: &Path) -> Self {
        Self::fixed(folder)
    }
}

impl From<&PathBuf> for Workdir {
    fn from(folder: &PathBuf) -> Self {
        Self::fixed(folder)
    }
}
