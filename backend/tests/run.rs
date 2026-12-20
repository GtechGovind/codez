//! Pipeline phase 2a: a run works on its own branch in its own worktree, and never changes the user's folder.

mod support;

use std::{fs, path::Path, process::Command};

use codez_backend::{
    Backend,
    run::{BeforeRun, Git, Merged, Preflight, Runs},
};
use serde_json::json;
use support::test_keys;
use tempfile::{TempDir, tempdir};

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@localhost"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository with one commit of `README.md` and `src/lib.rs`, on branch `main`.
fn repo() -> TempDir {
    let folder = tempdir().unwrap();
    git(folder.path(), &["init", "--quiet", "--initial-branch=main"]);
    fs::write(folder.path().join("README.md"), "# demo\n").unwrap();
    fs::create_dir(folder.path().join("src")).unwrap();
    fs::write(folder.path().join("src/lib.rs"), "pub fn one() -> u32 {\n    1\n}\n").unwrap();
    git(folder.path(), &["add", "."]);
    git(folder.path(), &["commit", "--quiet", "-m", "first"]);
    folder
}

/// The run of a session called `name`, its files in `place`.
fn runs_in(place: &Path, name: &str) -> Runs {
    Runs::new(place.join(name).join("run.json"), place.join("runs").join(name))
}

#[test]
fn preflight_says_what_a_run_needs() {
    let plain = tempdir().unwrap();
    assert_eq!(Runs::preflight(plain.path()).unwrap(), Preflight::NotGit);
    let repo = repo();
    assert_eq!(Runs::preflight(repo.path()).unwrap(), Preflight::Ready);
    fs::write(repo.path().join("notes.txt"), "mine").unwrap();
    assert_eq!(
        Runs::preflight(repo.path()).unwrap(),
        Preflight::Uncommitted { files: vec!["notes.txt".into()] }
    );
}

#[test]
fn a_run_has_its_own_branch_and_never_touches_the_folder() {
    let (repo, place) = (repo(), tempdir().unwrap());
    fs::write(repo.path().join("notes.txt"), "mine, not committed").unwrap();
    let runs = runs_in(place.path(), "a");
    let run = runs.start(repo.path()).unwrap();
    assert_eq!(run.branch, "codez/run-1");
    assert_eq!(run.target.as_deref(), Some("main"));
    assert_eq!(runs.start(repo.path()).unwrap(), run, "started once");
    assert!(!run.worktree.join("notes.txt").exists(), "uncommitted changes stay out of the run");

    fs::write(run.worktree.join("README.md"), "# changed by the run\n").unwrap();
    let merged = runs.merge_task("T1", "Change the readme").unwrap();
    assert!(matches!(merged, Merged::Done(_)), "built in the run worktree: committed there");
    assert_eq!(
        fs::read_to_string(repo.path().join("README.md")).unwrap(),
        "# demo\n",
        "the folder is as it was"
    );
    assert_eq!(git(repo.path(), &["branch", "--show-current"]), "main", "and on its branch");
    assert_eq!(fs::read_to_string(repo.path().join("notes.txt")).unwrap(), "mine, not committed");
    assert_eq!(git(repo.path(), &["log", "-1", "--format=%s", "codez/run-1"]), "T1: Change the readme");

    let second = runs_in(place.path(), "b").start(repo.path()).unwrap();
    assert_eq!(second.branch, "codez/run-2", "another session, another run");
}

#[test]
fn a_task_worktree_is_merged_with_a_merge_commit() {
    let (repo, place) = (repo(), tempdir().unwrap());
    let runs = runs_in(place.path(), "a");
    let run = runs.start(repo.path()).unwrap();
    let work = runs.task_worktree("T2", Some("helper-1")).unwrap();
    assert_eq!(runs.workdir_of(Some("helper-1")), Some(work.worktree.clone()), "the helper works there");
    assert_eq!(runs.workdir_of(None), Some(run.worktree.clone()), "the lead in the run worktree");

    fs::write(work.worktree.join("src/two.rs"), "pub fn two() -> u32 {\n    2\n}\n").unwrap();
    fs::write(run.worktree.join("src/lib.rs"), "pub mod two;\npub fn one() -> u32 {\n    1\n}\n").unwrap();
    let Merged::Done(merge) = runs.merge_task("T2", "Add two").unwrap() else { panic!("merged") };
    let parents = git(&run.worktree, &["log", "-1", "--format=%P", &merge]);
    assert_eq!(parents.split_whitespace().count(), 2, "a merge commit, never a fast-forward");
    assert_eq!(
        git(&run.worktree, &["log", "--first-parent", "--format=%s", "-2"]),
        "Merge T2: Add two\nLead: edits at the join"
    );
    assert_eq!(git(&run.worktree, &["log", "-1", "--format=%s", &format!("{merge}^2")]), "T2: Add two");
    assert!(run.worktree.join("src/two.rs").exists());
    assert!(!work.worktree.exists(), "its worktree is gone");
    assert_eq!(
        runs.workdir_of(Some("helper-1")),
        Some(run.worktree),
        "a merged task's helper goes back to the run"
    );
    assert_eq!(runs.merge_task("T2", "Add two").unwrap(), Merged::Nothing, "merged before: nothing new");
}

