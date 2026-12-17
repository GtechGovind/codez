//! What the settings show: the pages with their rows, the search, and what the user may type.

use std::{collections::HashSet, fs, ops::RangeInclusive, path::Path, str::FromStr};

use anyhow::{Context, Result, ensure};
use codez_backend::domain::Settings;

use crate::{
    actions::SHORTCUTS,
    models::{MAIN_PROVIDERS, Provider},
    platform,
    preferences::Preferences,
};

// ---- Pages and rows ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Providers,
    Agent,
    Models,
    Appearance,
    Notifications,
    Shortcuts,
    Data,
    About,
}

/// The sidebar. The sheet has its own order: [`Page::ALL`].
pub const GROUPS: [(&str, &[Page]); 3] = [
    ("Models", &[Page::Providers, Page::Models, Page::Agent]),
    ("Workspace", &[Page::Appearance, Page::Notifications, Page::Shortcuts]),
    ("Codez", &[Page::Data, Page::About]),
];

impl Page {
    /// From the top of the sheet to the bottom.
    pub const ALL: [Page; 8] = [
        Page::Providers,
        Page::Agent,
        Page::Models,
        Page::Appearance,
        Page::Notifications,
        Page::Shortcuts,
        Page::Data,
        Page::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Providers => "Providers and keys",
            Page::Agent => "Agent and commands",
            Page::Models => "Models and prices",
            Page::Appearance => "Appearance",
            Page::Notifications => "Notifications",
            Page::Shortcuts => "Keyboard shortcuts",
            Page::Data => "Data and storage",
            Page::About => "About and updates",
        }
    }

    pub fn is_later(self) -> bool {
        matches!(self, Page::Notifications | Page::About)
    }

    pub fn rows(self) -> Vec<Row> {
        match self {
            Page::Providers => {
                MAIN_PROVIDERS.map(provider_row).into_iter().chain([OTHER_PROVIDER, OLLAMA]).collect()
            }
            Page::Agent => {
                vec![RUN_WITHOUT_ASKING, SHELL, COMMAND_TIMEOUT, OUTPUT_LIMIT, MAX_STEPS, SYSTEM_PROMPT]
            }
            Page::Models => vec![DEFAULT_MODEL, DEFAULT_EFFORT, ENDPOINT, PRICES],
            Page::Appearance => vec![THEME, TEXT_SIZE],
            Page::Notifications => vec![TASK_FINISHED, TASK_FAILED, SOUND, TASKBAR_BADGE],
            Page::Shortcuts => SHORTCUTS.iter().map(|shortcut| row(shortcut.label, "key")).collect(),
            Page::Data => vec![SESSIONS_FOLDER, EXPORT, AUTO_DELETE],
            Page::About => vec![VERSION, LOGS],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub title: &'static str,
    /// Other words that find it.
    words: &'static str,
    pub is_later: bool,
}

const fn row(title: &'static str, words: &'static str) -> Row {
    Row { title, words, is_later: false }
}

const fn later(title: &'static str, words: &'static str) -> Row {
    Row { title, words, is_later: true }
}

pub fn provider_row(provider: Provider) -> Row {
    row(provider.name, "api key provider")
}

pub const OTHER_PROVIDER: Row = row("Add another provider", "api key groq xai deepseek openrouter");
pub const OLLAMA: Row = row("Ollama, local", "provider address url offline");

pub const RUN_WITHOUT_ASKING: Row = row("Run commands without asking", "permission approve");
pub const SHELL: Row = row("Shell", "bash terminal git");
pub const COMMAND_TIMEOUT: Row = row("Stop a command after", "time limit timeout seconds");
pub const OUTPUT_LIMIT: Row = row("Output the model sees per command", "limit bytes");
pub const MAX_STEPS: Row = row("Max steps per turn", "limit");
pub const SYSTEM_PROMPT: Row = row("System prompt", "instructions");

pub const DEFAULT_MODEL: Row = row("Default model", "ai");
pub const DEFAULT_EFFORT: Row = later("Default effort", "thinking");
pub const ENDPOINT: Row = row("Custom address", "endpoint url gateway server");
pub const PRICES: Row = row("Price table for cost estimates", "dollars tokens money");

pub const THEME: Row = row("Theme", "dark light system colour color");
pub const TEXT_SIZE: Row = row("Text size", "font zoom");

pub const TASK_FINISHED: Row = row("When a task finishes", "done");
pub const TASK_FAILED: Row = row("When a task stops with an error", "failed");
pub const SOUND: Row = row("Play a sound", "");
pub const TASKBAR_BADGE: Row = row("Show a badge on the taskbar icon while working", "");

pub const SESSIONS_FOLDER: Row = row("Sessions are saved in", "folder files size explorer finder");
pub const EXPORT: Row = later("Export all sessions as Markdown", "");
pub const AUTO_DELETE: Row = later("Delete archived sessions older than 30 days", "");

pub const VERSION: Row = row(concat!("Codez ", env!("CARGO_PKG_VERSION")), "version update check");
pub const LOGS: Row = row("Open logs folder", "");

// ---- Search ----

/// What is typed in the search field, in lower case.
#[derive(Debug, Default)]
pub struct Search(String);

impl Search {
    pub fn new(text: &str) -> Self {
        Self(text.trim().to_lowercase())
    }

    /// The pages to show: all, or those with a match.
    pub fn pages(&self) -> Vec<Page> {
        let is_shown =
            |page: &Page| self.is_in(page.title()) || page.rows().iter().any(|row| self.is_match(row));
        Page::ALL.into_iter().filter(is_shown).collect()
    }

    /// Whether to highlight a row.
    pub fn finds(&self, row: &Row) -> bool {
        !self.0.is_empty() && self.is_match(row)
    }

    fn is_match(&self, row: &Row) -> bool {
        self.is_in(row.title) || self.is_in(row.words)
    }

    fn is_in(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.0)
    }
}

