//! The providers and models the app offers. Any other model name can be typed too.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{Mutex, PoisonError},
};

use codez_backend::{
    domain::{CustomProvider, ModelInfo, ModelList, Settings},
    llm,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Provider {
    /// The backend's name for it.
    pub id: &'static str,
    pub name: &'static str,
    /// The backend finds the provider of a key from a model name, so each provider has one here.
    pub key_model: &'static str,
    /// Used by the backend if no key is saved. Empty if there is none.
    pub key_variable: &'static str,
}

impl Provider {
    /// Added by the user. Such a provider may need no key.
    pub fn is_custom(&self) -> bool {
        CustomProvider::is_custom(self.id)
    }
}

pub const ANTHROPIC: Provider = provider("anthropic", "Anthropic", "claude-opus-5-5", "ANTHROPIC_API_KEY");
pub const OPENAI: Provider = provider("openai", "OpenAI", "gpt-6-sol", "OPENAI_API_KEY");
pub const GEMINI: Provider = provider("gemini", "Gemini", "gemini-4-carbon", "GEMINI_API_KEY");
/// Runs on this computer and needs no key.
pub const OLLAMA: Provider = provider("ollama", "Ollama", "ollama::qwen3-coder:30b", "");

pub const MAIN_PROVIDERS: [Provider; 3] = [ANTHROPIC, OPENAI, GEMINI];
pub const OTHER_PROVIDERS: [Provider; 4] = [
    provider("groq", "Groq", "groq::any", "GROQ_API_KEY"),
    provider("xai", "xAI", "xai::any", "XAI_API_KEY"),
    provider("deepseek", "DeepSeek", "deepseek::any", "DEEPSEEK_API_KEY"),
    provider("open_router", "OpenRouter", "open_router::any", "OPEN_ROUTER_API_KEY"),
];

const fn provider(
    id: &'static str,
    name: &'static str,
    key_model: &'static str,
    key_variable: &'static str,
) -> Provider {
    Provider { id, name, key_model, key_variable }
}

/// The providers that Codez knows, without those that the user added.
pub fn known_providers() -> impl Iterator<Item = Provider> {
    MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS).chain([OLLAMA])
}

/// `None` for a provider we do not list, or a name that does not tell its provider.
pub fn provider_of(model: &str) -> Option<Provider> {
    let id = llm::provider_of(model).ok()?;
    if CustomProvider::is_custom(&id) {
        return groups().iter().map(|group| group.provider).find(|provider| provider.id == id);
    }
    // The backend takes every name it does not know, such as `sonnet`, for a model of Ollama.
    let is_guess = id == OLLAMA.id && !model.starts_with("ollama::");
    known_providers().find(|provider| provider.id == id && !is_guess)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    /// What the backend's settings hold.
    pub name: &'static str,
    pub label: &'static str,
    pub provider: Provider,
    pub note: &'static str,
    /// How many tokens fit, if it is known.
    pub context_window: Option<u64>,
    /// Its provider says that it costs nothing.
    pub is_free: bool,
    /// Whether it sees pictures. `None` if its provider does not say it.
    pub sees_pictures: Option<bool>,
}

/// What Codez says about the models it knows well, also before the list of their provider is loaded. The
/// context windows are from the providers' pages, December 2026.
pub const MODELS: &[Model] = &[
    model("claude-opus-5-5", "Opus 5.5", ANTHROPIC, "strong, for most tasks", 1_000_000),
    model("claude-sonnet-5-5", "Sonnet 5.5", ANTHROPIC, "fast and cheaper", 1_000_000),
    model("claude-haiku-5-5", "Haiku 5.5", ANTHROPIC, "fastest, very cheap", 1_000_000),
    model("claude-fable-5-2", "Fable 5.2", ANTHROPIC, "strongest, slower", 1_000_000),
    model("gpt-6.2-astra", "GPT-6.2 Astra", OPENAI, "strongest, slower", 1_050_000),
    model("gpt-6.2-sol", "GPT-6.2 Sol", OPENAI, "fast and cheaper", 1_050_000),
    model("gemini-4-neon", "Gemini 4 Neon", GEMINI, "strongest", 1_048_576),
    model("gemini-4-carbon", "Gemini 4 Carbon", GEMINI, "fast, cheap", 1_048_576),
];

const fn model(
    name: &'static str,
    label: &'static str,
    provider: Provider,
    note: &'static str,
    context_window: u64,
) -> Model {
    Model {
        name,
        label,
        provider,
        note,
        context_window: Some(context_window),
        is_free: false,
        sees_pictures: Some(true),
    }
}

