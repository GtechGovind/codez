//! Says in plain words what a command did: `cat > retry.rs <<'EOF' ...` becomes `Wrote retry.rs`.
//!
//! It knows only the common shapes. If it is not sure, it says nothing, and the command itself is shown.
//! It must never say something the command did not do, or leave out that it deleted or changed something.

use std::ops::Range;

use super::shell::{self, RedirectKind, Step};

#[derive(Debug, Clone, PartialEq)]
pub struct PlainWords {
    /// `Wrote`, `Read`, `Ran` ...
    pub verb: &'static str,
    /// `src/llm/retry.rs`. More than one, if the same was done with each of them.
    pub what: Vec<String>,
    /// Where the content of the written file stands in the command.
    pub content: Option<Range<usize>>,
    /// The folder of a `cd folder &&` before it. The names in `what` are in that folder.
    pub folder: Option<String>,
}

/// What one step, or several joined by pipes, did.
struct Deed {
    verb: &'static str,
    what: Vec<String>,
    content: Option<Range<usize>>,
}

pub const WROTE: &str = "Wrote";
pub const ADDED: &str = "Added to";
pub const EDITED: &str = "Edited";
pub const READ: &str = "Read";
pub const LISTED: &str = "Listed";
pub const SEARCHED: &str = "Searched for";
pub const CREATED: &str = "Created folder";
pub const DELETED: &str = "Deleted";
const RAN: &str = "Ran";

/// Words that start a block or a definition. What follows may run never, or many times.
const SHELL_WORDS: [&str; 25] = [
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "select",
    "function", "{", "}", "[[", "!", "eval", "exec", "source", ".", "trap", "alias", "exit",
];

/// `None` if it is not sure.
pub fn plain_words(command: &str) -> Option<PlainWords> {
    let (folder, mut deeds) = deeds_of(command)?;
    // A folder made for a new file is not worth a word.
    if deeds.iter().any(|deed| deed.verb == WROTE) {
        deeds.retain(|deed| deed.verb != CREATED);
    }

    let verb = deeds.first()?.verb;
    let is_one_thing = deeds.iter().all(|deed| deed.verb == verb) && (verb != RAN || deeds.len() == 1);
    let content = if deeds.len() == 1 { deeds[0].content.take() } else { None };
    let mut what: Vec<String> = Vec::new();
    for thing in deeds.into_iter().flat_map(|deed| deed.what) {
        if !what.contains(&thing) {
            what.push(thing);
        }
    }
    is_one_thing.then_some(PlainWords { verb, what, content, folder })
}

/// The files that a command wrote or changed, also if it did more: `cat > a.py <<'EOF' ...` and then the tests.
/// In the order of the command, up to a later `cd`, which is not followed. Empty if it is not sure.
pub fn written_in(command: &str) -> Vec<PlainWords> {
    let (folder, deeds) = deeds_of(command).unwrap_or_default();
    let is_file = |deed: &Deed| [WROTE, ADDED, EDITED].contains(&deed.verb);
    let words = |Deed { verb, what, content }| PlainWords { verb, what, content, folder: folder.clone() };
    let changes_folder =
        |deed: &Deed| deed.verb == RAN && deed.what.iter().any(|what| what.starts_with("cd "));
    deeds.into_iter().take_while(|deed| !changes_folder(deed)).filter(is_file).map(words).collect()
}

/// Like [`written_in`], for a command that failed: only what stands before its first other step, which is what
/// failed. Empty if it did nothing else.
pub fn written_first(command: &str) -> Vec<PlainWords> {
    let (folder, deeds) = deeds_of(command).unwrap_or_default();
    let is_file = |deed: &Deed| [WROTE, ADDED, EDITED, CREATED].contains(&deed.verb);
    if deeds.iter().all(is_file) {
        return Vec::new();
    }
    let written = deeds.into_iter().take_while(is_file).filter(|deed| deed.verb != CREATED);
    written
        .map(|Deed { verb, what, content }| PlainWords { verb, what, content, folder: folder.clone() })
        .collect()
}

/// The folder of a `cd folder &&` at the start, and what each line of the command did. `None` if it is not
/// sure.
fn deeds_of(command: &str) -> Option<(Option<String>, Vec<Deed>)> {
    let steps = shell::steps(command)?;
    if steps.iter().any(|step| step.words.first().is_none_or(|word| SHELL_WORDS.contains(&word.as_str()))) {
        return None;
    }
    let mut lines: Vec<&[Step]> = steps.chunk_by(|_, next| next.is_piped).collect();
    let mut folder = None;
    if lines.len() > 1 && is_change_of_folder(lines[0]) {
        folder = Some(lines.remove(0)[0].words[1].clone());
    }
    lines.retain(|line| !does_nothing(line));
    let deeds = lines.into_iter().map(|line| deed_of(line, command)).collect::<Option<Vec<_>>>()?;
    Some((folder, deeds))
}

