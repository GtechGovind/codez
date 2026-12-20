//! What the user may want after a finished task. Only looks at what happened, so it costs nothing.

use super::{
    plain_words::{LISTED, READ, SEARCHED, plain_words},
    shell,
    state::{Command, CommandResult, Entry},
};

const TEST_RUNNERS: [&str; 25] = [
    "cargo test",
    "cargo nextest",
    "npm test",
    "npm run test",
    "npm t ",
    "pnpm test",
    "yarn test",
    "jest",
    "vitest",
    "pytest",
    "go test",
    "mvn test",
    "gradle test",
    "gradlew test",
    "make test",
    "phpunit",
    "dotnet test",
    "unittest",
    "rspec",
    "mix test",
    "swift test",
    "bun test",
    "deno test",
    "ctest",
    "tox",
];
/// A shorter answer, such as a greeting, has nothing to explain.
const SHORT_ANSWER: usize = 120;
const LONG_ANSWER: usize = 1_500;

/// At most three messages that fit what the task did. `entries` are those of the task.
pub fn follow_ups(entries: &[Entry], is_git: bool) -> Vec<&'static str> {
    let answer = entries.iter().rev().find_map(|entry| match entry {
        Entry::Reply(text) => Some(text.trim()),
        _ => None,
    });
    let answer = answer.unwrap_or_default();
    // The AI asked something, and only the user knows what to say.
    if answer.ends_with('?') {
        return Vec::new();
    }
    let commands: Vec<&Command> = entries
        .iter()
        .filter_map(|entry| match entry {
            // A search of the index is not a shell command: its label could look like `cargo test`.
            Entry::Command(command) if !command.is_lookup => Some(command),
            _ => None,
        })
        .collect();
    if commands.is_empty() {
        return match answer.chars().count() {
            0..SHORT_ANSWER => Vec::new(),
            SHORT_ANSWER..LONG_ANSWER => vec!["Explain it more simply", "Give me an example"],
            _ => vec!["Make it shorter", "Explain it more simply", "Give me an example"],
        };
    }

    let last = |is_kind: fn(&str) -> bool| commands.iter().rposition(|command| is_kind(&command.text));
    let tests = last(runs_tests);
    let written = last(writes_a_file);
    let committed = last(commits).is_some_and(|commit| went_well(commands[commit]));
    if tests.is_some_and(|tests| !went_well(commands[tests])) {
        return vec!["Fix the failing test", "Explain why the test fails"];
    }
    if committed {
        return vec!["Explain the change", "What should we do next?"];
    }
    if written.is_none() {
        return vec!["Explain it in more detail", "Give me a short summary", "What should we do next?"];
    }
    let is_tested = tests > written;
    let mut next = vec![if is_tested { "Explain the change" } else { "Run the tests" }];
    next.extend(if is_git { &["Show me the diff", "Commit with a good message"][..] } else { &[] });
    if !is_git && !is_tested {
        next.push("Explain the change");
    }
    next
}

fn went_well(command: &Command) -> bool {
    // In `cargo test | tail` the exit code is the one of `tail`.
    matches!(command.result, Some(CommandResult::Exit { code: 0, .. })) && !command.output.contains("FAILED")
}

/// A command that reads or searches only names a test runner: `grep -rn pytest setup.cfg`.
pub fn runs_tests(command: &str) -> bool {
    has_step(command, |step| {
        runs_a_test_file(step) || TEST_RUNNERS.iter().any(|runner| contains_word(step, runner))
    })
}

/// Such as `python3 test_parser.py` or `node tests.js`. Not `git add test_parser.py`.
fn runs_a_test_file(step: &str) -> bool {
    const RUN_FILES: [&str; 10] =
        ["python", "python3", "node", "ruby", "bash", "sh", "zsh", "deno", "bun", "tsx"];
    let name_of = |word: &'_ str| word.rsplit('/').next().unwrap_or_default().to_owned();
    let mut words = step.split_whitespace().skip_while(|word| !RUN_FILES.contains(&name_of(word).as_str()));
    words.next();
    let file = words.find(|word| !word.starts_with('-') && *word != "run").map(name_of).unwrap_or_default();
    let is_script = [".py", ".js", ".ts", ".rb", ".sh"].iter().any(|end| file.ends_with(end));
    is_script && (file.starts_with("test") || file.contains("_test.") || file.contains(".test."))
}

pub fn commits(command: &str) -> bool {
    has_step(command, |step| contains_word(step, "git commit"))
}

/// Whether one of the steps does it, leaving out those that only look: in `cat pytest.ini; ls` no test runs.
pub fn has_step(command: &str, does: impl Fn(&str) -> bool) -> bool {
    const LOOK: [&str; 14] = [
        "cat", "head", "tail", "less", "ls", "tree", "find", "grep", "rg", "wc", "stat", "diff", "echo",
        "printf",
    ];
    let Some(steps) = shell::steps(command) else { return does(command) };
    steps.iter().any(|step| {
        let source = &command[step.source.clone()];
        let program = step.words.first().and_then(|word| word.rsplit('/').next()).unwrap_or_default();
        !LOOK.contains(&program) && !only_looks(source) && does(source)
    })
}

/// It only reads, lists or searches, so the names in it are what it looks for.
fn only_looks(command: &str) -> bool {
    plain_words(command).is_some_and(|words| [READ, LISTED, SEARCHED].contains(&words.verb))
}

/// `word` in `text`, not as a part of a longer word: `vite` is not in `invite`, and `tox` is not in
/// `toxiproxy`. A word that ends with a space, such as `npm t `, ends there anyway.
pub fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let goes_on = !word.ends_with(' ') && after.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-') && !goes_on
    })
}

/// A guess from the text of the command: `cat > a.rs`, `sed -i`, `git apply`.
fn writes_a_file(command: &str) -> bool {
    let tools = ["sed -i", "tee ", "git apply", "apply_patch", "patch -", ".write(", "write_text("];
    tools.iter().any(|tool| command.contains(tool)) || redirects_to_a_file(command)
}

/// Not `2>&1`, `> /dev/null`, `->`, `=>` or `>=`.
fn redirects_to_a_file(command: &str) -> bool {
    command.match_indices('>').any(|(place, _)| {
        let before = command[..place].chars().next_back();
        let target = command[place + 1..].trim_start_matches(['>', ' ']);
        let is_name = target.starts_with(|first: char| first.is_alphabetic() || "./~\"'$_".contains(first));
        !matches!(before, Some('-' | '=' | '<')) && is_name && !target.starts_with("/dev/")
    })
}

#[cfg(test)]
mod tests {
    use super::contains_word;

    #[test]
    fn a_word_is_not_a_part_of_a_longer_one() {
        assert!(contains_word("tox -e py312", "tox"));
        assert!(contains_word("npm run test:unit", "npm run test"));
        assert!(contains_word("npm t -- --watch", "npm t "));
        assert!(!contains_word("toxiproxy-cli list", "tox"));
        assert!(!contains_word("echo invite", "vite"));
    }
}
