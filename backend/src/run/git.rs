//! Plain `git` commands for a run. Never a rebase, never a force: every change is a new commit or a new
//! branch, so that anything can be undone.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};

/// Who a commit of the app is by when git does not know the user.
const NAME: &str = "Codez";
const EMAIL: &str = "codez@localhost";

/// The git of one folder: the user's, or a worktree.
#[derive(Debug, Clone)]
pub struct Git {
    folder: PathBuf,
}

/// How a merge ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// The new commit.
    Done(String),
    /// Nothing to merge: the commit was already in.
    Nothing,
    /// The merge stopped with conflicts in these files. They wait in the worktree to be resolved and committed.
    Conflict(Vec<String>),
}

impl Git {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Runs git with `args` and returns what it printed, trimmed. A failure carries git's own words.
    pub fn run(&self, args: &[&str]) -> Result<String> {
        let output = self.command(args).output().context("could not start git: is it installed?")?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        if !output.status.success() {
            bail!(
                "git {} failed: {}",
                args.join(" "),
                text(&output.stderr).lines().take(6).collect::<Vec<_>>().join("\n")
            );
        }
        Ok(text(&output.stdout))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command.current_dir(&self.folder).args(args).env("GIT_TERMINAL_PROMPT", "0");
        command
    }

    /// Whether the folder is in a git repository.
    pub fn is_repo(&self) -> bool {
        self.run(&["rev-parse", "--git-dir"]).is_ok()
    }

    /// The commit checked out now.
    pub fn head(&self) -> Result<String> {
        self.run(&["rev-parse", "HEAD"])
    }

    /// The branch checked out now, `None` on a detached head.
    pub fn branch(&self) -> Result<Option<String>> {
        let name = self.run(&["rev-parse", "--abbrev-ref", "HEAD"])?;
        Ok((name != "HEAD").then_some(name))
    }

    /// The files with changes that are not committed, with untracked ones.
    pub fn uncommitted(&self) -> Result<Vec<String>> {
        let status = self.run(&["status", "--porcelain", "--untracked-files=all"])?;
        Ok(status.lines().filter_map(|line| line.get(3..)).map(str::to_owned).collect())
    }

    /// The local branches whose names start with `prefix`.
    pub fn branches(&self, prefix: &str) -> Result<Vec<String>> {
        let list = self.run(&["branch", "--list", &format!("{prefix}*"), "--format=%(refname:short)"])?;
        Ok(list.lines().map(str::to_owned).collect())
    }

    /// A new worktree at `path` on a new branch `branch` from `start`.
    pub fn add_worktree(&self, path: &Path, branch: &str, start: &str) -> Result<()> {
        self.run(&["worktree", "add", "-b", branch, &path_text(path)?, start]).map(drop)
    }

    /// A new worktree at `path` on `start`, with no branch.
    pub fn add_detached_worktree(&self, path: &Path, start: &str) -> Result<()> {
        self.run(&["worktree", "add", "--detach", &path_text(path)?, start]).map(drop)
    }

    /// Removes a worktree and what is in it.
    pub fn remove_worktree(&self, path: &Path) -> Result<()> {
        self.run(&["worktree", "remove", "--force", &path_text(path)?]).map(drop)
    }

    /// Commits every change in the folder, `None` if there was none.
    pub fn commit_all(&self, message: &str) -> Result<Option<String>> {
        self.run(&["add", "--all"])?;
        if self.run(&["diff", "--cached", "--quiet"]).is_ok() {
            return Ok(None);
        }
        self.with_author(&["commit", "--quiet", "--no-verify", "-m", message])?;
        self.head().map(Some)
    }

    /// Merges `commit` into the branch here, always with a merge commit. A conflict stays for the caller to
    /// resolve or abort with [`Git::abort_merge`].
    pub fn merge(&self, commit: &str, message: &str) -> Result<Merged> {
        let before = self.head()?;
        if self.run(&["merge-base", "--is-ancestor", commit, &before]).is_ok() {
            return Ok(Merged::Nothing);
        }
        match self.with_author(&["merge", "--no-ff", "--no-edit", "-m", message, commit]) {
            Ok(_) => Ok(Merged::Done(self.head()?)),
            Err(error) => {
                let conflicts = self.run(&["diff", "--name-only", "--diff-filter=U"])?;
                if conflicts.is_empty() {
                    return Err(error);
                }
                Ok(Merged::Conflict(conflicts.lines().map(str::to_owned).collect()))
            }
        }
    }

    pub fn abort_merge(&self) -> Result<()> {
        self.run(&["merge", "--abort"]).map(drop)
    }

    /// `(files, lines)` changed from `base` to the work here, committed or not.
    pub fn changed_size(&self, base: &str) -> Result<(usize, usize)> {
        self.run(&["add", "--all", "--intent-to-add"])?;
        let numstat = self.run(&["diff", "--numstat", base])?;
        let lines = numstat
            .lines()
            .map(|line| {
                line.split_whitespace().take(2).filter_map(|count| count.parse::<usize>().ok()).sum::<usize>()
            })
            .sum();
        Ok((numstat.lines().count(), lines))
    }

    /// The user's own name and address when git has them, else the app's.
    fn with_author(&self, args: &[&str]) -> Result<String> {
        let has_name = self.run(&["config", "user.name"]).is_ok_and(|name| !name.is_empty());
        let has_email = self.run(&["config", "user.email"]).is_ok_and(|email| !email.is_empty());
        if has_name && has_email {
            return self.run(args);
        }
        let name = format!("user.name={NAME}");
        let email = format!("user.email={EMAIL}");
        let mut all = vec!["-c", name.as_str(), "-c", email.as_str()];
        all.extend_from_slice(args);
        self.run(&all)
    }
}

fn path_text(path: &Path) -> Result<String> {
    path.to_str().map(str::to_owned).with_context(|| format!("{} is not valid text", path.display()))
}
