//! Cuts a file into chunks, one for each symbol (function, type, section…), with no AI and no parser.
//!
//! A few rules for each kind of line find about nine in ten useful symbols in most languages. A real
//! parser such as tree-sitter could replace [`chunks`] later without changing anything else.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// Files without symbols are cut into windows of this many lines.
const WINDOW: usize = 60;
const SIGNATURE_LIMIT: usize = 120;

/// A part of a file that search can find.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chunk {
    /// First and last line, counted from 1.
    pub start: u32,
    pub end: u32,
    /// `fn`, `type`, `impl`, `mod`, `const`, `macro`, `section`, `head` or `text`.
    pub kind: String,
    pub name: String,
    /// Its first line, such as `pub async fn send(`.
    pub signature: String,
    /// The first line of the comment above it.
    pub doc: String,
    /// Each identifier in the chunk, and how often it appears. The search terms are made from these.
    pub idents: BTreeMap<String, u32>,
    #[serde(skip)]
    pub terms: HashMap<String, u32>,
    #[serde(skip)]
    pub name_terms: Vec<String>,
    /// The terms of [`Chunk::doc`]: they say what the code does.
    #[serde(skip)]
    pub doc_terms: Vec<String>,
    #[serde(skip)]
    pub length: u32,
}

impl Chunk {
    pub fn is_symbol(&self) -> bool {
        !matches!(self.kind.as_str(), "head" | "text" | "section")
    }

    /// Fills the fields that are not stored, after reading or making the chunk.
    pub fn fill_terms(&mut self) {
        self.terms.clear();
        for (ident, count) in &self.idents {
            for term in split(ident) {
                *self.terms.entry(term).or_default() += count;
            }
        }
        self.name_terms = split(&self.name);
        self.doc_terms = split(&self.doc);
        self.length = self.terms.values().sum();
    }
}

/// The chunks of a file. `path` is only used for its name and extension.
pub fn chunks(path: &str, text: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = text.lines().collect();
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let is_markdown = path.ends_with(".md") || path.ends_with(".markdown");
    let symbols = if is_markdown {
        sections(&lines)
    } else {
        lines
            .iter()
            .enumerate()
            .filter_map(|(at, line)| symbol(line).map(|(kind, name)| (at, kind, name)))
            .collect()
    };

    let mut chunks = Vec::new();
    if symbols.is_empty() {
        for start in (0..lines.len()).step_by(WINDOW) {
            let end = (start + WINDOW).min(lines.len());
            let chunk = make(&lines, start, end, "text", file_name, "");
            chunks.push(Chunk { signature: first_line(&lines[start..end]), ..chunk });
        }
        return chunks;
    }
    // A chunk starts at the comment and attributes above its symbol.
    // In Markdown, `#` starts a heading, not a comment.
    let begins: Vec<usize> =
        symbols.iter().map(|(at, _, _)| if is_markdown { *at } else { comment_start(&lines, *at) }).collect();
    if lines[..begins[0]].iter().any(|line| !line.trim().is_empty()) {
        let head = make(&lines, 0, begins[0], "head", file_name, "");
        chunks.push(Chunk { signature: first_line(&lines[..begins[0]]), ..head });
    }
    for (index, (at, kind, name)) in symbols.iter().enumerate() {
        let end = begins.get(index + 1).copied().unwrap_or(lines.len()).max(at + 1);
        let chunk = make(&lines, begins[index], end, kind, name, &doc_above(&lines, *at));
        chunks.push(Chunk {
            signature: cut(lines[*at].trim().trim_end_matches('{').trim_end(), SIGNATURE_LIMIT),
            ..chunk
        });
    }
    chunks
}

fn first_line(lines: &[&str]) -> String {
    cut(lines.iter().map(|line| line.trim()).find(|line| !line.is_empty()).unwrap_or(""), SIGNATURE_LIMIT)
}