// ---- What can be picked now ----

/// The models of one provider.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub provider: Provider,
    /// All that it offers.
    pub models: Vec<Model>,
    /// The names of those that the picker shows: the ones that the user chose, or all.
    pub shown: HashSet<&'static str>,
    /// Its own list was loaded. Otherwise these are the models that Codez knows.
    pub is_loaded: bool,
}

impl Group {
    pub fn shown_models(&self) -> impl Iterator<Item = &Model> {
        self.models.iter().filter(|model| self.shown.contains(model.name))
    }
}

thread_local! {
    /// Only on the thread of the window, which draws everything that names a model.
    static GROUPS: RefCell<Rc<Vec<Group>>> =
        RefCell::new(Rc::new(groups_of(&Settings::default(), &HashMap::new(), None)));
}

/// The models of every provider, in the order of the picker. Only for the thread of the window.
pub fn groups() -> Rc<Vec<Group>> {
    GROUPS.with_borrow(Rc::clone)
}

/// Call after each change of what this is made of. `ollama` are the models installed there.
pub fn set_groups(settings: &Settings, loaded: &HashMap<String, ModelList>, ollama: Option<&[String]>) {
    let groups = Rc::new(groups_of(settings, loaded, ollama));
    GROUPS.with_borrow_mut(|current| *current = groups);
}

fn groups_of(
    settings: &Settings,
    loaded: &HashMap<String, ModelList>,
    ollama: Option<&[String]>,
) -> Vec<Group> {
    let custom = settings.custom_providers.iter().map(|provider| Provider {
        id: keep(&provider.id),
        name: keep(&provider.name),
        key_model: keep(&format!("{}::any", provider.id)),
        key_variable: "",
    });
    let providers = MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS).chain(custom).chain([OLLAMA]);
    providers.map(|provider| group_of(provider, settings, loaded.get(provider.id), ollama)).collect()
}

fn group_of(
    provider: Provider,
    settings: &Settings,
    loaded: Option<&ModelList>,
    ollama: Option<&[String]>,
) -> Group {
    let custom = settings.custom_provider(provider.id);
    let chosen = custom.map(|custom| &custom.models).or(settings.chosen_models.get(provider.id));
    let known = || MODELS.iter().filter(|model| model.provider == provider).copied();
    let mut models: Vec<Model> = match loaded {
        Some(list) => {
            let offered: Vec<Model> = list.models.iter().map(|info| loaded_model(provider, info)).collect();
            // The ones Codez knows well come first.
            let (mut first, rest): (Vec<Model>, Vec<Model>) =
                offered.into_iter().partition(|model| find_exact(model.name).is_some());
            first.sort_by_key(|model| known().position(|known| known.name == model.name));
            first.into_iter().chain(rest).collect()
        }
        None => known().collect(),
    };
    if provider == OLLAMA {
        let installed = ollama.unwrap_or_default().iter();
        models = installed.map(|name| loaded_model(provider, &named(name))).collect();
    }
    let mut shown: HashSet<&'static str> = match chosen {
        Some(chosen) => chosen.iter().map(|id| keep(&llm::full_name(provider.id, id))).collect(),
        None => models.iter().map(|model| model.name).collect(),
    };
    if custom.is_some() {
        // Names that the user typed, which the server did not list.
        let names: Vec<&String> = chosen.into_iter().flatten().collect();
        for id in names {
            let model = loaded_model(provider, &named(id));
            if !models.iter().any(|listed| listed.name == model.name) {
                models.push(model);
            }
        }
    } else if !models.iter().any(|model| shown.contains(model.name)) {
        // The provider no longer has any of the chosen ones.
        shown = models.iter().map(|model| model.name).collect();
    }
    Group { provider, models, shown, is_loaded: loaded.is_some() }
}

fn named(id: &str) -> ModelInfo {
    ModelInfo { id: id.into(), ..ModelInfo::default() }
}

fn loaded_model(provider: Provider, info: &ModelInfo) -> Model {
    let name = llm::full_name(provider.id, &info.id);
    if let Some(known) = find_exact(&name) {
        return Model { context_window: info.context_window.or(known.context_window), ..*known };
    }
    let note = match provider {
        OLLAMA => "runs on this computer, free",
        _ if info.is_free => "free",
        _ => "",
    };
    Model {
        name: keep(&name),
        label: keep(info.name.as_deref().unwrap_or(&info.id)),
        provider,
        note,
        context_window: info.context_window,
        is_free: info.is_free,
        sees_pictures: info.sees_pictures,
    }
}

