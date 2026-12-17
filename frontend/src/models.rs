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

/// `None` for a provider we do not list, or a name without one.
pub fn provider_of(model: &str) -> Option<Provider> {
    let id = llm::provider_of(model).ok()?;
    providers().find(|provider| provider.id == id)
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

pub fn find(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.name == name)
}

/// `claude-opus-5-5` -> `Opus 5.5`, `ollama::qwen3-coder:30b` -> `qwen3-coder:30b`.
pub fn label(name: &str) -> &str {
    match find(name) {
        Some(model) => model.label,
        None => name.rsplit("::").next().unwrap_or(name),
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