/// A program can fail although the whole command went well, as in `cat missing; ls`. Then it says so.
pub fn names_an_error(output: &str) -> bool {
    const PROGRAMS: [&str; 14] =
        ["bash", "cat", "head", "tail", "sed", "ls", "grep", "rg", "git", "mkdir", "rm", "tee", "nl", "cd"];
    output.lines().any(|line| {
        // Also `/bin/bash: line 1: ...`.
        let program = line.split_once(':').map_or("", |(program, _)| program);
        PROGRAMS.contains(&program.rsplit('/').next().unwrap_or(program))
    })
}

/// The first line that says what a command is about, without comments and `cd folder &&`.
pub fn useful_line(command: &str) -> String {
    let command = command.trim();
    let mut rest = command;
    while let Some(next) = without_preparation(rest) {
        rest = next.trim_start();
    }
    let mut lines = if rest.is_empty() { command.lines() } else { rest.lines() };
    let line = lines.next().unwrap_or_default().trim_end();
    if lines.next().is_some() { format!("{line} …") } else { line.into() }
}

/// What follows a first line that only prepares something. `None` if it does more.
fn without_preparation(command: &str) -> Option<&str> {
    let (line, after) = command.split_once('\n').unwrap_or((command, ""));
    if line.starts_with("cd ") || line.starts_with("set -") {
        let ends = [line.find("&&").map(|at| at + 2), line.find(';').map(|at| at + 1)];
        return Some(ends.into_iter().flatten().min().map_or(after, |end| &command[end..]));
    }
    line.starts_with('#').then_some(after)
}

fn is_change_of_folder(line: &[Step]) -> bool {
    matches!(line, [step] if step.redirects.is_empty() && step.words.len() == 2 && step.words[0] == "cd")
}

/// `echo ---` between two files, or `set -e`.
fn does_nothing(line: &[Step]) -> bool {
    let [step] = line else { return false };
    let is_quiet = match step.words[0].as_str() {
        "echo" | "printf" | "true" | "pwd" => true,
        "set" => step.words[1..].iter().all(|word| word.starts_with('-') || word == "pipefail"),
        _ => false,
    };
    is_quiet && step.redirects.is_empty()
}

fn deed_of(line: &[Step], command: &str) -> Option<Deed> {
    let (first, rest) = line.split_first()?;
    let only_filters = rest.iter().all(is_filter);
    if only_filters && let Some(deed) = known_deed(first, !rest.is_empty()) {
        return Some(deed);
    }
    let end = if only_filters { first.source.end } else { line.last()?.source.end };
    let source = command.get(first.source.start..end)?;
    Some(Deed { verb: RAN, what: vec![useful_line(source)], content: None })
}

/// Only shortens or sorts what comes in.
fn is_filter(step: &Step) -> bool {
    let options = &step.words[1..];
    let is_number = |word: &String| word.bytes().all(|byte| byte.is_ascii_digit());
    let has_no_files = options.iter().all(|word| word.starts_with('-') || is_number(word));
    let is_known = match step.words[0].as_str() {
        "head" | "tail" | "wc" | "nl" | "uniq" => true,
        // `sort -o file` writes a file.
        "sort" => options.iter().all(|word| !word.contains('o')),
        _ => false,
    };
    is_known && has_no_files && step.redirects.is_empty() && step.here_document.is_none()
}

fn known_deed(step: &Step, is_piped_on: bool) -> Option<Deed> {
    let (program, arguments) = step.words.split_first()?;
    if let [redirect] = &step.redirects[..] {
        return if is_piped_on {
            None
        } else {
            written(program, arguments, step, redirect.kind, &redirect.file)
        };
    }
    if !step.redirects.is_empty() || step.here_document.is_some() || step.hides_errors {
        return None;
    }
    let (verb, what) = match program.as_str() {
        "cat" => (READ, operands(arguments, "AbeEnstTuv", "")?),
        "nl" => (READ, operands(arguments, "", "bwnsv")?),
        "head" | "tail" => (READ, operands(&without_line_count(arguments), "qv", "nc")?),
        "sed" => return sed(arguments),
        "ls" => {
            let folders = operands(arguments, "1aAlhRrtSFdGpi", "")?;
            (LISTED, if folders.is_empty() { vec!["files".into()] } else { folders })
        }
        "grep" => (SEARCHED, search(arguments, "niIrRlcwxEFPhHoqsa", "ABCme")?),
        "rg" => (SEARCHED, search(arguments, "niIlcwxFPohHqsSuUN", "ABCmegtTM")?),
        "mkdir" => (CREATED, operands(arguments, "pv", "")?),
        "rm" => (DELETED, operands(arguments, "rRfvd", "")?),
        _ => return None,
    };
    (!what.is_empty()).then_some(Deed { verb, what, content: None })
}