/// Keeps a name until the app quits, so that models and providers can be copied like the built-in ones. Each
/// name is kept once, however often the lists are loaded.
fn keep(text: &str) -> &'static str {
    static KEPT: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = kept.get_or_insert_default();
    if let Some(text) = kept.get(text) {
        return text;
    }
    let text: &'static str = Box::leak(text.into());
    kept.insert(text);
    text
}

/// The part of a name after its provider, as the provider itself calls the model.
pub fn own_name(name: &str) -> &str {
    name.split_once("::").map_or(name, |(_, name)| name)
}

/// The listed model with this name. An effort level at the end does not matter.
pub fn find(name: &str) -> Option<Model> {
    let name = split_effort(name).0;
    let groups = groups();
    let mut listed = groups.iter().flat_map(|group| &group.models);
    listed.find(|model| model.name == name).or(find_exact(name)).copied()
}

/// One of the models that Codez knows well.
fn find_exact(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.name == name)
}

/// Whether the model sees pictures. `None` if that is not known.
pub fn sees_pictures(name: &str) -> Option<bool> {
    find(name)?.sees_pictures
}

/// Local models in Ollama read pictures at most, the providers' models also read PDFs.
pub fn reads_pdf(model: &str) -> bool {
    provider_of(model) != Some(OLLAMA)
}

/// `claude-opus-5-5-high` -> `Opus 5.5`, `ollama::qwen3-coder:30b` -> `qwen3-coder:30b`.
pub fn label(name: &str) -> &str {
    match find(name) {
        Some(model) => model.label,
        None => name.rsplit("::").next().unwrap_or(name),
    }
}

/// The name where there is little room: without the maker, which OpenRouter puts in front, and without the
/// ending `(free)`, which has its own sign. `NVIDIA: Nemotron 3.5 (free)` -> `Nemotron 3.5`.
pub fn short_label(name: &str) -> &str {
    let label = label(name);
    if provider_of(name).is_none_or(|provider| provider.id != "open_router") {
        return label;
    }
    let label = label.split_once(": ").map_or(label, |(_, model)| model);
    label.strip_suffix(" (free)").unwrap_or(label)
}

/// How much the AI thinks. The backend reads it from the end of the model name: `claude-opus-5-5-high`.
/// Without it, the provider uses its own default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
    ExtraHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::ExtraHigh, Self::Max];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::ExtraHigh => "Extra high",
            Self::Max => "Max",
        }
    }

    fn ending(self) -> &'static str {
        match self {
            Self::Low => "-low",
            Self::Medium => "-medium",
            Self::High => "-high",
            Self::ExtraHigh => "-xhigh",
            Self::Max => "-max",
        }
    }
}

/// `Default` if no level is set.
pub fn effort_label(effort: Option<Effort>) -> &'static str {
    effort.map_or("Default", Effort::label)
}

/// The levels a model has. Empty if it has none, or if it is not one that Codez knows well.
pub fn efforts(name: &str) -> &'static [Effort] {
    match find_exact(split_effort(name).0).map(|model| model.provider) {
        Some(ANTHROPIC) => &Effort::ALL,
        // Not every OpenAI model has Max, and a level it does not have is an error.
        Some(OPENAI) => &[Effort::Low, Effort::Medium, Effort::High, Effort::ExtraHigh],
        // The backend sends the levels above High as High.
        Some(GEMINI) => &[Effort::Low, Effort::Medium, Effort::High],
        _ => &[],
    }
}

/// `claude-opus-5-5-high` -> `claude-opus-5-5` and High. Only for models that Codez knows
/// well: the name of another one can end in such a word itself.
pub fn split_effort(name: &str) -> (&str, Option<Effort>) {
    let split = |effort: Effort| Some((name.strip_suffix(effort.ending())?, Some(effort)));
    let mut splits = Effort::ALL.into_iter().filter_map(split);
    splits.find(|(model, _)| find_exact(model).is_some()).unwrap_or((name, None))
}

/// The model name with this level instead of the one it has. A level the model does not have is left out.
pub fn with_effort(name: &str, effort: Option<Effort>) -> String {
    let model = split_effort(name).0;
    match effort.filter(|effort| efforts(model).contains(effort)) {
        Some(effort) => format!("{model}{}", effort.ending()),
        None => model.into(),
    }
}
