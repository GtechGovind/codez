//! Which models the picker lists, and which row is highlighted.

use crate::{
    app::AppState,
    models::{self, MODELS, OLLAMA, Provider},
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
    /// The provider, and a short note.
    pub detail: String,
    pub is_current: bool,
    /// The provider has to be fixed in the settings first.
    pub is_broken: bool,
}

/// The models that match `search`, in the order of their providers. If none has exactly that name, the
/// last row offers to use `search` as a model name.
pub fn choices(
    search: &str,
    current: &str,
    ollama_models: &[String],
    access: impl Fn(Provider) -> Access,
) -> Vec<Choice> {
    let choice = |name: &str, label: &str, provider: Option<Provider>, note: &str| {
        let access = provider.map_or(Access::Ready, &access);
        let provider = provider.map_or("", |provider| provider.name);
        let mut details = vec![provider, access.problem().unwrap_or(note)];
        details.retain(|detail| !detail.is_empty());
        Choice {
            name: name.into(),
            label: label.into(),
            detail: details.join(" · "),
            is_current: name == current,
            is_broken: access != Access::Ready,
        }
    };

    let mut found = Vec::new();
    for provider in models::providers() {
        let offered = MODELS.iter().filter(|model| model.provider == provider);
        found.extend(offered.map(|model| choice(model.name, model.label, Some(provider), model.note)));
    }
    for model in ollama_models {
        found.push(choice(&format!("ollama::{model}"), model, Some(OLLAMA), "runs on this computer, free"));
    }
    if !found.iter().any(|choice| choice.is_current) {
        found.insert(0, choice(current, models::label(current), models::provider_of(current), ""));
    }

    let search = search.trim();
    found.retain(|choice| matches(choice, search));
    if !search.is_empty() && !found.iter().any(|choice| choice.name == search) {
        let typed = choice(search, &format!("Use “{search}”"), models::provider_of(search), "");
        found.push(Choice { is_broken: false, ..typed });
    }
    found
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