/// `cat > file <<EOF`, `echo text > file`, `cat a > b`.
fn written(program: &str, arguments: &[String], step: &Step, kind: RedirectKind, file: &str) -> Option<Deed> {
    let verb = match kind {
        RedirectKind::Write => WROTE,
        RedirectKind::Append => ADDED,
        RedirectKind::Read | RedirectKind::Errors => return None,
    };
    let content = match (program, &step.here_document) {
        ("cat", Some(document)) if arguments.is_empty() => {
            document.is_literal.then(|| document.lines.clone())
        }
        ("cat", None) if !arguments.is_empty() => None,
        ("echo" | "printf", None) => None,
        _ => return None,
    };
    Some(Deed { verb, what: vec![file.into()], content })
}

/// `sed -n 1,80p file` reads, `sed -i s/a/b/ file` edits.
fn sed(arguments: &[String]) -> Option<Deed> {
    let reads = arguments.first().is_some_and(|word| word == "-n");
    if reads {
        let [script, files @ ..] = &arguments[1..] else { return None };
        // Another letter than `p` could write a file.
        let only_prints = script.ends_with('p')
            && script
                .trim_end_matches('p')
                .bytes()
                .all(|byte| byte.is_ascii_digit() || b",$;p ".contains(&byte));
        let what = operands(files, "", "")?;
        return (only_prints && !what.is_empty()).then_some(Deed { verb: READ, what, content: None });
    }
    let (mut is_in_place, mut has_script) = (false, false);
    let mut files = Vec::new();
    let mut words = arguments.iter().peekable();
    while let Some(word) = words.next() {
        match word.as_str() {
            "-i" | "--in-place" => {
                is_in_place = true;
                // On a Mac, the ending of the backup file follows: `-i ''`.
                words.next_if(|word| word.is_empty());
            }
            "-E" | "-r" => {}
            "-e" => {
                if !is_plain_substitution(words.next()?) {
                    return None;
                }
                has_script = true;
            }
            _ if word.starts_with("-i.") => is_in_place = true,
            _ if word.starts_with('-') => return None,
            _ if !has_script => {
                if !is_plain_substitution(word) {
                    return None;
                }
                has_script = true;
            }
            _ => files.push(word.clone()),
        }
    }
    (is_in_place && !files.is_empty()).then_some(Deed { verb: EDITED, what: files, content: None })
}

/// Only `s/a/b/` scripts, joined by `;`, with no flag but `g`, `i`, `I`, `p` or a number. Other sed
/// commands can run a command (`e`) or write another file (`w`), and then "Changed a file" would hide it.
fn is_plain_substitution(script: &str) -> bool {
    let mut rest = script.trim();
    while !rest.is_empty() {
        let Some(after) = rest.strip_prefix('s') else { return false };
        let Some(delimiter) =
            after.chars().next().filter(|c| !c.is_alphanumeric() && *c != '\\' && *c != '\n')
        else {
            return false;
        };
        // Two parts, each up to a delimiter that no backslash escapes.
        let mut chars = after[delimiter.len_utf8()..].char_indices();
        let mut found = 0;
        let mut end = None;
        while let Some((at, c)) = chars.next() {
            if c == '\\' {
                chars.next();
            } else if c == delimiter {
                found += 1;
                if found == 2 {
                    end = Some(delimiter.len_utf8() + at + c.len_utf8());
                    break;
                }
            }
        }
        let Some(end) = end else { return false };
        let flags_end = after[end..].find(';').map_or(after.len(), |at| end + at);
        let flags = after[end..flags_end].trim();
        if !flags.chars().all(|c| matches!(c, 'g' | 'i' | 'I' | 'p') || c.is_ascii_digit()) {
            return false;
        }
        rest = after[flags_end..].trim_start_matches(';').trim();
    }
    true
}

