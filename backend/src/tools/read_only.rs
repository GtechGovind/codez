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

/// Options with which a reading program writes or runs something.
fn writes(program: &str, options: &[&str]) -> bool {
    let has = |signs: &[&str]| options.iter().any(|option| signs.iter().any(|sign| option.starts_with(sign)));
    match program {
        // `-i` can stand in a group, such as `-ni`.
        "sed" => options.iter().any(|option| {
            option.starts_with("--in-place")
                || (option.starts_with('-') && !option.starts_with("--") && option.contains('i'))
        }),
        "find" => has(&["-exec", "-ok", "-delete", "-fprint", "-fls"]),
        "sort" => has(&["-o", "--output"]),
        "rg" => has(&["--pre"]),
        "git" => has(&["--output"]) || options.first().is_none_or(|command| !GIT_READERS.contains(command)),
        _ => false,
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
    }
}
