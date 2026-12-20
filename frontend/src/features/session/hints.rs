//! What the chat says about a command: that it ran and what it was for, not the command itself.

use super::{
    follow_ups::{commits, contains_word, only_looks, runs_tests},
    plain_words::{
        ADDED, CREATED, DELETED, EDITED, LISTED, PlainWords, READ, SEARCHED, WROTE, plain_words, useful_line,
    },
    state::{Command, CommandResult},
    words::{capitalized, plural, time_limit},
};
use crate::ui::IconName;

/// Programs whose second word says more than the first: `cargo build`.
const WITH_SECOND_WORD: [&str; 13] =
    ["cargo", "git", "npm", "pnpm", "yarn", "go", "docker", "gh", "brew", "make", "pip", "kubectl", "uv"];
/// They run until they are stopped.
const SERVERS: [&str; 15] = [
    "npm run dev",
    "npm start",
    "npm run start",
    "pnpm dev",
    "yarn dev",
    "http.server",
    "runserver",
    "vite",
    "next dev",
    "flask run",
    "uvicorn",
    "rails server",
    "php -S",
    "cargo watch",
    "serve",
];
/// A group names this many different things.
const MOST_HINTS: usize = 3;

/// One line of the chat about one command or several.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub icon: IconName,
    /// `Ran a command`
    pub title: String,
    /// `searched the code`
    pub hint: String,
    /// How many lines were written, if we know.
    pub lines: Option<usize>,
}

/// What a command does, as far as the chat tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Created,
    Changed,
    Searched,
    Other,
}

impl Deed {
    pub fn of(words: &PlainWords) -> Self {
        match words.verb {
            WROTE => Self::Created,
            ADDED | EDITED => Self::Changed,
            SEARCHED => Self::Searched,
            _ => Self::Other,
        }
    }

    pub fn is_file(self) -> bool {
        matches!(self, Self::Created | Self::Changed)
    }

    fn icon(self) -> IconName {
        match self {
            Self::Created => IconName::FilePlus,
            Self::Changed => IconName::Edit,
            Self::Searched => IconName::Search,
            Self::Other => IconName::Prompt,
        }
    }
}

/// What the command did, or does while it runs. `None` if we are not sure, or if it failed.
pub fn deed(command: &Command) -> Option<PlainWords> {
    if command.is_lookup {
        return None;
    }
    match command.result {
        None => plain_words(&command.text),
        Some(_) => command.plain_words.clone(),
    }
}

/// What a `plan` or `ask` call without a card did, in plain words: `Moved T3 to review`.
pub fn pipeline_label(command: &Command) -> Option<&str> {
    let text = command.text.as_str();
    let label = ["plan: ", "ask: ", "run: ", "agent: "].iter().find_map(|prefix| text.strip_prefix(prefix));
    command.is_lookup.then_some(label)?
}

/// The line about one command.
pub fn line(command: &Command) -> Line {
    if let Some(label) = pipeline_label(command) {
        return Line { icon: IconName::Lines, title: label.into(), hint: String::new(), lines: None };
    }
    let words = deed(command);
    let deed = words.as_ref().map_or(Deed::Other, Deed::of);
    if let Some(words) = words.filter(|_| deed.is_file()) {
        let verb = match (deed, &command.result) {
            // A whole file was written; it may have been there before.
            (Deed::Created, None) => "Writing",
            (Deed::Created, _) => "Wrote",
            (_, None) => "Changing",
            _ => "Changed",
        };
        let title = match words.what.len() {
            1 => format!("{verb} a file"),
            count => format!("{verb} {count} files"),
        };
        let content = words.content.clone().and_then(|content| command.text.get(content));
        let lines = content.map(|content| content.lines().count());
        return Line { icon: deed.icon(), title, hint: file_names(&words.what), lines };
    }
    let title = match &command.result {
        None => "Running a command".into(),
        Some(CommandResult::Exit { .. }) => "Ran a command".into(),
        Some(CommandResult::TimedOut { seconds }) => {
            format!("Stopped a command after {}", time_limit(*seconds))
        }
        Some(CommandResult::Stopped) => "Stopped a command".into(),
        Some(CommandResult::Failed) => "Could not run a command".into(),
    };
    Line { icon: deed.icon(), title, hint: purpose(command), lines: None }
}

