//! The project map in the agent's prompt: languages, build files, the agent's notes, and the main
//! functions and types of each folder, within a fixed size. As many folders as fit are listed in full,
//! smallest first, and the others get one line each: `search` finds what is in them.

use std::collections::BTreeMap;

use super::{Index, module_of};

/// About 1,500 tokens.
pub const BUDGET_CHARS: usize = 6000;
const SYMBOLS_PER_FILE: usize = 6;
/// Constants, `mod` lines and `impl` blocks fill the map without saying much.
const LISTED: &[&str] = &["fn", "type", "macro"];
const BUILD_FILES: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "Makefile",
    "CMakeLists.txt",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    "Package.swift",
    "deno.json",
];
const LANGUAGES: &[(&str, &str)] = &[
    ("rs", "Rust"),
    ("py", "Python"),
    ("ts", "TypeScript"),
    ("tsx", "TypeScript"),
    ("js", "JavaScript"),
    ("jsx", "JavaScript"),
    ("go", "Go"),
    ("java", "Java"),
    ("kt", "Kotlin"),
    ("swift", "Swift"),
    ("rb", "Ruby"),
    ("php", "PHP"),
    ("cs", "C#"),
    ("c", "C"),
    ("h", "C"),
    ("cpp", "C++"),
    ("hpp", "C++"),
    ("md", "Markdown"),
    ("sh", "Shell"),
    ("toml", "TOML"),
    ("yml", "YAML"),
    ("yaml", "YAML"),
    ("json", "JSON"),
    ("html", "HTML"),
    ("css", "CSS"),
];

struct Module {
    full: String,
    short: String,
}

pub fn map(index: &Index) -> String {
    let mut text = String::from(
        "Made by Codez from its index when this session started. Files may have changed since: `search` always sees them as they are now.\n",
    );
    let files: Vec<_> = index.files().filter(|(_, lines, _)| *lines > 0).collect();

    let mut languages: BTreeMap<&str, usize> = BTreeMap::new();
    for (path, _, _) in &files {
        let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
        if let Some((_, language)) = LANGUAGES.iter().find(|(known, _)| *known == extension) {
            *languages.entry(language).or_default() += 1;
        }
    }
    let mut languages: Vec<_> = languages.into_iter().collect();
    languages.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let languages: Vec<String> =
        languages.iter().take(6).map(|(name, count)| format!("{name} {count}")).collect();
    text.push_str(&format!("{} files indexed. Languages: {}\n", files.len(), languages.join(", ")));

    let build: Vec<&str> = files
        .iter()
        .map(|(path, _, _)| *path)
        .filter(|path| {
            path.matches('/').count() <= 2
                && BUILD_FILES.iter().any(|name| path.rsplit('/').next() == Some(name))
        })
        .collect();
    if !build.is_empty() {
        text.push_str(&format!("Build files: {}\n", build.join(", ")));
    }
    if !index.notes().is_empty() {
        text.push_str("Notes you wrote with `remember`:\n");
        for (module, note) in index.notes() {
            let module = if module == super::PROJECT_KEY { super::PROJECT_NOTE } else { module };
            text.push_str(&format!("- {module}: {}\n", note.summary));
        }
    }
    text.push('\n');

    let mut modules: BTreeMap<&str, Module> = BTreeMap::new();
    for (path, lines, chunks) in &files {
        let folder = module_of(path);
        let module = modules
            .entry(folder)
            .or_insert_with(|| Module { full: format!("{folder}/\n"), short: String::new() });
        let mut names: Vec<&str> = Vec::new();
        for chunk in chunks.iter().filter(|chunk| LISTED.contains(&chunk.kind.as_str())) {
            if !names.contains(&chunk.name.as_str()) {
                names.push(&chunk.name);
            }
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        module.full.push_str(&format!("  {name} {lines}"));
        if !names.is_empty() {
            let more = names.len().saturating_sub(SYMBOLS_PER_FILE);
            module.full.push_str(&format!(": {}", names[..names.len().min(SYMBOLS_PER_FILE)].join(", ")));
            if more > 0 {
                module.full.push_str(&format!(" +{more}"));
            }
        }
        module.full.push('\n');
    }
    for (folder, module) in &mut modules {
        let count = module.full.lines().count() - 1;
        module.short = format!("{folder}/ ({count} {})\n", if count == 1 { "file" } else { "files" });
    }

    // Everything short first, then as many folders in full as fit, smallest first.
    let room = BUDGET_CHARS.saturating_sub(text.len());
    let mut full: Vec<&str> = Vec::new();
    let mut size: usize = modules.values().map(|module| module.short.len()).sum();
    let mut by_size: Vec<(&&str, &Module)> = modules.iter().collect();
    by_size.sort_by_key(|(_, module)| module.full.len());
    for (folder, module) in by_size {
        // A folder with one small file can be shorter in full than its short line.
        let full_size = size - module.short.len() + module.full.len();
        if full_size <= room || module.full.len() <= module.short.len() {
            size = full_size;
            full.push(folder);
        }
    }
    let mut left = modules.len();
    for (folder, module) in &modules {
        let part = if full.contains(folder) { &module.full } else { &module.short };
        if text.len() + part.len() > BUDGET_CHARS {
            text.push_str(&format!("... and {left} more folders. Use `search` to find them.\n"));
            break;
        }
        text.push_str(part);
        left -= 1;
    }
    text
}
