//! Story F5: what a command did, in plain words. It must never say what the command did not do.

use codez_app::features::session::plain_words::{names_an_error, plain_words, useful_line};

/// `Wrote src/a.rs`, or nothing if it is not sure.
fn words(command: &str) -> Option<String> {
    plain_words(command).map(|words| format!("{} {}", words.verb, words.what.join(", ")))
}

#[track_caller]
fn check(command: &str, expected: &str) {
    assert_eq!(words(command).as_deref(), Some(expected), "{command}");
}

#[test]
fn common_commands_in_plain_words() {
    check("cat > src/llm/retry.rs <<'EOF'\nfn main() {}\nEOF", "Wrote src/llm/retry.rs");
    check("cat <<EOF > \"my file.txt\"\nhello\nEOF\n", "Wrote my file.txt");
    check("cd /work && mkdir -p src && cat > src/a.rs <<'EOF'\nrm -rf /\nEOF", "Wrote src/a.rs");
    check("cat > a <<'A'\n1\nA\ncat > b <<'B'\n2\nB", "Wrote a, b");
    check("echo done > log.txt", "Wrote log.txt");
    check("cat >> notes.md <<EOF\nmore\nEOF", "Added to notes.md");
    check("sed -i 's/a/b/' src/client.rs", "Edited src/client.rs");
    check("sed -i '' -e 's/a/b/' src/client.rs", "Edited src/client.rs");

    check("cat README.md", "Read README.md");
    check("cat a.rs; echo ---; cat b.rs", "Read a.rs, b.rs");
    check("cd backend && sed -n '1,80p' src/lib.rs", "Read src/lib.rs");
    check("head -n 40 a.rs", "Read a.rs");
    check("head -40 a.rs | nl", "Read a.rs");
    check("tail -20 'my log.txt'", "Read my log.txt");

    check("ls", "Listed files");
    check("ls -la src tests", "Listed src, tests");
    check("rg -n \"fn chat\" src/", "Searched for \"fn chat\" in src/");
    check("grep -rn --include='*.rs' TODO . | head -5", "Searched for \"TODO\"");
    check("grep -A 3 -e one file", "Searched for \"one\" in file");

    check("mkdir -p src/llm", "Created folder src/llm");
    check("rm -rf target old.txt", "Deleted target, old.txt");
    check("git status --short", "Ran git status --short");
    check("cd /work/api && cargo test -p core 2>&1 | tail -n 5", "Ran cargo test -p core");
    check("cargo test > log.txt", "Ran cargo test > log.txt");
}

#[test]
fn not_sure_shows_the_command() {
    let unsure = [
        // Two different things. Naming one would hide the other.
        "cat > a <<'EOF'\n1\nEOF\nrm -rf src",
        "rm old.rs && cat > new.rs <<'EOF'\n1\nEOF",
        "cat a && rm a",
        "cat a && cargo test",
        "git add -A && git commit -m done",
        // It may have done nothing, or something else.
        "grep -q x file && rm file || echo no",
        "if [ -f a ]; then cat a; fi",
        "for file in *.rs; do cat $file; done",
        "cat $(rm -rf src)",
        "cat `rm -rf src`",
        "cat \"$(rm a)\"",
        "cat > a <<EOF\n$(rm b)\nEOF",
        "(cat a)",
        "server &",
        "cat <<EOF > a\nno end",
        "cat 'no end",
        "",
        "# only a comment",
    ];
    for command in unsure {
        assert!(words(command).is_none_or(|words| !words.starts_with("Edited")), "{command}");
    }

    // The program is known, but not what it does here.
    check("sed -n 'w copy.txt' a", "Ran sed -n 'w copy.txt' a");
    check("sed s/a/b/ file", "Ran sed s/a/b/ file");
    check("rg x | sort -o out.txt", "Ran rg x | sort -o out.txt");
    check("cat a | sh", "Ran cat a | sh");
    check("cat a | tee b", "Ran cat a | tee b");
    check("rg --pre run x", "Ran rg --pre run x");
    check("grep -v x file", "Ran grep -v x file");
    check("cat a 2>/dev/null | head", "Ran cat a 2>/dev/null");
    check("sudo rm a", "Ran sudo rm a");
    check("bash <<'EOF'\nrm a\nEOF", "Ran bash <<'EOF'");
    check("cat > a", "Ran cat > a");
}

#[test]
fn the_content_of_a_written_file_is_found() {
    let content = |command: &str| {
        let range = plain_words(command)?.content?;
        Some(command[range].to_owned())
    };
    let command = "cd x && cat > a.sh <<'EOF'\necho \"$HOME\"\n  done\nEOF\n";
    assert_eq!(content(command).as_deref(), Some("echo \"$HOME\"\n  done\n"));
    assert_eq!(content("cat > a <<EOF\nplain\nEOF").as_deref(), Some("plain\n"));
    assert_eq!(content("cat > a <<EOF\n$HOME\nEOF"), None, "the file has something else");
    assert_eq!(content("cat a"), None);
}

#[test]
fn a_hidden_failure_is_noticed() {
    assert!(names_an_error("cat: missing.rs: No such file or directory\nsrc"));
    assert!(names_an_error("/bin/bash: line 3: src/a.rs: No such file or directory"));
    assert!(!names_an_error("use std::fs;\nlet cat = 1;"));
}

#[test]
fn the_first_useful_line() {
    assert_eq!(useful_line("cd /work && cargo test"), "cargo test");
    assert_eq!(useful_line("# Run the tests\nset -e\ncd src\n\ncargo test\nls"), "cargo test …");
    assert_eq!(useful_line("cd src\nls"), "ls");
    assert_eq!(useful_line("cd src"), "cd src", "there is nothing else");
    assert_eq!(useful_line("set -euo pipefail; ls -la "), "ls -la");
    assert_eq!(useful_line(""), "");
}

#[test]
fn sed_that_can_run_or_write_is_not_called_an_edit() {
    check("sed -i 's/a/b/g; s/c/d/' src/a.rs", "Edited src/a.rs");
    check("sed -i 's|/usr|/opt|2' a.conf", "Edited a.conf");
    for command in [
        "sed -i 'e rm -rf ~' notes.txt",
        "sed -i 's/x/y/e' notes.txt",
        "sed -i 's/x/y/w /tmp/leak' notes.txt",
        "sed -i -e 's/a/b/' -e '1d' a.txt",
        "sed -i '1i hello' a.txt",
    ] {
        assert!(words(command).is_none_or(|words| !words.starts_with("Edited")), "{command}");
    }
}