/// The line about several finished commands.
pub fn group_line(commands: &[&Command]) -> Line {
    let files = |kinds: &[Deed]| {
        let words = commands.iter().filter_map(|command| deed(command));
        let words = words.filter(|words| kinds.contains(&Deed::of(words)));
        // After a `cd`, the same name can be another file.
        let in_folder =
            |words: PlainWords| words.what.into_iter().map(move |name| (words.folder.clone(), name));
        let mut names: Vec<_> = words.flat_map(in_folder).collect();
        names.sort();
        names.dedup();
        names.len()
    };
    let mut hints = Vec::new();
    let (created, changed) = (files(&[Deed::Created]), files(&[Deed::Created, Deed::Changed]));
    if changed > 0 {
        let verb = if created == changed { "wrote" } else { "changed" };
        hints.push(format!("{verb} {}", plural(changed, "file")));
    }
    for command in commands {
        let is_file = deed(command).is_some_and(|words| Deed::of(&words).is_file());
        let hint = purpose(command);
        if !is_file && !hints.contains(&hint) {
            hints.push(hint);
        }
    }
    hints.truncate(MOST_HINTS);
    let title = format!("Ran {}", plural(commands.len(), "command"));
    let icon = if changed > 0 { IconName::Edit } else { IconName::Prompt };
    Line { icon, title, hint: hints.join(", "), lines: None }
}

/// One command of an opened group, as a sentence of what it did: `Wrote retry.rs`, `Searched the code`,
/// `Ran cargo build`.
pub fn step_title(command: &Command) -> String {
    let line = line(command);
    if deed(command).is_some_and(|words| Deed::of(&words).is_file()) {
        let verb = line.title.split(' ').next().unwrap_or_default();
        return format!("{verb} {}", line.hint);
    }
    let purpose = purpose(command);
    let is_program = !command.is_lookup && purpose == program(&command.text);
    match purpose.as_str() {
        "" => "Ran a command".into(),
        "tests" => "Ran the tests".into(),
        "commit" => "Made a commit".into(),
        "dev server" => "Started a dev server".into(),
        _ if is_program => format!("Ran {purpose}"),
        _ => capitalized(&purpose),
    }
}

/// What a command is for, in a few words: `tests`, `searched the code`, `cargo build`.
pub fn purpose(command: &Command) -> String {
    if let Some(label) = pipeline_label(command) {
        // `Moved T3 to review` is said within a line: `moved T3 to review`.
        let mut letters = label.chars();
        return letters.next().map(|first| first.to_lowercase().chain(letters).collect()).unwrap_or_default();
    }
    if command.is_lookup {
        let is_running = command.result.is_none();
        let purpose = match command.text.split(':').next().unwrap_or_default() {
            "search" if is_running => "searching the index",
            "search" => "searched the index",
            "process" if command.text.starts_with("process: stop") => "stopped a background process",
            "process" => "read a background process",
            _ => "kept a note",
        };
        return purpose.into();
    }
    if runs_tests(&command.text) {
        return "tests".into();
    }
    if commits(&command.text) {
        return "commit".into();
    }
    if !only_looks(&command.text) && SERVERS.iter().any(|server| contains_word(&command.text, server)) {
        return "dev server".into();
    }
    if let Some(words) = deed(command) {
        let is_running = command.result.is_none();
        let purpose = match words.verb {
            SEARCHED if is_running => "searching the code".into(),
            SEARCHED => "searched the code".into(),
            LISTED if is_running => "listing files".into(),
            LISTED => "listed files".into(),
            READ => format!("read {}", file_names(&words.what)),
            CREATED => "created a folder".into(),
            DELETED => format!("deleted {}", file_names(&words.what)),
            _ => program(&command.text),
        };
        return purpose;
    }
    program(&command.text)
}