/// The first line of the comment and attributes right above `at`, or `at`.
fn comment_start(lines: &[&str], at: usize) -> usize {
    let mut start = at;
    while start > 0 {
        let line = lines[start - 1].trim();
        let is_comment = ["//", "#", "/*", "*", "--", "@"].iter().any(|marker| line.starts_with(marker));
        if !is_comment {
            break;
        }
        start -= 1;
    }
    start
}

fn make(lines: &[&str], start: usize, end: usize, kind: &str, name: &str, doc: &str) -> Chunk {
    let mut idents = BTreeMap::new();
    for line in &lines[start..end] {
        for ident in identifiers(line) {
            *idents.entry(ident.to_owned()).or_default() += 1;
        }
    }
    let mut chunk = Chunk {
        start: start as u32 + 1,
        end: end.max(start + 1) as u32,
        kind: kind.into(),
        name: name.into(),
        signature: String::new(),
        doc: cut(doc, SIGNATURE_LIMIT),
        idents,
        terms: HashMap::new(),
        name_terms: Vec::new(),
        doc_terms: Vec::new(),
        length: 0,
    };
    chunk.fill_terms();
    chunk
}

/// Markdown headings, outside of code blocks.
fn sections(lines: &[&str]) -> Vec<(usize, &'static str, String)> {
    let mut in_code = false;
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        } else if !in_code && line.starts_with('#') {
            let name = line.trim_start_matches('#').trim();
            if !name.is_empty() {
                found.push((at, "section", name.to_owned()));
            }
        }
    }
    found
}

const MODIFIERS: &[&str] = &[
    "pub",
    "export",
    "default",
    "async",
    "static",
    "public",
    "private",
    "protected",
    "internal",
    "unsafe",
    "abstract",
    "final",
    "override",
    "extern",
    "inline",
    "virtual",
    "open",
    "sealed",
    "data",
    "suspend",
    "declare",
];

/// The kind and name of the symbol that this line starts, if it starts one.
pub fn symbol(line: &str) -> Option<(&'static str, String)> {
    let trimmed = line.trim();
    if ["//", "#", "*", "/*", "--", "@", "\"", "'"].iter().any(|start| trimmed.starts_with(start)) {
        return None;
    }
    let mut rest = trimmed;
    let keyword = loop {
        let word = rest.split_whitespace().next()?;
        if word.starts_with("impl<") {
            rest = &rest["impl".len()..];
            break "impl";
        }
        rest = rest[word.len()..].trim_start();
        if word.starts_with("pub(") && !word.ends_with(')') {
            // `pub(in crate::x)`: up to the closing parenthesis.
            rest = rest[rest.find(')')? + 1..].trim_start();
        } else if !(MODIFIERS.contains(&word) || word.starts_with("pub(") || word.starts_with('"')) {
            // `"C"` is the ABI of `extern "C" fn`.
            break word;
        }
    };
    let kind = match keyword {
        "fn" | "func" | "fun" | "function" | "def" => "fn",
        "struct" | "class" | "interface" | "trait" | "enum" | "record" | "protocol" | "union" | "type"
        | "object" => "type",
        "impl" => return Some(("impl", impl_name(rest)?)),
        "mod" | "module" | "namespace" => "mod",
        "macro_rules!" => "macro",
        "const" | "let" | "var" => return constant(rest),
        _ => return None,
    };
    // Go methods: func (r *Reader) Read(
    let rest =
        if kind == "fn" && rest.starts_with('(') { rest[rest.find(')')? + 1..].trim_start() } else { rest };
    let name = leading_identifier(rest)?;
    // Ruby methods need no parentheses: `def to_s`.
    if kind == "fn" && keyword != "def" && !trimmed.contains('(') {
        return None;
    }
    Some((kind, name.to_owned()))
}

/// `const fn x(`, `const X: u32`, `const x = () =>` or `const x = function`.
fn constant(rest: &str) -> Option<(&'static str, String)> {
    if let Some(after) = rest.strip_prefix("fn ") {
        return Some(("fn", leading_identifier(after.trim_start())?.to_owned()));
    }
    let name = leading_identifier(rest)?;
    let after = rest[name.len()..].trim_start();
    if after.starts_with('=') && is_function_value(after[1..].trim_start()) {
        Some(("fn", name.to_owned()))
    } else if after.starts_with(':')
        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        Some(("const", name.to_owned()))
    } else {
        None
    }
}

