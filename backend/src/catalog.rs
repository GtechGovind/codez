//! Skills: the know-how for one kind of work, in files that the agent reads when a task needs it. The
//! prompt only lists them, one line each, so that a new skill makes it barely longer.
//!
//! The built-in skills are in `backend/prompts/catalog/<name>/skill.md`, next to the system prompt. They
//! are written to `<home>/catalog`, where the user can add skills of their own. A project can have its own
//! in `.codez/catalog` of its folder.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::Result;

use crate::{files::write, tools::bash::bash_path};

/// The built-in skills, by name.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("codez-app", include_str!("../prompts/catalog/codez-app/skill.md")),
    ("design-sample", include_str!("../prompts/catalog/design-sample/skill.md")),
    ("git-commit", include_str!("../prompts/catalog/git-commit/skill.md")),
    ("project-search", include_str!("../prompts/catalog/project-search/skill.md")),
    ("team-lead", include_str!("../prompts/catalog/team-lead/skill.md")),
    ("transcript-editing", include_str!("../prompts/catalog/transcript-editing/skill.md")),
];
/// The file of a skill, in a folder of its name.
const FILE: &str = "skill.md";
/// So that a full catalog cannot fill the prompt.
const MAX_SKILLS: usize = 40;
const MAX_DESCRIPTION: usize = 300;

/// The catalog in `home`, of the built-in skills and those of the user.
pub fn folder(home: &Path) -> PathBuf {
    home.join("catalog")
}

/// The catalog of a project.
pub fn project_folder(project: &Path) -> PathBuf {
    project.join(".codez").join("catalog")
}

/// Writes the built-in skills into the catalog in `home`, where the agent can read them. Only a file that
/// changed is written, and the skills that the user added stay.
pub fn install(home: &Path) -> Result<()> {
    for (name, text) in BUILT_IN {
        let file = folder(home).join(name).join(FILE);
        let text = text.replace("\r\n", "\n");
        if fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
            write_skill(&file, &text)?;
        }
    }
    Ok(())
}

/// The part of the prompt that lists the skills: of the project first, then those in `home`. A project's
/// skill hides one of the same name. Sorted by name, so that the prompt stays the same and its cache works.
pub fn list(home: &Path, project: &Path) -> String {
    let (home_folder, project_folder) = (folder(home), project_folder(project));
    let mut skills = skills_in(&project_folder, true);
    let theirs = skills_in(&home_folder, false);
    let theirs: Vec<Skill> =
        theirs.into_iter().filter(|skill| !skills.iter().any(|mine| mine.name == skill.name)).collect();
    skills.extend(theirs);
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills.truncate(MAX_SKILLS);
    if skills.is_empty() {
        return "There are no skills yet.".into();
    }
    let lines = skills.iter().map(|skill| {
        let place = if skill.is_project { " (of this project)" } else { "" };
        format!("- {}{place}: {}", skill.name, skill.description)
    });
    let read = format!(
        "Read one with `cat {}/NAME/{FILE}`, or `cat {}/NAME/{FILE}` for one of this project.",
        bash_path(&home_folder),
        bash_path(&project_folder),
    );
    format!("{}\n\n{read}", lines.collect::<Vec<_>>().join("\n"))
}

fn write_skill(file: &Path, text: &str) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    write(file, text)
}

#[derive(Debug, PartialEq)]
struct Skill {
    name: String,
    description: String,
    is_project: bool,
}

/// The skills in the folders of `catalog` that have a description. A missing catalog has none.
fn skills_in(catalog: &Path, is_project: bool) -> Vec<Skill> {
    let Ok(entries) = fs::read_dir(catalog) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let text = fs::read_to_string(entry.path().join(FILE)).ok()?;
            Some(Skill { name, description: description(&text)?, is_project })
        })
        .collect()
}

/// The `description:` of the front matter between the `---` lines at the top, on one line and not too long.
fn description(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim);
    if lines.next()? != "---" {
        return None;
    }
    let found = lines.take_while(|line| *line != "---").find_map(|line| line.strip_prefix("description:"))?;
    let found = found.trim();
    let shortened: String = found.chars().take(MAX_DESCRIPTION).collect();
    (!shortened.is_empty()).then_some(shortened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_is_listed_by_its_description() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        install(home.path()).unwrap();
        let mine = project_folder(project.path()).join("codez-app");
        write_skill(&mine.join(FILE), "---\nname: codez-app\ndescription: The project's own.\n---\nText")
            .unwrap();
        write_skill(&folder(home.path()).join("no-front-matter").join(FILE), "Just text").unwrap();

        let list = list(home.path(), project.path());
        assert!(list.contains("- codez-app (of this project): The project's own."), "{list}");
        assert!(list.contains("- git-commit: Use when"), "{list}");
        assert!(!list.contains("no-front-matter"), "a skill needs a description");
        let names: Vec<&str> = list.lines().filter_map(|line| line.strip_prefix("- ")).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "the order stays the same, for the cache");
    }

    #[test]
    fn install_keeps_the_skills_of_the_user() {
        let home = tempfile::tempdir().unwrap();
        let own = folder(home.path()).join("mine").join(FILE);
        write_skill(&own, "---\ndescription: Mine.\n---\n").unwrap();
        install(home.path()).unwrap();
        install(home.path()).unwrap();
        assert!(own.exists());
        for (name, _) in BUILT_IN {
            assert!(folder(home.path()).join(name).join(FILE).exists());
        }
    }

    #[test]
    fn every_built_in_skill_has_a_description() {
        for (name, text) in BUILT_IN {
            let description = description(text).unwrap_or_else(|| panic!("{name} has no description"));
            assert!(description.starts_with("Use when"), "{name}: say when to use it");
            assert!(text.len() / 4 < 1_000, "{name} is too long for one skill");
        }
    }

    #[test]
    fn a_description_is_one_line_of_the_front_matter() {
        assert_eq!(
            description("---\nname: a\ndescription:  Does a. \n---\nBody").as_deref(),
            Some("Does a.")
        );
        assert_eq!(description("No front matter\ndescription: x"), None);
        assert_eq!(description("---\ndescription:\n---"), None);
    }
}