/// `cargo build`, `python3`, without the folder of the program and without variables before it.
fn program(command: &str) -> String {
    let line = useful_line(command);
    // Words that only say how the program runs, not which one.
    const BEFORE: [&str; 5] = ["sudo", "time", "nohup", "exec", "env"];
    let mut words =
        line.split_whitespace().skip_while(|word| word.contains('=') || BEFORE.contains(word)).peekable();
    if words.peek().is_some_and(|word| ["for", "while", "until"].contains(word)) {
        return "a loop".into();
    }
    let Some(program) = words.next().map(|word| word.rsplit('/').next().unwrap_or(word)) else {
        return String::new();
    };
    let is_word = |word: &&str| word.chars().all(|letter| letter.is_alphanumeric() || "-_:".contains(letter));
    let second = words.next().filter(is_word).filter(|word| !word.starts_with('-'));
    match second.filter(|_| WITH_SECOND_WORD.contains(&program)) {
        Some(second) => format!("{program} {second}"),
        None => program.into(),
    }
}

/// `retry.rs, client.rs`, or `a.rs and 4 more`.
fn file_names(paths: &[String]) -> String {
    let name = |path: &String| path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_owned();
    match paths {
        [first, rest @ ..] if rest.len() > 2 => format!("{} and {} more", name(first), rest.len()),
        _ => paths.iter().map(name).collect::<Vec<_>>().join(", "),
    }
}

