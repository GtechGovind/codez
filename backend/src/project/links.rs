//! Links between files, found without a parser: what code imports, and which files a document names.
//!
//! [`links`] reads one file and keeps each link as it is written, such as `crate::llm::client` or
//! `../ui/button`. [`resolve`] turns them into edges between files of the project once all files are known,
//! because a link can only be followed to a file that exists. Links to other packages are dropped.

use std::collections::{BTreeMap, HashMap, HashSet};

/// A link as it is written in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Counted from 1.
    pub line: u32,
    pub kind: Kind,
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Code that imports another file: `use`, `mod`, `import`, `require`.
    Import,
    /// A document that names a file, such as `backend/src/project/mod.rs` in a Markdown file.
    Mention,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Import => "import",
            Kind::Mention => "mention",
        }
    }

    pub fn of(name: &str) -> Option<Self> {
        [Kind::Import, Kind::Mention].into_iter().find(|kind| kind.name() == name)
    }
}

/// A link that leads to a file of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub from: String,
    pub line: u32,
    pub kind: Kind,
    pub to: String,
}

const SCRIPT_ENDINGS: &[&str] = &[".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".vue", ".svelte"];
const DOC_ENDINGS: &[&str] = &[".md", ".markdown", ".txt", ".rst", ".adoc"];
/// Tried in this order for `./x` in a script.
const SCRIPT_TRIES: &[&str] = &[
    "",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".mjs",
    ".cjs",
    ".vue",
    ".svelte",
    "/index.ts",
    "/index.tsx",
    "/index.js",
];

/// The links written in one file.
pub fn links(path: &str, text: &str) -> Vec<Link> {
    let ends = |endings: &[&str]| endings.iter().any(|end| path.ends_with(end));
    let finder: fn(&str) -> Vec<String> = if path.ends_with(".rs") {
        rust_imports
    } else if ends(SCRIPT_ENDINGS) {
        script_imports
    } else if path.ends_with(".py") {
        python_imports
    } else if ends(DOC_ENDINGS) {
        mentions
    } else {
        return Vec::new();
    };
    let kind = if ends(DOC_ENDINGS) { Kind::Mention } else { Kind::Import };
    let mut found = Vec::new();
    for (at, line) in text.lines().enumerate() {
        for target in finder(line) {
            found.push(Link { line: at as u32 + 1, kind, target });
        }
    }
    found
}

/// `use crate::a::{b, c::d};` gives `crate::a::b` and `crate::a::c::d`. `mod x;` gives `self::x`.
fn rust_imports(line: &str) -> Vec<String> {
    let line = line.trim();
    let rest = line.strip_prefix("pub ").or_else(|| line.strip_prefix("pub(crate) ")).unwrap_or(line);
    if let Some(name) = rest.strip_prefix("mod ").and_then(|rest| rest.strip_suffix(';')) {
        return vec![format!("self::{}", name.trim())];
    }
    let Some(used) = rest.strip_prefix("use ") else { return Vec::new() };
    let used = used.trim_end_matches(';').trim();
    let Some((prefix, inside)) = used.split_once('{') else {
        return vec![without_alias(used).to_owned()];
    };
    // One level of braces: deeper ones keep their first part, which is enough to find the file.
    let inside = inside.trim_end_matches('}');
    let mut found = Vec::new();
    let mut depth = 0;
    let mut part = String::new();
    let mut keep = |part: &mut String| {
        let name = without_alias(part.trim()).trim_end_matches("::").trim();
        if !name.is_empty() && name != "self" {
            found.push(format!("{prefix}{name}"));
        }
        part.clear();
    };
    for character in inside.chars() {
        match character {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => keep(&mut part),
            _ if depth == 0 => part.push(character),
            _ => {}
        }
    }
    // The last part, also when its own braces were cut off with the outer ones.
    keep(&mut part);
    if found.is_empty() {
        found.push(prefix.trim_end_matches("::").to_owned());
    }
    found
}

fn without_alias(name: &str) -> &str {
    name.split(" as ").next().unwrap_or(name).trim()
}

/// The relative paths in `import … from './x'`, `import './x'`, `require('./x')` and `import('./x')`.
fn script_imports(line: &str) -> Vec<String> {
    let trimmed = line.trim_start();
    let is_import = trimmed.starts_with("import ") || trimmed.starts_with("export ");
    let mut found = Vec::new();
    for (at, quote) in line.char_indices().filter(|(_, character)| matches!(character, '\'' | '"' | '`')) {
        let before = line[..at].trim_end();
        let is_link = before.ends_with("from")
            || before.ends_with("require(")
            || before.ends_with("import(")
            || (is_import && before == "import");
        let Some(length) = line[at + 1..].find(quote) else { continue };
        let target = &line[at + 1..at + 1 + length];
        if is_link && target.starts_with('.') {
            found.push(target.to_owned());
        }
    }
    found
}

/// `from a.b import c` gives `a.b`, `from . import x` gives `.x`, `import a.b, c` gives both.
fn python_imports(line: &str) -> Vec<String> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("from ") {
        let Some((module, names)) = rest.split_once(" import ") else { return Vec::new() };
        let module = module.trim();
        if module.chars().all(|character| character == '.') {
            // `from . import x, y`: each name is a module next to this one.
            let names = names.trim_matches(|character| matches!(character, '(' | ')' | ' '));
            return names.split(',').map(|name| format!("{module}{}", without_alias(name))).collect();
        }
        return vec![module.to_owned()];
    }
    let Some(rest) = line.strip_prefix("import ") else { return Vec::new() };
    rest.split(',').map(|name| without_alias(name).to_owned()).filter(|name| !name.is_empty()).collect()
}