/// `"fn chat" in src`
fn search(arguments: &[String], flags: &str, with_value: &str) -> Option<Vec<String>> {
    let mut words = arguments.iter();
    let mut pattern: Option<&str> = None;
    let mut places = Vec::new();
    let mut only_operands = false;
    while let Some(word) = words.next() {
        if word == "--" && !only_operands {
            only_operands = true;
        } else if only_operands || !word.starts_with('-') || word == "-" {
            if pattern.is_none() { pattern = Some(word.as_str()) } else { places.push(word.as_str()) }
        } else if let Some(long) = word.strip_prefix("--") {
            let name = long.split_once('=').map_or(long, |(name, _)| name);
            const KNOWN: [&str; 12] = [
                "include",
                "exclude",
                "exclude-dir",
                "color",
                "glob",
                "type",
                "hidden",
                "no-ignore",
                "no-heading",
                "line-number",
                "ignore-case",
                "max-count",
            ];
            let takes_no_value =
                ["hidden", "no-ignore", "no-heading", "line-number", "ignore-case"].contains(&name);
            if !KNOWN.contains(&name) || (!takes_no_value && !long.contains('=')) {
                return None;
            }
        } else {
            match option(word, flags, with_value)? {
                Value::Next('e') | Value::Attached('e', _) if pattern.is_some() => return None,
                Value::Next('e') => pattern = Some(words.next()?.as_str()),
                // `-efoo` searches for `foo`.
                Value::Attached('e', text) => pattern = Some(text),
                Value::Next(_) => drop(words.next()?),
                Value::Attached(..) | Value::None => {}
            }
        }
    }
    let pattern = format!("\"{}\"", pattern?);
    places.retain(|place| *place != ".");
    Some(vec![if places.is_empty() { pattern } else { format!("{pattern} in {}", places.join(", ")) }])
}

/// The files among the arguments. `None` if there is an option it does not know, or `-` for no file.
fn operands(arguments: &[String], flags: &str, with_value: &str) -> Option<Vec<String>> {
    let mut words = arguments.iter();
    let mut files = Vec::new();
    while let Some(word) = words.next() {
        if !word.starts_with('-') {
            files.push(word.clone());
        } else if let Value::Next(_) = option(word, flags, with_value)? {
            words.next()?;
        }
    }
    Some(files)
}

/// The value of an option, see [`option`].
#[derive(Debug, PartialEq)]
enum Value<'a> {
    /// Only flags, as in `-rn`.
    None,
    /// The value of this letter is the next word, as in `-A 3`.
    Next(char),
    /// The value of this letter follows it in the same word, as in `-A3`.
    Attached(char, &'a str),
}

/// Reads `-rn`, `-A 3` or `-A3`. `None` if a letter is not known.
fn option<'a>(word: &'a str, flags: &str, with_value: &str) -> Option<Value<'a>> {
    let mut letters = word.strip_prefix('-').filter(|letters| !letters.is_empty())?.chars();
    while let Some(letter) = letters.next() {
        if with_value.contains(letter) {
            return Some(match letters.as_str() {
                "" => Value::Next(letter),
                rest => Value::Attached(letter, rest),
            });
        }
        if !flags.contains(letter) {
            return None;
        }
    }
    Some(Value::None)
}

/// Leaves out the `-40` of `head -40 file`.
fn without_line_count(arguments: &[String]) -> Vec<String> {
    let is_count = |word: &String| {
        let digits = word.strip_prefix('-').unwrap_or_default();
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    };
    arguments.iter().filter(|word| !is_count(word)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_can_follow_its_option() {
        let words = plain_words("grep -efoo src").unwrap();
        assert_eq!(words.what, ["\"foo\" in src"]);
        assert_eq!(plain_words("rg -n -efoo -e bar src").unwrap().verb, RAN);
        assert_eq!(option("-A3", "n", "A"), Some(Value::Attached('A', "3")));
    }

    #[test]
    fn files_written_among_other_steps_are_known() {
        let names = |command: &str| -> Vec<(&str, String)> {
            let written = written_in(command);
            written
                .into_iter()
                .flat_map(|words| words.what.into_iter().map(move |what| (words.verb, what)))
                .collect()
        };
        let command = "mkdir -p a && cat > a/b.py <<'EOF'\nx = 1\nEOF\nsed -i 's/a/b/' c.py\npython3 -m unittest 2>&1 | tail -8";
        assert_eq!(names(command), [(WROTE, "a/b.py".to_owned()), (EDITED, "c.py".to_owned())]);
        let content = written_in(command)[0].content.clone().unwrap();
        assert_eq!(command[content].trim_end(), "x = 1");
        assert_eq!(written_first(command), written_in(command), "the tests failed, not the writing");
        assert!(written_first("cargo test && echo a > b.rs").is_empty());
        assert!(written_first("echo a > b.rs").is_empty(), "the writing failed");
        assert!(names("cargo test && ls").is_empty());
        assert!(names("cargo test; cd src; echo a > b.rs").is_empty(), "the folder is not known");
    }

    #[test]
    fn the_folder_of_a_cd_is_kept() {
        let words = plain_words("cd frontend && sed -i 's/a/b/' src/main.rs").unwrap();
        assert_eq!((words.verb, words.folder.as_deref()), (EDITED, Some("frontend")));
        assert_eq!(plain_words("sed -i 's/a/b/' src/main.rs").unwrap().folder, None);
    }
}