/// `0.2s`, `2m 14s`, as a terminal writes it.
pub fn seconds_text(seconds: f64) -> String {
    super::words::command_time(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finished(text: &str, output: &str) -> Command {
        let mut command = Command { text: text.into(), ..Command::default() };
        command.finish(output);
        command
    }

    fn shown(command: &Command) -> String {
        let Line { title, hint, .. } = line(command);
        format!("{title} · {hint}")
    }

    #[test]
    fn the_same_name_in_two_folders_is_two_files() {
        let frontend = finished("cd frontend && sed -i s/a/b/ src/main.rs", "[exit 0, 0.1s]");
        let backend = finished("cd backend && sed -i s/a/b/ src/main.rs", "[exit 0, 0.1s]");
        let again = finished("cd backend && sed -i s/b/c/ src/main.rs", "[exit 0, 0.1s]");
        assert_eq!(group_line(&[&frontend, &backend, &again]).hint, "changed 2 files");
    }

    #[test]
    fn hidden_errors_and_lookalike_words_are_seen() {
        use super::super::shell::steps;
        for command in ["cargo build >/dev/null 2>&1", "cargo build &>/dev/null"] {
            assert!(steps(command).unwrap()[0].hides_errors, "{command}");
        }
        assert!(!steps("cargo build >/dev/null").unwrap()[0].hides_errors);

        assert!(!runs_tests("grep -rn pytest setup.cfg"));
        assert!(!runs_tests("cat docs/how-to-run-cargo test.md"));
        assert!(runs_tests("cd backend && cargo test"));
        assert!(!commits("grep -n 'git commit' CONTRIBUTING.md"));
        assert_ne!(purpose(&finished("echo invite", "invite\n[exit 0, 0.0s]")), "dev server");
    }

    #[test]
    fn a_search_of_the_index_is_not_a_shell_command() {
        use super::super::{follow_ups::follow_ups, state::Entry};
        let mut search = Command {
            text: "search: cargo test | a > out.txt".into(),
            is_lookup: true,
            ..Command::default()
        };
        assert_eq!(purpose(&search), "searching the index");
        search.finish("search: 2 queries, 0 candidates\n[exit 0, 0.0s]");

        assert_eq!(search.result, Some(CommandResult::Exit { code: 0, seconds: 0.0 }));
        assert_eq!(purpose(&search), "searched the index");
        assert_eq!(deed(&search), None);
        let entries =
            [Entry::Command(search), Entry::Reply("It is in client.rs, where the retries are.".into())];
        assert!(!follow_ups(&entries, true).contains(&"Fix the failing test"));

        let read = Command { text: "process: read 2".into(), is_lookup: true, ..Command::default() };
        assert_eq!(purpose(&read), "read a background process");
        let stop = Command { text: "process: stop 2".into(), ..read };
        assert_eq!(purpose(&stop), "stopped a background process");
    }

    #[test]
    fn the_chat_names_the_deed_and_not_the_command() {
        let write = "mkdir -p src && cat > src/retry.rs <<'EOF'\nfn a() {}\nfn b() {}\nEOF";
        let written = finished(write, "[exit 0, 0.1s]");
        assert_eq!(shown(&written), "Wrote a file · retry.rs");
        assert_eq!(line(&written).lines, Some(2));
        let edited = finished("sed -i s/a/b/ src/client.rs", "[exit 0, 0.1s]");
        assert_eq!(shown(&edited), "Changed a file · client.rs");
        let failed = finished(write, "bash: no\n[exit 1, 0.1s]");
        assert_eq!(line(&failed).title, "Ran a command", "nothing was created");

        let ok = |text: &str| shown(&finished(text, "[exit 0, 0.1s]"));
        assert_eq!(ok("rg -n \"fn chat\" src"), "Ran a command · searched the code");
        assert_eq!(ok("cd a && cargo test -p b 2>&1 | tail"), "Ran a command · tests");
        assert_eq!(ok("RUST_LOG=info cargo build --release"), "Ran a command · cargo build");
        assert_eq!(ok("/usr/bin/python3 script.py"), "Ran a command · python3");
        assert_eq!(ok("git -C a status"), "Ran a command · git");
        assert_eq!(
            shown(&finished("npm run dev", "[killed after 120s timeout]")),
            "Stopped a command after 2 min · dev server"
        );
    }

    #[test]
    fn an_opened_group_names_each_deed() {
        let step = |text: &str| step_title(&finished(text, "[exit 0, 0.1s]"));
        assert_eq!(step("cat > src/retry.rs <<'EOF'\nfn a() {}\nEOF"), "Wrote retry.rs");
        assert_eq!(step("sed -i s/a/b/ a.rs b.rs"), "Changed a.rs, b.rs");
        assert_eq!(step("rg -n x src"), "Searched the code");
        assert_eq!(step("cargo test"), "Ran the tests");
        assert_eq!(step("cargo build --release"), "Ran cargo build");
        assert_eq!(step_title(&finished("open -a Claude", "no\n[exit 1, 0.1s]")), "Ran open");
    }

    #[test]
    fn a_running_command() {
        let running = |text: &str| shown(&Command { text: text.into(), ..Command::default() });
        assert_eq!(running("cargo test"), "Running a command · tests");
        assert_eq!(running("cat > a.rs <<'EOF'\nx\nEOF"), "Writing a file · a.rs");
        assert_eq!(running("rg x"), "Running a command · searching the code");
    }

    #[test]
    fn a_group_counts_files_once() {
        let commands = [
            finished("sed -i s/a/b/ a.rs", "[exit 0, 0.1s]"),
            finished("sed -i s/a/b/ a.rs b.rs", "[exit 0, 0.1s]"),
            finished("cargo test", "[exit 0, 0.1s]"),
            finished("cargo test", "[exit 0, 0.1s]"),
        ];
        let line = group_line(&commands.iter().collect::<Vec<_>>());
        assert_eq!((line.title.as_str(), line.hint.as_str()), ("Ran 4 commands", "changed 2 files, tests"));
    }
}
