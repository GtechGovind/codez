//! Which tool calls only read. Those can run at the same time; every other call runs alone, in order.
//!
//! A bash command counts as reading only when we are sure: every part of it is a known program that only
//! reads, with no option that writes, and nothing is redirected to a file or started in the background.
//! Anything else, also a command we do not know, counts as writing.

use serde_json::Value;

use crate::domain::ToolCall;

/// Programs that only read, whatever their options, unless [`writes`] says otherwise.
const READERS: &[&str] = &[
    "cat", "cd", "cut", "diff", "du", "echo", "file", "find", "git", "grep", "head", "ls", "nl", "pwd", "rg",
    "sed", "sort", "stat", "tail", "tree", "wc", "which",
];
/// Options of `sed` that take no value and change nothing about what it writes.
const SED_LONG_FLAGS: &[&str] = &[
    "quiet",
    "silent",
    "regexp-extended",
    "separate",
    "unbuffered",
    "null-data",
    "posix",
    "debug",
    "sandbox",
];
/// The same as short options.
const SED_SHORT_FLAGS: &str = "nrEsuz";
/// What `git` may do: it reads only with these.
const GIT_READERS: &[&str] = &["blame", "diff", "grep", "log", "ls-files", "rev-parse", "show", "status"];
/// Signs that a command writes a file, runs another command, or starts something in the background.
const WRITING_SIGNS: &[&str] = &[">", "`", "$(", "<(", "&"];

pub fn is_read_only(call: &ToolCall) -> bool {
    let flag = |key: &str| call.input.get(key).and_then(Value::as_bool).unwrap_or(false);
    match call.tool.as_str() {
        "search" => true,
        "process" => !flag("stop"),
        "bash" if flag("background") => false,
        "bash" => call.input.get("command").and_then(Value::as_str).is_some_and(only_reads),
        _ => false,
    }
}

/// Whether a bash command only reads. Quotes are not understood, so `grep 'a|b'` counts as writing: a
/// wrong "no" only costs a little time.
pub fn only_reads(command: &str) -> bool {
    // Hiding errors writes nothing.
    let command = &command.replace("2>/dev/null", "");
    let parts = command.split(['\n', ';', '|']).flat_map(|part| part.split("&&"));
    let mut parts = parts.map(str::trim).filter(|part| !part.is_empty()).peekable();
    parts.peek().is_some()
        && !command.split("&&").any(|part| WRITING_SIGNS.iter().any(|sign| part.contains(sign)))
        && parts.all(|part| {
            let words: Vec<&str> = part.split_whitespace().collect();
            READERS.contains(&words[0]) && !writes(words[0], &words[1..])
        })
}

/// Build and test commands that may run before the plan is approved: they change only build output.
const BUILDS: &[&[&str]] = &[
    &["cargo", "build"],
    &["cargo", "check"],
    &["cargo", "test"],
    &["cargo", "clippy"],
    &["npm", "test"],
    &["npm", "run", "test"],
    &["pnpm", "test"],
    &["yarn", "test"],
    &["pytest"],
    &["go", "test"],
    &["go", "build"],
    &["make", "test"],
];

/// Whether a command only builds or tests: one of [`BUILDS`] with its options, and no shell operator,
/// redirect, or option that fixes files.
pub fn is_build_or_test(command: &str) -> bool {
    let command = command.trim();
    if command.contains(['\n', ';', '|', '&', '>', '<', '`', '$', '(', ')']) {
        return false;
    }
    let words: Vec<&str> = command.split_whitespace().collect();
    BUILDS.iter().any(|start| words.starts_with(start))
        && !words.iter().any(|word| word.starts_with("--fix") || *word == "--allow-dirty")
}

/// Options with which a reading program writes or runs something.
fn writes(program: &str, options: &[&str]) -> bool {
    let has = |signs: &[&str]| options.iter().any(|option| signs.iter().any(|sign| option.starts_with(sign)));
    // A short option can stand in a group, such as `-ni` for `-n -i`.
    let has_short = |letter: char| {
        options
            .iter()
            .any(|option| option.starts_with('-') && !option.starts_with("--") && option.contains(letter))
    };
    match program {
        "sed" => {
            has(&["--in-place", "--file"])
                || has_short('i')
                || sed_scripts(options)
                    .is_none_or(|scripts| scripts.iter().any(|script| sed_script_writes(script)))
        }
        "find" => has(&["-exec", "-ok", "-delete", "-fprint", "-fls"]),
        "sort" => has(&["--output", "--compress-program"]) || has_short('o'),
        "tree" => has_short('o') || has_short('R'),
        "file" => has(&["--compile"]) || has_short('C'),
        "rg" => has(&["--pre"]),
        "git" => {
            has(&["--output", "--open-files-in-pager"])
                || has_short('O')
                || options.first().is_none_or(|command| !GIT_READERS.contains(command))
        }
        _ => false,
    }
}

