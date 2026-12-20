//! The build and test commands of a project, what their output says, and how a check compares with the
//! baseline. Pipeline v16, sections 1 and 5: only new failures count; an old test that fails runs again,
//! and if it passes then it is flaky.
//!
//! The commands come from `.codez/checks.toml` in the project if it has one, else from the files of the
//! project (Cargo.toml, package.json, go.mod, pyproject.toml, a Makefile with `test`).

use std::{collections::BTreeSet, fs, path::Path};

use serde::{Deserialize, Serialize};

/// The file a project can name its own commands in: lines `build = "…"`, `test = "…"`, `test_one = "…"`.
pub const CHECKS_FILE: &str = ".codez/checks.toml";

/// How to build and test a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Commands {
    pub build: Option<String>,
    pub test: Option<String>,
    /// Runs one test: `{name}` is replaced by its name.
    pub test_one: Option<String>,
    /// Where they came from: `.codez/checks.toml`, `Cargo.toml`, …
    pub source: String,
}

impl Commands {
    /// The commands of the project in `folder`. Empty if it has none that the app knows.
    pub fn of(folder: &Path) -> Self {
        if let Ok(text) = fs::read_to_string(folder.join(CHECKS_FILE)) {
            let mut commands = from_toml(&text);
            commands.source = CHECKS_FILE.into();
            return commands;
        }
        let has = |file: &str| folder.join(file).is_file();
        let read = |file: &str| fs::read_to_string(folder.join(file)).unwrap_or_default();
        let commands = |build: Option<&str>, test: &str, test_one: &str, source: &str| Self {
            build: build.map(str::to_owned),
            test: Some(test.into()),
            test_one: Some(test_one.into()),
            source: source.into(),
        };
        if has("Cargo.toml") {
            let workspace = if read("Cargo.toml").contains("[workspace]") { " --workspace" } else { "" };
            return commands(
                Some(&format!("cargo build{workspace} --all-targets")),
                &format!("cargo test{workspace} --no-fail-fast"),
                &format!("cargo test{workspace} -- --exact {{name}}"),
                "Cargo.toml",
            );
        }
        if has("go.mod") {
            return commands(Some("go build ./..."), "go test ./...", "go test ./... -run '^{name}$'", "go.mod");
        }
        if has("package.json") {
            let scripts = serde_json::from_str::<serde_json::Value>(&read("package.json")).unwrap_or_default();
            let scripts = &scripts["scripts"];
            let build = scripts.get("build").is_some().then_some("npm run build");
            if scripts.get("test").is_some() {
                return commands(build, "npm test", "npm test -- -t '{name}'", "package.json");
            }
            return Self { build: build.map(str::to_owned), source: "package.json".into(), ..Self::default() };
        }
        if has("pyproject.toml") || has("pytest.ini") || has("setup.py") {
            return commands(None, "python -m pytest -q -rf", "python -m pytest -q '{name}'", "Python project");
        }
        if read("Makefile").lines().any(|line| line.starts_with("test:")) {
            return Self { test: Some("make test".into()), source: "Makefile".into(), ..Self::default() };
        }
        Self::default()
    }

    /// The command that runs only the test `name`, if the project has one.
    pub fn one_test(&self, name: &str) -> Option<String> {
        self.test_one.as_ref().map(|template| template.replace("{name}", name))
    }
}

/// `build = "cargo build"`, one per line. Only these keys and quoted values: no other TOML.
fn from_toml(text: &str) -> Commands {
    let mut commands = Commands::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"').trim_matches('\'').to_owned();
        match key.trim() {
            "build" => commands.build = Some(value),
            "test" => commands.test = Some(value),
            "test_one" => commands.test_one = Some(value),
            _ => {}
        }
    }
    commands
}

/// What one test run printed about each test, as far as the output says.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TestRun {
    pub passed: BTreeSet<String>,
    pub failed: BTreeSet<String>,
    /// The command ended well.
    pub is_ok: bool,
}

impl TestRun {
    /// Reads cargo, go and pytest output. Other runners give only `is_ok`.
    pub fn read(output: &str, is_ok: bool) -> Self {
        let mut run = Self { is_ok, ..Self::default() };
        for line in output.lines().map(str::trim) {
            // cargo: `test tools::a_test ... ok` / `... FAILED`
            if let Some(rest) = line.strip_prefix("test ")
                && let Some((name, result)) = rest.rsplit_once(" ... ")
            {
                match result.trim() {
                    "ok" => _ = run.passed.insert(name.trim().to_owned()),
                    "FAILED" => _ = run.failed.insert(name.trim().to_owned()),
                    _ => {}
                }
                continue;
            }
            // go: `--- PASS: TestName (0.00s)` / `--- FAIL: TestName (0.00s)`
            if let Some(rest) = line.strip_prefix("--- PASS: ") {
                run.passed.insert(first_word(rest));
            } else if let Some(rest) = line.strip_prefix("--- FAIL: ") {
                run.failed.insert(first_word(rest));
            // pytest with -rf: `FAILED tests/test_a.py::test_b - AssertionError`
            } else if let Some(rest) = line.strip_prefix("FAILED ") {
                run.failed.insert(first_word(rest));
            }
        }
        // A test that failed is not also a pass, also when the runner printed both.
        run.passed.retain(|name| !run.failed.contains(name));
        run
    }

