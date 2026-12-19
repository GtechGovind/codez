//! The providers and models the app offers. Any other model name can be typed too.

use codez_backend::{domain::Tokens, llm};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Provider {
    /// The backend's name for it.
    pub id: &'static str,
    pub name: &'static str,
    /// The backend finds the provider of a key from a model name, so each provider has one here.
    pub key_model: &'static str,
    /// Used by the backend if no key is saved.
    pub key_variable: &'static str,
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

pub fn providers() -> impl Iterator<Item = Provider> {
    MAIN_PROVIDERS.into_iter().chain(OTHER_PROVIDERS).chain([OLLAMA])
}

/// `None` for a provider we do not list, or a name that does not tell its provider.
pub fn provider_of(model: &str) -> Option<Provider> {
    let id = llm::provider_of(model).ok()?;
    // The backend takes every name it does not know, such as `sonnet`, for a model of Ollama.
    let is_guess = id == OLLAMA.id && !model.starts_with("ollama::");
    providers().find(|provider| provider.id == id && !is_guess)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    /// What the backend's settings hold.
    pub name: &'static str,
    pub label: &'static str,
    pub provider: Provider,
    pub note: &'static str,
    /// How many tokens fit. From the providers' pages, December 2026; update by hand.
    pub context_window: u64,
}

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
    Model { name, label, provider, note, context_window }
}

/// The listed model with this name. An effort level at the end does not matter.
pub fn find(name: &str) -> Option<&'static Model> {
    find_exact(split_effort(name).0)
}

fn find_exact(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.name == name)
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

/// The levels a model has. Empty if it has none, or if we do not list the model and so do not know.
pub fn efforts(name: &str) -> &'static [Effort] {
    match find(name).map(|model| model.provider) {
        Some(ANTHROPIC) => &Effort::ALL,
        // Not every OpenAI model has Max, and a level it does not have is an error.
        Some(OPENAI) => &[Effort::Low, Effort::Medium, Effort::High, Effort::ExtraHigh],
        // The backend sends the levels above High as High.
        Some(GEMINI) => &[Effort::Low, Effort::Medium, Effort::High],
        _ => &[],
    }
}

/// `claude-opus-5-5-high` -> `claude-opus-5-5` and High. Only for listed models: the name of another
/// one can end in such a word itself.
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

/// Dollars per million tokens, from the backend's price table. `None` if it has no price.
pub struct Price {
    pub input: f64,
    pub cached: f64,
    pub output: f64,
}

pub fn price(name: &str) -> Option<Price> {
    // A small request, so that the price for a long context does not apply.
    const TOKENS: u64 = 1_000;
    let per_million = |tokens| Some(llm::cost_usd(name, tokens)? * 1_000_000.0 / TOKENS as f64);
    Some(Price {
        input: per_million(Tokens { input: TOKENS, ..Tokens::default() })?,
        cached: per_million(Tokens { input: TOKENS, cached: TOKENS, ..Tokens::default() })?,
        output: per_million(Tokens { output: TOKENS, ..Tokens::default() })?,
    })
}