#[test]
fn a_conflict_waits_in_the_run_worktree() {
    let (repo, place) = (repo(), tempdir().unwrap());
    let runs = runs_in(place.path(), "a");
    let run = runs.start(repo.path()).unwrap();
    let first = runs.task_worktree("T1", None).unwrap();
    let second = runs.task_worktree("T2", None).unwrap();
    fs::write(first.worktree.join("README.md"), "# one\n").unwrap();
    fs::write(second.worktree.join("README.md"), "# two\n").unwrap();
    assert!(matches!(runs.merge_task("T1", "One").unwrap(), Merged::Done(_)));
    assert_eq!(runs.merge_task("T2", "Two").unwrap(), Merged::Conflict(vec!["README.md".into()]));
    assert!(second.worktree.exists(), "the task's work is kept");

    // The lead resolves it, and merges again.
    fs::write(run.worktree.join("README.md"), "# one and two\n").unwrap();
    assert!(matches!(runs.merge_task("T2", "Two").unwrap(), Merged::Done(_) | Merged::Nothing));
    assert_eq!(fs::read_to_string(run.worktree.join("README.md")).unwrap(), "# one and two\n");
    assert!(!second.worktree.exists());
    assert_eq!(fs::read_to_string(repo.path().join("README.md")).unwrap(), "# demo\n");
}

#[test]
fn commands_run_in_the_same_subfolder_of_the_worktree() {
    let (repo, place) = (repo(), tempdir().unwrap());
    let runs = runs_in(place.path(), "a");
    let run = runs.start(&repo.path().join("src")).unwrap();
    assert_eq!(run.subfolder, Path::new("src"));
    assert_eq!(runs.workdir_of(None), Some(run.worktree.join("src")));
}

#[test]
fn approving_a_plan_starts_its_run() {
    let (repo, home) = (repo(), tempdir().unwrap());
    let backend = Backend::new(home.path(), test_keys("run-approve"));
    let id = backend.create_session(repo.path()).unwrap().id;
    let plan = json!({"version": 1, "size": "normal", "tasks": []});
    fs::write(home.path().join("sessions").join(&id).join("plan.json"), plan.to_string()).unwrap();
    assert_eq!(backend.run_preflight(&id).unwrap(), Preflight::Ready);
    assert_eq!(backend.run(&id).unwrap(), None);
    assert!(!backend.approve_plan(&id, 1).unwrap(), "no task waits");
    let run = backend.run(&id).unwrap().expect("a run");
    assert_eq!(run.branch, "codez/run-1");
    assert!(run.worktree.starts_with(home.path().join("runs")), "out of the user's folder");
}

#[test]
fn the_user_can_commit_first_or_set_up_git() {
    let (repo, home) = (repo(), tempdir().unwrap());
    let backend = Backend::new(home.path(), test_keys("run-before"));
    let id = backend.create_session(repo.path()).unwrap().id;
    let plan = json!({"version": 1, "size": "normal", "tasks": []});
    fs::write(home.path().join("sessions").join(&id).join("plan.json"), plan.to_string()).unwrap();
    fs::write(repo.path().join("notes.txt"), "mine").unwrap();
    backend.approve_plan_with(&id, 1, BeforeRun::CommitChanges).unwrap();
    let run = backend.run(&id).unwrap().unwrap();
    assert!(run.worktree.join("notes.txt").exists(), "committed on the user's branch, so in the run");
    assert_eq!(
        git(repo.path(), &["log", "-1", "--format=%s", "main"]),
        "Work in progress, before a Codez run"
    );

    let (plain, home) = (tempdir().unwrap(), tempdir().unwrap());
    fs::write(plain.path().join("a.txt"), "a").unwrap();
    let backend = Backend::new(home.path(), test_keys("run-init"));
    let id = backend.create_session(plain.path()).unwrap().id;
    fs::write(home.path().join("sessions").join(&id).join("plan.json"), plan.to_string()).unwrap();
    assert_eq!(backend.run_preflight(&id).unwrap(), Preflight::NotGit);
    backend.approve_plan_with(&id, 1, BeforeRun::NoRun).unwrap();
    assert_eq!(backend.run(&id).unwrap(), None, "no git and no run: the agents work in the folder");
    backend.approve_plan_with(&id, 1, BeforeRun::InitGit).unwrap();
    assert!(Git::new(plain.path()).is_repo());
    assert!(backend.run(&id).unwrap().unwrap().worktree.join("a.txt").exists());
}
