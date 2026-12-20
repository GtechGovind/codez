//! Which providers and models the picker lists, and which row is highlighted.

use crate::{
    app::AppState,
    features::session::context::state::window_text,
    models::{self, MAIN_PROVIDERS, OLLAMA, Provider},
};

/// Whether a provider can be used now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Ready,
    NoKey,
    KeyRejected,
    /// Only Ollama: it needs no key.
    NotRunning,
}

impl Access {
    pub fn of(provider: Provider, app: &AppState) -> Self {
        // Until the keys are checked, nothing is shown as broken.
        let is_connected = app.connected.is_none() || app.is_connected(provider);
        match provider {
            _ if provider.is_custom() && !app.rejected.contains(provider.id) => Self::Ready,
            _ if app.rejected.contains(provider.id) => Self::KeyRejected,
            _ if is_connected => Self::Ready,
            OLLAMA => Self::NotRunning,
            _ => Self::NoKey,
        }
    }

    fn problem(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::NoKey => Some("needs a key"),
            Self::KeyRejected => Some("key needs fixing"),
            Self::NotRunning => Some("not running"),
        }
    }
}

/// One row of the picker.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// What the backend's settings hold.
    pub name: String,
    pub label: String,
    pub provider: String,
    /// How many tokens fit, if it is known: `1M`.
    pub window: Option<String>,
    /// Its provider says that it costs nothing.
    pub is_free: bool,
    /// The provider, and a short note.
    pub detail: String,
    pub is_current: bool,
    /// The provider has to be fixed in the settings first.
    pub is_broken: bool,
}

const NOT_LISTED: &str = "not in the list";

/// One provider on the left side.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub provider: Provider,
    pub access: Access,
    /// How many models it shows.
    pub count: usize,
}

impl Column {
    /// Behind its name: how many models it has, or what is wrong.
    pub fn note(&self) -> String {
        match self.access {
            Access::Ready => self.count.to_string(),
            Access::NoKey => "No key".into(),
            Access::KeyRejected => "Fix key".into(),
            Access::NotRunning => "Off".into(),
        }
    }
}

/// The providers on the left: those that can be used, the main ones, and the one in use.
pub fn columns(current: &str, access: impl Fn(Provider) -> Access) -> Vec<Column> {
    let in_use = models::provider_of(current);
    let groups = models::groups();
    let columns = groups.iter().map(|group| Column {
        provider: group.provider,
        access: access(group.provider),
        count: group.shown_models().count(),
    });
    let is_wanted = |column: &Column| {
        let is_main = MAIN_PROVIDERS.contains(&column.provider);
        is_main
            || in_use == Some(column.provider)
            || matches!(column.access, Access::Ready | Access::KeyRejected)
    };
    columns.filter(is_wanted).collect()
}

/// The models that match `search`, in the order of their providers. A name that is not among them is
/// offered only if it tells its provider.
pub fn choices(search: &str, current: &str, access: impl Fn(Provider) -> Access) -> Vec<Choice> {
    let (current, _) = models::split_effort(current);
    let choice = |name: &str, label: &str, provider: Option<Provider>, note: &str, window: Option<u64>| {
        let access = provider.map_or(Access::Ready, &access);
        let provider = provider.map_or("Unknown provider", |provider| provider.name);
        Choice {
            name: name.into(),
            label: label.into(),
            provider: provider.into(),
            window: window.map(window_text),
            is_free: false,
            detail: match access.problem().unwrap_or(note) {
                "" => provider.into(),
                note => format!("{provider} · {note}"),
            },
            is_current: name == current,
            is_broken: access != Access::Ready,
        }
    };

    let mut found = Vec::new();
    for group in models::groups().iter() {
        let shown = group.shown_models();
        found.extend(shown.map(|model| {
            let row = choice(model.name, model.label, Some(model.provider), model.note, model.context_window);
            Choice { is_free: model.is_free, ..row }
        }));
    }
    if !found.iter().any(|choice| choice.is_current) {
        let window = models::find(current).and_then(|model| model.context_window);
        found.insert(
            0,
            choice(current, models::label(current), models::provider_of(current), NOT_LISTED, window),
        );
    }

    let (search, _) = models::split_effort(search.trim());
    let is_listed = found.iter().any(|choice| choice.name == search);
    found.retain(|choice| matches(choice, search));
    if !is_listed
        && is_full_name(search, found.is_empty())
        && let Some(provider) = models::provider_of(search)
    {
        let label = format!("Use the model name “{search}”");
        found.push(choice(search, &label, Some(provider), NOT_LISTED, None));
    }
    found
}

/// Whether the search can be a model name, and not only words to find one. `groq::some-model` always is.
fn is_full_name(search: &str, nothing_matches: bool) -> bool {
    let is_one_word = !search.contains(char::is_whitespace);
    match search.split_once("::") {
        Some((_, model)) => is_one_word && !model.is_empty(),
        None => is_one_word && nothing_matches,
    }
}

/// Whether every word of the search is in the row.
fn matches(choice: &Choice, search: &str) -> bool {
    let text = format!("{} {} {}", choice.name, choice.label, choice.detail).to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// The row to highlight: the one the arrow keys moved to, else the current model, or the first usable
/// match of a search.
pub fn highlighted(choices: &[Choice], picked: Option<&str>, search: &str) -> usize {
    let is_searching = !search.trim().is_empty();
    let picked = choices.iter().position(|choice| Some(choice.name.as_str()) == picked);
    let default = || match is_searching {
        true => choices.iter().position(|choice| !choice.is_broken),
        false => choices.iter().position(|choice| choice.is_current),
    };
    picked.or_else(default).unwrap_or(0)
}
