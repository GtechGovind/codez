//! What the settings show: the pages with their rows, the search, and what the user may type.

use std::{collections::HashSet, fs, ops::RangeInclusive, path::Path, str::FromStr};

use anyhow::{Context, Result, ensure};
use codez_backend::domain::Settings;

use crate::{
    actions::SHORTCUTS,
    models::{MAIN_PROVIDERS, Provider},
    numbers::thousands,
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
    Shortcuts,
    Data,
    About,
}

/// The sidebar, in the order of the sheet.
pub const GROUPS: [&[Page]; 3] = [
    &[Page::Providers, Page::Models, Page::Agent],
    &[Page::Appearance, Page::Shortcuts],
    &[Page::Data, Page::About],
];

impl Page {
    /// From the top of the sheet to the bottom.
    pub const ALL: [Page; 7] = [
        Page::Providers,
        Page::Models,
        Page::Agent,
        Page::Appearance,
        Page::Shortcuts,
        Page::Data,
        Page::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Providers => "Providers and keys",
            Page::Agent => "Agent and commands",
            Page::Models => "Models",
            Page::Appearance => "Appearance",
            Page::Shortcuts => "Keyboard shortcuts",
            Page::Data => "Data and storage",
            Page::About => "About",
        }
    }

    pub fn rows(self) -> Vec<Row> {
        match self {
            Page::Providers => {
                MAIN_PROVIDERS.map(provider_row).into_iter().chain([OTHER_PROVIDER, OLLAMA]).collect()
            }
            Page::Agent => vec![RUN_WITHOUT_ASKING, SHELL, COMMAND_TIMEOUT, OUTPUT_LIMIT],
            Page::Models => vec![DEFAULT_MODEL],
            Page::Appearance if crate::platform::glass::IS_AVAILABLE => {
                vec![THEME, GLASS, TRANSPARENCY, GLASS_BLUR, GLASS_TINT, TEXT_SIZE, ANIMATIONS]
            }
            Page::Appearance => vec![THEME, TEXT_SIZE, ANIMATIONS],
            Page::Shortcuts => SHORTCUTS.iter().map(|shortcut| row(shortcut.label, "key")).collect(),
            Page::Data => vec![SESSIONS_FOLDER],
            Page::About => vec![VERSION],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub title: &'static str,
    /// Other words that find it.
    words: &'static str,
}

const fn row(title: &'static str, words: &'static str) -> Row {
    Row { title, words }
}

pub fn provider_row(provider: Provider) -> Row {
    row(provider.name, "api key provider")
}

pub const OTHER_PROVIDER: Row =
    row("Add a provider", "api key groq xai deepseek openrouter custom address endpoint url gateway server");
pub const OLLAMA: Row = row("Ollama, local", "provider address url offline");

pub const RUN_WITHOUT_ASKING: Row = row("Codez runs commands without asking", "permission approve");
pub const SHELL: Row = row("Shell", "bash terminal git");
pub const COMMAND_TIMEOUT: Row = row("Stop a command after", "time limit timeout seconds");
pub const OUTPUT_LIMIT: Row = row("Output the AI sees per command", "limit bytes kb size tokens cost");

pub const DEFAULT_MODEL: Row = row("Default model", "ai");
pub const ENDPOINT: Row = row("Custom address", "endpoint url gateway server");

pub const THEME: Row = row("Theme", "dark light system colour color");
pub const GLASS: Row = row("Glass", "transparent transparency blur translucent window");
pub const TRANSPARENCY: Row =
    row("Transparency", "glass strength transparent see-through desktop opacity slider");
pub const GLASS_BLUR: Row = row("Blur", "glass frosted clear transparent");
pub const GLASS_TINT: Row = row("Tint", "glass hue warm cool neutral colour color");
pub const TEXT_SIZE: Row = row("Text size", "font zoom");
pub const ANIMATIONS: Row = row("Animations", "motion reduce reduced fade slide shimmer effects minimal off");

pub const SESSIONS_FOLDER: Row = row("Sessions are saved in", "folder files size explorer finder");

pub const VERSION: Row = row(concat!("Codez ", env!("CARGO_PKG_VERSION")), "version");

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

/// Where a server with this address usually lists its models.
pub fn models_url_of(address: &str) -> String {
    match address.trim().trim_end_matches('/') {
        "" => String::new(),
        address => format!("{address}/models"),
    }
}

/// `https://llm.example.com/v1` -> `llm.example.com/v1`
pub fn without_scheme(address: &str) -> &str {
    let address = address.split_once("://").map_or(address, |(_, address)| address);
    address.trim_end_matches('/')
}

/// `just now`, `2 hours ago`.
pub fn ago(seconds: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match seconds {
        0..MINUTE => "just now".into(),
        MINUTE..HOUR => format!("{} ago", count(seconds / MINUTE, "minute")),
        HOUR..DAY => format!("{} ago", count(seconds / HOUR, "hour")),
        _ => format!("{} ago", count(seconds / DAY, "day")),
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

/// What a "KB" is in the output limit: the saved default is 16,000 bytes.
const KB: f64 = 1_000.0;
/// About how many bytes of text make one token.
const BYTES_PER_TOKEN: usize = 4;

pub const TEXT_SIZES: RangeInclusive<f32> = 12.0..=20.0;
/// 10 MB: more would not fit in the context of any model.
const MAX_OUTPUT_KB: f64 = 10_000.0;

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
            Field::OutputLimit => Some("KB"),
            Field::TextSize => Some("px"),
        }
    }

    /// What it does, where the title alone does not say it.
    pub fn about(self, settings: &Settings) -> Option<String> {
        Some(match self {
            Field::Shell => return None,
            Field::CommandTimeout => "If the AI does not ask for another limit itself".into(),
            Field::OutputLimit => {
                let tokens = thousands((settings.output_limit / BYTES_PER_TOKEN) as u64);
                format!(
                    "Up to about {tokens} tokens each time. Of a longer output, the AI gets the start and \
                     the end. More lets it see more, but every request costs more and the context fills \
                     sooner."
                )
            }
            Field::Endpoint => {
                "From an older version. Replaces the address of every provider. Clear it, and add your server \
                 as a custom provider instead."
                    .into()
            }
            Field::TextSize => return None,
        })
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
            Field::CommandTimeout => thousands(settings.command_timeout_s),
            Field::OutputLimit => with_thousands(settings.output_limit as f64 / KB),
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
            Field::OutputLimit => {
                let size: f64 = number(text.trim_end_matches(['K', 'k', 'B', 'b']).trim_end())?;
                ensure!(size.is_finite() && size >= 1.0, "the AI must see at least 1 KB");
                ensure!(size <= MAX_OUTPUT_KB, "the AI can see at most {MAX_OUTPUT_KB} KB");
                settings.output_limit = (size * KB).round() as usize;
            }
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

/// A comma separates thousands, as in `1,234.5`, or is the decimal mark, as in `1,5`. With both marks, the
/// last one is the decimal mark, as in `1.234,5`.
fn number<T: FromStr>(text: &str) -> Result<T> {
    if let (Some(dot), Some(comma)) = (text.rfind('.'), text.rfind(','))
        && comma > dot
    {
        let plain = text.replace('.', "").replace(',', ".");
        return plain.parse().ok().with_context(|| format!("\"{text}\" is not a number that fits here"));
    }
    let mut groups = text.split(',');
    let first = groups.next().unwrap_or_default();
    let is_thousands = text.contains('.') || groups.clone().all(|group| group.len() == 3);
    let plain = match groups.next() {
        _ if is_thousands => text.replace(',', ""),
        Some(decimals) if groups.next().is_none() => format!("{first}.{decimals}"),
        // Commas in more than one place, and not between thousands.
        _ => text.into(),
    };
    plain.parse().ok().with_context(|| format!("\"{text}\" is not a number that fits here"))
}

/// `1234.5` -> `1,234.5`.
fn with_thousands(number: f64) -> String {
    let text = number.to_string();
    let decimals = text.split_once('.').map(|(_, decimals)| format!(".{decimals}"));
    thousands(number as u64) + &decimals.unwrap_or_default()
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
            bytes => format!("{} MB", thousands(bytes / MB)),
        }
    }
}

/// `1 file`, `2 files`.
pub fn count(number: u64, thing: &str) -> String {
    format!("{} {thing}{}", thousands(number), if number == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comma_is_a_decimal_mark_unless_it_separates_thousands() {
        let read = |text| number::<f64>(text).ok();
        assert_eq!(read("1,5"), Some(1.5));
        assert_eq!(read("1,25"), Some(1.25));
        assert_eq!(read("1,234"), Some(1234.0));
        assert_eq!(read("1,234,567.5"), Some(1_234_567.5));
        assert_eq!(read("1.234,5"), Some(1234.5), "the last mark is the decimal mark");
        assert_eq!(read("1.234.567,5"), Some(1_234_567.5));
        assert_eq!(read("1,2.3,4"), None);
        assert_eq!(read("12"), Some(12.0));
        assert_eq!(read("1,5,6"), None);
        assert_eq!(number::<u64>("1,5").ok(), None);
    }
}