/// `function`, `(a, b) =>`, `x =>` or `async (a) =>`, but not `items.map(x => x.name)`.
fn is_function_value(value: &str) -> bool {
    let value = value.strip_prefix("async ").map_or(value, str::trim_start);
    if value.starts_with("function") {
        return true;
    }
    let Some((head, _)) = value.split_once("=>") else { return false };
    let head = head.trim();
    leading_identifier(head) == Some(head)
        || head.starts_with('(') && head.ends_with(')') && !head[1..].contains('(')
}

/// `impl<T> Display for Thing<T> where …` -> `Display for Thing<T>`.
fn impl_name(rest: &str) -> Option<String> {
    let mut rest = rest;
    if rest.starts_with('<') {
        let (mut depth, mut before) = (0, ' ');
        for (at, c) in rest.char_indices() {
            depth += match c {
                '<' => 1,
                '>' if before != '-' => -1, // not the arrow of `Fn() -> u32`
                _ => 0,
            };
            before = c;
            if depth == 0 {
                rest = rest[at + 1..].trim_start();
                break;
            }
        }
    }
    let end = rest.find(['{', ';']).unwrap_or(rest.len());
    let name = rest[..end].split(" where").next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn leading_identifier(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(text.len());
    let name = &text[..end];
    name.chars().next().filter(|c| c.is_alphabetic() || *c == '_' || *c == '$').map(|_| name)
}

/// The first line of the comment just above a symbol, skipping attributes such as `#[derive]`.
fn doc_above(lines: &[&str], start: usize) -> String {
    let mut first = None;
    for line in lines[..start].iter().rev() {
        let line = line.trim();
        if line.starts_with("#[") || line.starts_with('@') {
            continue;
        }
        let text = ["///", "//!", "//", "/**", "*/", "*", "#", "--"]
            .iter()
            .find_map(|marker| line.strip_prefix(marker));
        match text {
            Some(text) if !text.trim().is_empty() => first = Some(text.trim()),
            Some(_) => {}
            None => break,
        }
    }
    // Python: a docstring under the line.
    let below = || lines.get(start + 1).map(|line| line.trim()).filter(|line| line.starts_with("\"\"\""));
    first
        .map(str::to_owned)
        .or_else(|| below().map(|line| line.trim_matches('"').trim().to_owned()))
        .unwrap_or_default()
}

pub fn identifiers(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| word.len() >= 2 && word.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_'))
}

/// `runTask`, `run_task` and `RunTask` all give `run` and `task`. `HTTPServer` gives `http` and `server`.
pub fn split(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let chars: Vec<char> = word.chars().collect();
        let mut start = 0;
        for at in 1..chars.len() {
            let (before, here) = (chars[at - 1], chars[at]);
            let next_is_lower = chars.get(at + 1).is_some_and(|c| c.is_lowercase());
            if (before.is_lowercase() && here.is_uppercase())
                || (before.is_uppercase() && here.is_uppercase() && next_is_lower)
                || (before.is_alphabetic() != here.is_alphabetic())
            {
                terms.push(chars[start..at].iter().collect::<String>());
                start = at;
            }
        }
        if start < chars.len() {
            terms.push(chars[start..].iter().collect());
        }
    }
    terms.retain(|term| term.len() >= 2);
    terms.iter_mut().for_each(|term| *term = stem(&term.to_lowercase()));
    terms
}