/// The scripts of a `sed` command: those given with `-e`, or else its first word that is not an option.
/// `None` if they cannot be told: with `-f`, which reads them from a file, or with an option we do not know,
/// as it might take the next word.
fn sed_scripts(options: &[&str]) -> Option<Vec<String>> {
    let words = join_quoted(options);
    let mut scripts = Vec::new();
    let mut words = words.iter();
    let mut first_word = None;
    while let Some(word) = words.next() {
        if let Some(long) = word.strip_prefix("--") {
            match long.split_once('=') {
                Some(("expression", script)) => scripts.push(script.to_string()),
                Some(("line-length", _)) => {}
                Some(_) => return None,
                None if ["expression", "line-length"].contains(&long) => {
                    let value = words.next()?;
                    if long == "expression" {
                        scripts.push(value.clone());
                    }
                }
                None if SED_LONG_FLAGS.contains(&long) => {}
                None => return None,
            }
        } else if let Some(letters) = word.strip_prefix('-').filter(|letters| !letters.is_empty()) {
            // In a group such as `-nl80` or `-ne p`, `l` and `e` take the rest, or else the next word.
            let Some(at) = letters.find(|letter: char| !SED_SHORT_FLAGS.contains(letter)) else { continue };
            let letter = letters[at..].chars().next()?;
            // By the letter's own length: `-né` must not cut `é` in two.
            let rest = &letters[at + letter.len_utf8()..];
            match letter {
                'e' if rest.is_empty() => scripts.push(words.next()?.clone()),
                'l' if rest.is_empty() => drop(words.next()?),
                'l' if rest.chars().all(|digit| digit.is_ascii_digit()) => {}
                _ => return None, // Such as `-es/a/b/`, `-f script` or an unknown option.
            }
        } else if first_word.is_none() {
            first_word = Some(word.clone());
        }
    }
    if scripts.is_empty() {
        scripts.extend(first_word);
    }
    Some(scripts.iter().map(|script| script.trim_matches(['\'', '"']).to_string()).collect())
}

/// Joins the words of a quoted text that has spaces, such as `'s/a b/c/'`, again.
fn join_quoted(options: &[&str]) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut open = None;
    for word in options {
        match (open, words.last_mut()) {
            (Some(quote), Some(last)) => {
                last.push(' ');
                last.push_str(word);
                if word.ends_with(quote) {
                    open = None;
                }
            }
            _ => {
                let quote = word.chars().next().filter(|first| ['\'', '"'].contains(first));
                open = quote.filter(|&quote| word.len() == 1 || !word[1..].ends_with(quote));
                words.push(word.to_string());
            }
        }
    }
    words
}

/// Whether a `sed` script writes a file or runs a command: the commands `w`, `W` and `e`, or the flags `w`
/// and `e` of `s`. Patterns and replacements are skipped. The text of commands such as `a` is not, so it
/// may count as writing: a wrong "yes" only costs a little time.
fn sed_script_writes(script: &str) -> bool {
    let mut chars = script.chars();
    while let Some(char) = chars.next() {
        match char {
            '/' => skip_pattern(&mut chars, '/'),
            '\\' | 's' | 'y' => {
                let Some(delimiter) = chars.next() else { return false };
                match char {
                    '\\' => skip_pattern(&mut chars, delimiter),
                    's' => {
                        skip_pattern(&mut chars, delimiter);
                        skip_past(&mut chars, delimiter);
                    }
                    _ => {
                        skip_past(&mut chars, delimiter);
                        skip_past(&mut chars, delimiter);
                    }
                }
            }
            // Also the flags of `s`, which come next.
            'w' | 'W' | 'e' => return true,
            _ => {}
        }
    }
    false
}

/// Moves past the next `delimiter` that is not escaped with `\`.
fn skip_past(chars: &mut std::str::Chars, delimiter: char) {
    while let Some(char) = chars.next() {
        if char == '\\' {
            chars.next();
        } else if char == delimiter {
            return;
        }
    }
}

/// Like [`skip_past`] for a pattern, where the delimiter does not count inside `[...]`, as in `/[/]/`.
fn skip_pattern(chars: &mut std::str::Chars, delimiter: char) {
    while let Some(char) = chars.next() {
        match char {
            '\\' => drop(chars.next()),
            '[' => skip_bracket(chars),
            _ if char == delimiter => return,
            _ => {}
        }
    }
}