/// Words that look like a path to a file: `src/a.rs`, `./run.sh`, `[x](docs/x.md)`, `a/b.rs:12`.
fn mentions(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let breaks = |character: char| character.is_whitespace() || "()[]<>`\"'|,;*".contains(character);
    for word in line.split(breaks) {
        if word.contains("://") {
            continue;
        }
        let word = word.split(['#', '?']).next().unwrap_or(word);
        // `:12` or `:12-20` after the path.
        let word = match word.split_once(':') {
            Some((path, rest))
                if rest.chars().all(|character| character.is_ascii_digit() || character == '-') =>
            {
                path
            }
            _ => word,
        };
        let word = word.trim_end_matches(['.', ':', '!', '?']);
        let name = word.rsplit('/').next().unwrap_or(word);
        let Some((stem, ending)) = name.rsplit_once('.') else { continue };
        let is_file = !stem.is_empty()
            && (1..=8).contains(&ending.len())
            && ending.chars().all(|character| character.is_ascii_alphanumeric());
        // A bare name such as `mod.rs` is too common to say which file is meant.
        if is_file && word.contains('/') && !found.iter().any(|known| known == word) {
            found.push(word.to_owned());
        }
    }
    found
}

/// The edges of all files: each link that leads to another file of the project, once.
pub fn resolve<'a>(files: impl IntoIterator<Item = (&'a str, &'a [Link])> + Clone) -> Vec<Edge> {
    let known: HashSet<&str> = files.clone().into_iter().map(|(path, _)| path).collect();
    // For a mention like `project/mod.rs`: every file, by its name.
    let mut by_name: HashMap<&str, Vec<&str>> = HashMap::new();
    for path in &known {
        by_name.entry(path.rsplit('/').next().unwrap_or(path)).or_default().push(path);
    }
    let mut edges = Vec::new();
    let mut seen: HashSet<(&str, &str, Kind)> = HashSet::new();
    for (from, links) in files {
        for link in links {
            let to = match link.kind {
                Kind::Mention => mentioned(from, &link.target, &known, &by_name),
                Kind::Import if from.ends_with(".rs") => rust_file(from, &link.target, &known),
                Kind::Import if from.ends_with(".py") => python_file(from, &link.target, &known, &by_name),
                Kind::Import => script_file(from, &link.target, &known),
            };
            let Some(to) = to.filter(|to| *to != from) else { continue };
            let to = known.get(to.as_str()).copied().expect("only known files are returned");
            if seen.insert((from, to, link.kind)) {
                edges.push(Edge {
                    from: from.to_owned(),
                    line: link.line,
                    kind: link.kind,
                    to: to.to_owned(),
                });
            }
        }
    }
    edges
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `a/b/../c/./d` -> `a/c/d`. `None` if it leaves the project.
fn normal(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn joined(folder: &str, path: &str) -> Option<String> {
    normal(&if folder.is_empty() { path.to_owned() } else { format!("{folder}/{path}") })
}

fn first_known(tries: impl IntoIterator<Item = String>, known: &HashSet<&str>) -> Option<String> {
    tries.into_iter().find(|path| known.contains(path.as_str()))
}

/// A path relative to the document, to the project, or the end of exactly one path.
fn mentioned(
    from: &str,
    target: &str,
    known: &HashSet<&str>,
    by_name: &HashMap<&str, Vec<&str>>,
) -> Option<String> {
    let tries = [joined(folder_of(from), target), normal(target)];
    if let Some(path) = first_known(tries.into_iter().flatten(), known) {
        return Some(path);
    }
    let end = format!("/{}", target.trim_start_matches("./"));
    let name = target.rsplit('/').next()?;
    let mut matches = by_name.get(name)?.iter().filter(|path| path.ends_with(&end));
    let only = matches.next()?;
    matches.next().is_none().then(|| only.to_string())
}

fn script_file(from: &str, target: &str, known: &HashSet<&str>) -> Option<String> {
    let base = joined(folder_of(from), target)?;
    first_known(SCRIPT_TRIES.iter().map(|end| format!("{base}{end}")), known)
}

/// `.x` and `..x` are next to the file or above it. `a.b` is `a/b.py` or `a/b/__init__.py`, from the
/// project or from any folder in it, if only one matches.
fn python_file(
    from: &str,
    target: &str,
    known: &HashSet<&str>,
    by_name: &HashMap<&str, Vec<&str>>,
) -> Option<String> {
    let dots = target.chars().take_while(|character| *character == '.').count();
    let module = target[dots..].replace('.', "/");
    let tries = |base: &str| {
        let base = base.trim_end_matches('/');
        let path = if module.is_empty() { base.to_owned() } else { format!("{base}/{module}") };
        let path = path.trim_start_matches('/').to_owned();
        [format!("{path}.py"), format!("{path}/__init__.py")]
    };
    if dots > 0 {
        let mut base = folder_of(from).to_owned();
        for _ in 1..dots {
            base = folder_of(&base).to_owned();
        }
        return first_known(tries(&base), known);
    }
    if let Some(path) = first_known(tries(""), known) {
        return Some(path);
    }
    // A package under a source folder, such as `src/app/x.py` for `app.x`.
    for path in tries("") {
        let name = path.rsplit('/').next()?;
        let end = format!("/{path}");
        let matches: Vec<&&str> =
            by_name.get(name).into_iter().flatten().filter(|p| p.ends_with(&end)).collect();
        if let [only] = matches.as_slice() {
            return Some(only.to_string());
        }
    }
    None
}

/// `crate::a::b::C` is `src/a/b.rs` or `src/a/b/mod.rs`, or `src/a.rs` when `b` is an item in it.
/// `self::` and `super::` start from the file's own module. Other crates are not followed.
fn rust_file(from: &str, target: &str, known: &HashSet<&str>) -> Option<String> {
    let mut parts = target.split("::").filter(|part| !part.is_empty()).peekable();
    let mut base = match *parts.peek()? {
        "crate" => {
            // The crate's `src` folder: the last one above the file.
            let parts: Vec<&str> = from.split('/').collect();
            let at = parts.iter().rposition(|part| *part == "src")?;
            parts[..=at].join("/")
        }
        "self" | "super" => module_folder(from),
        _ => return None,
    };
    if parts.next()? == "super" {
        base = folder_of(&base).to_owned();
    }
    while parts.peek() == Some(&"super") {
        parts.next();
        base = folder_of(&base).to_owned();
    }
    let rest: Vec<&str> = parts.collect();
    for length in (1..=rest.len()).rev() {
        let path = format!("{base}/{}", rest[..length].join("/"));
        if let Some(found) = first_known([format!("{path}.rs"), format!("{path}/mod.rs")], known) {
            return Some(found);
        }
    }
    // The module itself: `crate` is `lib.rs` or `main.rs`, `super` is the parent's file.
    let own =
        [format!("{base}/lib.rs"), format!("{base}/main.rs"), format!("{base}.rs"), format!("{base}/mod.rs")];
    first_known(own, known)
}

/// Where the children of a Rust file's module are: `a/mod.rs`, `a/lib.rs` -> `a`, `a/b.rs` -> `a/b`.
fn module_folder(path: &str) -> String {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    match name {
        "mod.rs" | "lib.rs" | "main.rs" => folder.to_owned(),
        _ => joined(folder, name.trim_end_matches(".rs")).unwrap_or_default(),
    }
}

/// The edges of each file, both ways, for search: `(other file, line in the file the edge starts from,
/// kind, whether it goes out)`.
pub fn neighbours(edges: &[Edge]) -> BTreeMap<&str, Vec<(&str, u32, Kind, bool)>> {
    let mut around: BTreeMap<&str, Vec<(&str, u32, Kind, bool)>> = BTreeMap::new();
    for edge in edges {
        around.entry(&edge.from).or_default().push((&edge.to, edge.line, edge.kind, true));
        around.entry(&edge.to).or_default().push((&edge.from, edge.line, edge.kind, false));
    }
    around
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(path: &str, text: &str) -> Vec<String> {
        links(path, text).into_iter().map(|link| link.target).collect()
    }

    fn edges(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let found: Vec<(&str, Vec<Link>)> =
            files.iter().map(|(path, text)| (*path, links(path, text))).collect();
        resolve(found.iter().map(|(path, links)| (*path, links.as_slice())))
            .into_iter()
            .map(|edge| (edge.from, edge.to))
            .collect()
    }

    #[test]
    fn finds_imports_in_rust() {
        let text = "use std::fs;\nuse crate::{files::write, project::{Index, store::Store}};\npub mod store;\nuse super::x as y;\n";
        assert_eq!(
            targets("src/a.rs", text),
            ["std::fs", "crate::files::write", "crate::project", "self::store", "super::x"]
        );
    }

    #[test]
    fn finds_imports_in_scripts_and_python() {
        let script = "import { a } from './a';\nimport './b.css';\nconst c = require(\"../c\");\nimport x from 'react';\n";
        assert_eq!(targets("web/x.ts", script), ["./a", "./b.css", "../c"]);
        let python = "from app.models import User\nfrom . import util, db\nimport os, app.views as v\n";
        assert_eq!(targets("app/x.py", python), ["app.models", ".util", ".db", "os", "app.views"]);
    }

    #[test]
    fn finds_paths_named_in_documents() {
        let text =
            "See `backend/src/project/mod.rs:12` and [x](./docs/a.md#top). Not https://x.io/a.md or mod.rs.";
        assert_eq!(targets("README.md", text), ["backend/src/project/mod.rs", "./docs/a.md"]);
    }

    #[test]
    fn rust_paths_lead_to_their_files() {
        let found = edges(&[
            ("b/src/lib.rs", "pub mod project;\n"),
            ("b/src/project/mod.rs", "mod store;\nuse crate::files::write;\n"),
            ("b/src/project/store.rs", "use super::Index;\nuse crate::project::store::Store;\n"),
            ("b/src/files.rs", "use std::fs;\n"),
        ]);
        let pairs: Vec<(&str, &str)> = found.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(
            pairs,
            [
                ("b/src/lib.rs", "b/src/project/mod.rs"),
                ("b/src/project/mod.rs", "b/src/project/store.rs"),
                ("b/src/project/mod.rs", "b/src/files.rs"),
                ("b/src/project/store.rs", "b/src/project/mod.rs"),
            ]
        );
    }

    #[test]
    fn scripts_python_and_documents_lead_to_their_files() {
        let found = edges(&[
            ("web/app.tsx", "import { B } from './ui/button';\n"),
            ("web/ui/button/index.tsx", "export const B = 1;\n"),
            ("src/app/views.py", "from .models import User\nfrom app.models import Other\n"),
            ("src/app/models.py", "class User: pass\n"),
            ("docs/guide.md", "Start in `ui/button/index.tsx`, then read ../web/app.tsx.\n"),
        ]);
        assert_eq!(
            found,
            [
                ("web/app.tsx".into(), "web/ui/button/index.tsx".into()),
                ("src/app/views.py".into(), "src/app/models.py".into()),
                ("docs/guide.md".into(), "web/ui/button/index.tsx".into()),
                ("docs/guide.md".into(), "web/app.tsx".into()),
            ]
        );
    }

    #[test]
    fn a_name_that_fits_many_files_leads_nowhere() {
        let found = edges(&[("a/x/mod.rs", ""), ("b/x/mod.rs", ""), ("README.md", "See x/mod.rs.\n")]);
        assert!(found.is_empty(), "{found:?}");
    }
}