    /// The tests that ran.
    pub fn count(&self) -> usize {
        self.passed.len() + self.failed.len()
    }
}

fn first_word(text: &str) -> String {
    text.split_whitespace().next().unwrap_or_default().to_owned()
}

/// Build and tests on the start commit, before any change.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Baseline {
    pub commit: String,
    pub commands: Commands,
    /// `None` without a build command.
    pub builds: Option<bool>,
    /// `None` without a test command.
    pub tests: Option<TestRun>,
    /// Failed twice.
    pub broken: BTreeSet<String>,
    /// Failed once, passed the other time.
    pub flaky: BTreeSet<String>,
}

impl Baseline {
    /// From the first and, if any failed, the second test run.
    pub fn of(commit: String, commands: Commands, builds: Option<bool>, first: Option<TestRun>, second: Option<TestRun>) -> Self {
        let (broken, flaky) = match (&first, &second) {
            (Some(first), Some(second)) => (
                first.failed.intersection(&second.failed).cloned().collect(),
                first.failed.symmetric_difference(&second.failed).cloned().collect(),
            ),
            (Some(first), None) => (first.failed.clone(), BTreeSet::new()),
            _ => Default::default(),
        };
        Self { commit, commands, builds, tests: first, broken, flaky }
    }

    /// `builds · 537 tests pass · 1 flaky · 2 broken`, for the plan card.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        match self.builds {
            Some(true) => parts.push("builds".to_owned()),
            Some(false) => parts.push("does not build".to_owned()),
            None => {}
        }
        if let Some(tests) = &self.tests {
            let passing = tests.passed.len() + self.flaky.iter().filter(|name| tests.failed.contains(*name)).count();
            match tests.count() {
                0 if tests.is_ok => parts.push("tests pass".into()),
                0 => parts.push("tests fail".into()),
                _ => parts.push(format!("{passing} tests pass")),
            }
        } else if self.commands.test.is_none() {
            parts.push("no test command".into());
        }
        if !self.flaky.is_empty() {
            parts.push(format!("{} flaky ({})", self.flaky.len(), names(&self.flaky)));
        }
        if !self.broken.is_empty() {
            parts.push(format!("{} broken ({})", self.broken.len(), names(&self.broken)));
        }
        parts.join(" · ")
    }
}

/// What a check found, against the baseline.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CheckResult {
    pub builds: Option<bool>,
    pub tests: Option<TestRun>,
    /// Failed here, and not broken in the baseline, also when run again: these count.
    pub new_failures: BTreeSet<String>,
    /// Failed, then passed when run again.
    pub flaky: BTreeSet<String>,
    /// The tests failed but the output names none, and the baseline's passed: it counts as a failure.
    pub unnamed_failure: bool,
}

impl CheckResult {
    /// `again`: the tests run once more if any failed that was not broken before.
    pub fn of(baseline: Option<&Baseline>, builds: Option<bool>, first: Option<TestRun>, again: Option<TestRun>) -> Self {
        let broken = baseline.map(|baseline| baseline.broken.clone()).unwrap_or_default();
        let candidates: BTreeSet<String> =
            first.iter().flat_map(|run| run.failed.difference(&broken).cloned()).collect();
        let (new_failures, flaky) = match &again {
            Some(again) => candidates.iter().cloned().partition(|name| again.failed.contains(name)),
            None => (candidates, BTreeSet::new()),
        };
        let baseline_ok = baseline.and_then(|baseline| baseline.tests.as_ref()).is_none_or(|tests| tests.is_ok);
        let unnamed_failure = first.as_ref().is_some_and(|run| !run.is_ok && run.failed.is_empty()) && baseline_ok;
        Self { builds, tests: first, new_failures, flaky, unnamed_failure }
    }

    /// Nothing new fails, and it builds.
    pub fn is_green(&self) -> bool {
        self.builds != Some(false) && self.new_failures.is_empty() && !self.unnamed_failure
    }

    /// `PASS · builds · 540 tests pass · 1 flaky (a)` or `FAIL · 2 new failures (a, b)`.
    pub fn summary(&self) -> String {
        let mut parts = vec![if self.is_green() { "PASS" } else { "FAIL" }.to_owned()];
        match self.builds {
            Some(true) => parts.push("builds".into()),
            Some(false) => parts.push("does not build".into()),
            None => {}
        }
        if let Some(tests) = &self.tests {
            parts.push(format!("{} tests pass", tests.passed.len() + self.flaky.len()));
        }
        if !self.new_failures.is_empty() {
            parts.push(format!("{} new failures ({})", self.new_failures.len(), names(&self.new_failures)));
        }
        if self.unnamed_failure {
            parts.push("the tests failed".into());
        }
        if !self.flaky.is_empty() {
            parts.push(format!("{} flaky ({})", self.flaky.len(), names(&self.flaky)));
        }
        parts.join(" · ")
    }
}

/// `a, b, c and 4 more`
fn names(names: &BTreeSet<String>) -> String {
    let first: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
    match names.len() {
        0..=3 => first.join(", "),
        count => format!("{} and {} more", first.join(", "), count - 3),
    }
}
