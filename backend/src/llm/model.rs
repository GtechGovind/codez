//! What a model name says: the provider, the model, and how much it should think.

use std::borrow::Cow;

use anyhow::{Result, ensure};
use genai::{adapter::AdapterKind, chat::ReasoningEffort};

use super::AiError;
use crate::domain::CustomProvider;

/// The provider a model belongs to, such as `anthropic` or `openai`. API keys are saved by this name.
pub fn provider_of(model: &str) -> Result<Cow<'static, str>, AiError> {
    if let Some((provider, _)) = custom(model) {
        return Ok(Cow::Owned(provider.into()));
    }
    Ok(Cow::Borrowed(one_per_company(AdapterKind::from_model(model)?).as_lower_str()))
}

/// The id of the custom provider in this name, and the provider's own name of the model.
pub(super) fn custom(model: &str) -> Option<(&str, &str)> {
    model.split_once("::").filter(|(provider, _)| CustomProvider::is_custom(provider))
}

/// How this model of this provider is named in the settings: `gpt-6-sol`, `groq::some-model`.
pub fn full_name(provider: &str, model: &str) -> String {
    let is_enough = !model.contains("::")
        && AdapterKind::from_model(model).is_ok_and(|kind| {
            // Every name that is not known is taken for a model of Ollama.
            kind != AdapterKind::Ollama && one_per_company(kind).as_lower_str() == provider
        });
    if is_enough { model.into() } else { format!("{provider}::{model}") }
}

/// The kind of API that this model's provider has.
pub(super) fn api_of(model: &str) -> Result<AdapterKind, AiError> {
    match custom(model) {
        Some(_) => Ok(AdapterKind::OpenAI),
        None => Ok(AdapterKind::from_model(model)?),
    }
}

/// The provider's name for people, such as `OpenAI`.
pub(super) fn provider_name(model: &str) -> &'static str {
    match custom(model) {
        Some(_) => "the provider",
        None => AdapterKind::from_model(model).map_or("the provider", |kind| one_per_company(kind).as_str()),
    }
}

/// One company, two kinds of API, the same key.
fn one_per_company(kind: AdapterKind) -> AdapterKind {
    match kind {
        AdapterKind::OpenAIResp => AdapterKind::OpenAI,
        AdapterKind::GeminiIx => AdapterKind::Gemini,
        kind => kind,
    }
}

/// Refuses a name that cannot work. Whether the model exists, only the provider knows.
pub fn check_model(model: &str) -> Result<()> {
    ensure!(!model.trim().is_empty(), "choose a model");
    if let Some((provider, name)) = model.split_once("::") {
        // genai takes everything it does not know for a model of Ollama.
        let is_known = CustomProvider::is_custom(provider)
            || provider == AdapterKind::Ollama.as_lower_str()
            || AdapterKind::from_model(&format!("{provider}::"))? != AdapterKind::Ollama;
        ensure!(is_known, "there is no provider named {provider:?}");
        ensure!(!name.trim().is_empty(), "write the name of the model after {provider}::");
    }
    Ok(())
}

/// The name without the ending that sets how much the AI thinks: `claude-opus-5-5-high` ->
/// `claude-opus-5-5`. This is the name that genai sends.
///
/// The endings are `-low`, `-medium`, `-high`, `-xhigh` and `-max`, and the older `-minimal`, `-none`
/// and `-zero`. For a provider without them, such as Ollama or OpenRouter, the whole name is the model's:
/// `open_router::qwen/qwen4-max`.
pub fn without_effort(model: &str) -> &str {
    if !has_effort(model) {
        return model;
    }
    let name = without_provider(model);
    let (_, shorter) = ReasoningEffort::from_model_name(name);
    &model[..model.len() - (name.len() - shorter.len())]
}

/// Whether the end of the name can set how much the AI thinks.
pub(super) fn has_effort(model: &str) -> bool {
    use AdapterKind::{DeepSeek, Groq, Ollama, OllamaCloud, OpenRouter, Xai};
    custom(model).is_none()
        && !matches!(
            AdapterKind::from_model(model),
            Ok(Ollama | OllamaCloud | OpenRouter | Groq | Xai | DeepSeek)
        )
}

/// Whether genai would take the end of this name for a level.
pub(super) fn ends_in_effort(model: &str) -> bool {
    ReasoningEffort::from_model_name(without_provider(model)).0.is_some()
}

/// True for a model that runs on the user's computer through Ollama, which costs nothing. Ollama's cloud
/// is not local.
pub(super) fn is_local(model: &str) -> bool {
    custom(model).is_none() && matches!(AdapterKind::from_model(model), Ok(AdapterKind::Ollama))
}

/// Ollama's local models read pictures at most.
pub fn reads_pdf(model: &str) -> bool {
    !is_local(model)
}

/// The environment variable that can hold the API key of this model's provider, such as
/// `ANTHROPIC_API_KEY`. `None` if the provider needs no key, as Ollama.
pub fn key_variable(model: &str) -> Option<&'static str> {
    if custom(model).is_some() {
        return None;
    }
    AdapterKind::from_model(model).ok()?.default_key_env_name()
}

/// `groq::some-model` -> `some-model`
pub(super) fn without_provider(model: &str) -> &str {
    model.split_once("::").map_or(model, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_effort_is_not_part_of_the_name() {
        assert_eq!(without_effort("claude-opus-5-5-xhigh"), "claude-opus-5-5");
        assert_eq!(without_effort("openai::gpt-6.2-sol-low"), "openai::gpt-6.2-sol");
        assert_eq!(without_effort("gemini-4-carbon"), "gemini-4-carbon");
        assert_eq!(without_effort("aliyun::qwen3.8-max"), "aliyun::qwen3.8-max", "max is part of this name");
        for whole in ["ollama::my-model-high", "open_router::qwen/qwen4-max", "custom.office::my-model-low"] {
            assert_eq!(without_effort(whole), whole);
        }
    }

    #[test]
    fn a_full_name_leads_back_to_its_provider() {
        assert_eq!(full_name("anthropic", "claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(full_name("openai", "gpt-6-sol"), "gpt-6-sol");
        assert_eq!(full_name("open_router", "openai/gpt-6-sol"), "open_router::openai/gpt-6-sol");
        assert_eq!(full_name("custom.office", "gpt-6-sol"), "custom.office::gpt-6-sol");
        for (provider, model) in [("gemini", "gemma-5"), ("groq", "llama-5"), ("custom.office", "qwen")] {
            assert_eq!(provider_of(&full_name(provider, model)).unwrap(), provider);
        }
    }

    #[test]
    fn a_wrong_model_name_is_refused() {
        for model in [
            "claude-opus-5-5-high",
            "groq::any",
            "custom.office::any",
            "ollama::qwen3-coder:30b",
            "qwen3-coder:30b",
        ] {
            assert!(check_model(model).is_ok(), "refused {model}");
        }
        for model in ["", "  ", "nobody::any", "groq::"] {
            assert!(check_model(model).is_err(), "accepted {model:?}");
        }
    }
}