// ---- Keys ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStatus {
    /// Not known yet.
    Checking,
    Missing,
    Connected,
    Rejected,
}

pub fn key_status(
    provider: Provider,
    connected: Option<&HashSet<&'static str>>,
    rejected: &HashSet<&'static str>,
) -> KeyStatus {
    match connected {
        _ if rejected.contains(provider.id) => KeyStatus::Rejected,
        None => KeyStatus::Checking,
        Some(connected) if connected.contains(provider.id) => KeyStatus::Connected,
        Some(_) => KeyStatus::Missing,
    }
}

// ---- Values the user types ----

/// A setting with a text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Shell,
    CommandTimeout,
    OutputLimit,
    Endpoint,
    TextSize,
}

const TEXT_SIZES: RangeInclusive<f32> = 12.0..=20.0;

impl Field {
    /// In the order of the enum, so that a field is also an index.
    pub const ALL: [Field; 5] =
        [Field::Shell, Field::CommandTimeout, Field::OutputLimit, Field::Endpoint, Field::TextSize];

    pub fn row(self) -> Row {
        match self {
            Field::Shell => SHELL,
            Field::CommandTimeout => COMMAND_TIMEOUT,
            Field::OutputLimit => OUTPUT_LIMIT,
            Field::Endpoint => ENDPOINT,
            Field::TextSize => TEXT_SIZE,
        }
    }

    /// Shown behind a number.
    pub fn unit(self) -> Option<&'static str> {
        match self {
            Field::Shell | Field::Endpoint => None,
            Field::CommandTimeout => Some("seconds"),
            Field::OutputLimit => Some("bytes"),
            Field::TextSize => Some("px"),
        }
    }

    /// What an empty field means.
    pub fn placeholder(self) -> &'static str {
        match self {
            Field::Shell => platform::SHELL_HINT,
            Field::Endpoint => "None",
            Field::CommandTimeout | Field::OutputLimit | Field::TextSize => "",
        }
    }

    /// The saved value, as the user reads it.
    pub fn text(self, settings: &Settings, preferences: &Preferences) -> String {
        match self {
            Field::Shell => {
                settings.bash_path.as_ref().map(|path| path.display().to_string()).unwrap_or_default()
            }
            Field::CommandTimeout => settings.command_timeout_s.to_string(),
            Field::OutputLimit => settings.output_limit.to_string(),
            Field::Endpoint => settings.endpoint.clone().unwrap_or_default(),
            Field::TextSize => preferences.text_size.to_string(),
        }
    }

    /// Puts what the user typed in its place. The backend checks the settings again when it saves them.
    pub fn edit(self, text: &str, settings: &mut Settings, preferences: &mut Preferences) -> Result<()> {
        let text = text.trim();
        let not_empty = (!text.is_empty()).then_some(text);
        match self {
            Field::Shell => {
                let is_program = not_empty.is_none_or(|path| Path::new(path).is_file());
                ensure!(is_program, "there is no program at {text}");
                settings.bash_path = not_empty.map(Into::into);
            }
            Field::CommandTimeout => settings.command_timeout_s = number(text)?,
            Field::OutputLimit => settings.output_limit = number(text)?,
            Field::Endpoint => settings.endpoint = not_empty.map(Into::into),
            Field::TextSize => {
                let size = number(text)?;
                let (smallest, largest) = (TEXT_SIZES.start(), TEXT_SIZES.end());
                ensure!(
                    TEXT_SIZES.contains(&size),
                    "the text size must be from {smallest} to {largest} pixels"
                );
                preferences.text_size = size;
            }
        }
        Ok(())
    }
}

fn number<T: FromStr>(text: &str) -> Result<T> {
    text.parse().ok().with_context(|| format!("\"{text}\" is not a number that fits here"))
}

// ---- Storage ----

/// How much the sessions take on disk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Storage {
    pub files: u64,
    pub bytes: u64,
}

impl Storage {
    /// Reads every folder inside `folder`, so not for the UI thread. What cannot be read counts as nothing.
    pub fn of(folder: &Path) -> Self {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.fold(Self::default(), |total, entry| {
            let found = match entry.metadata() {
                Ok(data) if data.is_dir() => Self::of(&entry.path()),
                Ok(data) => Self { files: 1, bytes: data.len() },
                Err(_) => Self::default(),
            };
            Self { files: total.files + found.files, bytes: total.bytes + found.bytes }
        })
    }

    pub fn size(self) -> String {
        const KB: u64 = 1024;
        const MB: u64 = 1024 * KB;
        match self.bytes {
            0..MB => format!("{} KB", self.bytes.div_ceil(KB)),
            bytes => format!("{} MB", bytes / MB),
        }
    }
}

/// `1 file`, `2 files`.
pub fn count(number: u64, thing: &str) -> String {
    format!("{number} {thing}{}", if number == 1 { "" } else { "s" })
}