/// A light stemmer, so that `retries`, `retrying` and `retried` find `retry`. Index and queries use the
/// same rules, so a rough cut is enough.
fn stem(term: &str) -> String {
    // Plurals first, then the verb endings of what is left: `settings` -> `setting` -> `sett`.
    let mut term = term.to_owned();
    if term.len() >= 5 && ["sses", "xes", "ches", "shes"].iter().any(|ending| term.ends_with(ending)) {
        // `classes`, `boxes`, `matches`.
        term.truncate(term.len() - 2);
    } else if term.len() >= 5 && term.ends_with("ies") {
        term.replace_range(term.len() - 3.., "y");
    } else if term.len() >= 4 && term.ends_with('s') && !term.ends_with("ss") {
        term.pop();
    }
    for (ending, instead) in [("ied", "y"), ("ing", ""), ("ed", "")] {
        if term.len() >= ending.len() + 4 && term.ends_with(ending) {
            term.replace_range(term.len() - ending.len().., instead);
            break;
        }
    }
    term
}

fn cut(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_symbols_in_many_languages() {
        let cases = [
            ("pub async fn run_task(", Some(("fn", "run_task"))),
            ("    pub(crate) fn new() -> Self {", Some(("fn", "new"))),
            ("impl<T: Debug> Display for Thing<T> {", Some(("impl", "Display for Thing<T>"))),
            ("const RETRY_WAITS: [u64; 5] = [1, 2];", Some(("const", "RETRY_WAITS"))),
            ("export default async function handler(req) {", Some(("fn", "handler"))),
            ("export const useThing = (a) => {", Some(("fn", "useThing"))),
            ("class Store(Base):", Some(("type", "Store"))),
            ("    def save(self):", Some(("fn", "save"))),
            ("func (r *Reader) Read(p []byte) (int, error) {", Some(("fn", "Read"))),
            ("// fn not_this()", None),
            ("impl<F: Fn() -> u32> Runner for Task<F> {", Some(("impl", "Runner for Task<F>"))),
            ("pub(in crate::x) fn hidden() {", Some(("fn", "hidden"))),
            ("pub unsafe extern \"C\" fn ffi() {", Some(("fn", "ffi"))),
            ("  def to_s", Some(("fn", "to_s"))),
            ("const handler = async (req) => {", Some(("fn", "handler"))),
            ("const names = items.map(i => i.name);", None),
            ("let n = match x { Some(v) => v, None => 0 };", None),
            ("let total = a + b;", None),
            ("return function", None),
        ];
        for (line, expected) in cases {
            let found = symbol(line);
            assert_eq!(found.as_ref().map(|(kind, name)| (*kind, name.as_str())), expected, "{line}");
        }
    }

    #[test]
    fn a_docstring_belongs_to_the_function_above() {
        let text = "class Base:\n    def run(self):\n        \"\"\"Not here.\"\"\"\n    def stop(self):\n        pass\n";
        let chunks = chunks("a.py", text);
        let docs: Vec<_> = chunks.iter().map(|chunk| (chunk.name.as_str(), chunk.doc.as_str())).collect();
        assert_eq!(docs, [("Base", ""), ("run", "Not here."), ("stop", "")]);
    }

    #[test]
    fn splits_identifiers() {
        assert_eq!(
            split("runTask run_task HTTPServer v2api"),
            ["run", "task", "run", "task", "http", "server", "api"]
        );
        assert_eq!(
            split("retries retrying retried retry tools class"),
            ["retry", "retry", "retry", "retry", "tool", "class"]
        );
        assert_eq!(split("settings setting"), split("sett sett"));
        assert_eq!(
            split("classes class boxes box matches match"),
            ["class", "class", "box", "box", "match", "match"]
        );
    }

    #[test]
    fn cuts_a_file_by_symbol_with_docs() {
        let text =
            "use std::fs;\n\n/// Sends it.\n#[inline]\npub fn send() {\n    retry();\n}\n\nfn retry() {}\n";
        let chunks = chunks("src/a.rs", text);
        let names: Vec<_> = chunks
            .iter()
            .map(|chunk| (chunk.kind.as_str(), chunk.name.as_str(), chunk.start, chunk.end))
            .collect();
        assert_eq!(names, [("head", "a.rs", 1, 2), ("fn", "send", 3, 8), ("fn", "retry", 9, 9)]);
        assert_eq!(chunks[1].signature, "pub fn send()");
        assert_eq!(chunks[1].doc, "Sends it.");
        assert_eq!(chunks[1].terms["retry"], 1);
    }
}