/// Moves past the end of `[...]`. A `]` first, or after `^`, is part of it, and so is `[:alpha:]`.
fn skip_bracket(chars: &mut std::str::Chars) {
    if chars.clone().next() == Some('^') {
        chars.next();
    }
    if chars.clone().next() == Some(']') {
        chars.next();
    }
    while let Some(char) = chars.next() {
        match char {
            ']' => return,
            '[' if chars.clone().next().is_some_and(|next| [':', '.', '='].contains(&next)) => {
                let close = chars.next().unwrap_or(':');
                while let Some(char) = chars.next() {
                    if char == close && chars.clone().next() == Some(']') {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(tool: &str, input: Value) -> ToolCall {
        ToolCall { id: "1".into(), tool: tool.into(), input, signatures: Vec::new() }
    }

    #[test]
    fn commands_that_only_read() {
        for command in [
            "ls -la src",
            "cat Cargo.toml",
            "sed -n 10,40p src/main.rs",
            "grep -rn Session backend/src | head -20",
            "git status && git diff --stat",
            "cd backend && find . -name '*.rs' | wc -l",
            "git log --oneline -5",
            "find . -name '*.md' 2>/dev/null",
            "sed -n '/fn main/,/^}/p' src/main.rs",
            "sed -n -e 5p -e '/test/=' README.md",
            "sed 's/where/were/g' notes.txt",
            "sed -E 's/(a) (b)/\\2 \\1/' x",
            "sort -u names.txt",
            "tree -L 2 src",
            "git grep -n Session",
            "file -b Cargo.toml",
            "sed -n -l 80 l in.txt",
            "sed --quiet -E '/[w]/p' in.txt",
            "sed -n '/[[:space:]]x/p' in.txt",
            "sed 's/[/]/x/g' in.txt",
        ] {
            assert!(only_reads(command), "{command}");
        }
    }

    #[test]
    fn commands_that_write_or_are_unknown() {
        for command in [
            "",
            "cargo test",
            "echo hi > file.txt",
            "cat a >> b",
            "sed -i s/a/b/ file",
            "sed -ni p file",
            "find . -name '*.tmp' -delete",
            "find . -exec rm {} ;",
            "sort -o out.txt in.txt",
            "git commit -m x",
            "git",
            "git diff --output=patch",
            "ls && rm -rf target",
            "ls; touch x",
            "echo $(rm x)",
            "echo `rm x`",
            "tail -f log &",
            "rg --pre ./run x",
            "FOO=1 ls",
            "sed -n 'w out.txt' in.txt",
            "sed 's/a/b/w out.txt' in.txt",
            "sed 's/a/b/ge' in.txt",
            "sed '1e date' in.txt",
            "sed -n '/x/W out' in.txt",
            "sed -e p -e 'w out' in.txt",
            "sed --expression='w out' in.txt",
            "sed -f script.sed in.txt",
            "tree -o out.txt",
            "tree -ao out.txt",
            "sort --compress-program=./run in.txt",
            "sort -uo out.txt in.txt",
            "git grep -O vim x",
            "git grep --open-files-in-pager=vim x",
            "file -C -m magic",
            "sed -l 80 'w out' in.txt",
            "sed --line-length 80 'w out' in.txt",
            "sed -n '/[/]/w out' in",
            "sed 's/[/]/[/w out' in",
            "sed -s 'w out' in",
            "sed --unknown x 'w out' in",
            "tree -R -H . -L 1",
            "sed -né p in.txt",
        ] {
            assert!(!only_reads(command), "{command}");
        }
    }

    #[test]
    fn tools_that_only_read() {
        assert!(is_read_only(&call("search", json!({ "queries": ["x"] }))));
        assert!(is_read_only(&call("process", json!({ "id": 1 }))));
        assert!(is_read_only(&call("bash", json!({ "command": "ls" }))));
        assert!(!is_read_only(&call("process", json!({ "id": 1, "stop": true }))));
        assert!(!is_read_only(&call("bash", json!({ "command": "ls", "background": true }))));
        assert!(!is_read_only(&call("remember", json!({ "folder": "a", "summary": "b" }))));
        assert!(!is_read_only(&call("bash", json!({ "invalid": "cut off" }))));
        assert!(!is_read_only(&call("unknown", json!({}))));
        assert!(!is_read_only(&call("ask", json!({ "question": "x" }))));
        assert!(!is_read_only(&call("plan", json!({ "action": "show" }))));
    }

    #[test]
    fn builds_and_tests_without_operators() {
        for command in
            ["cargo test -p a", "cargo clippy --all-targets", "npm run test", "pytest -x", "go build ./..."]
        {
            assert!(is_build_or_test(command), "{command}");
        }
        for command in [
            "cargo test > out",
            "cargo build && rm x",
            "cargo clippy --fix",
            "npm install",
            "make",
            "cargo run",
        ] {
            assert!(!is_build_or_test(command), "{command}");
        }
    }
}
