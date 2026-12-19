//! What a model name says: the provider, the model, and how much it should think.

use anyhow::{Result, ensure};
use genai::{adapter::AdapterKind, chat::ReasoningEffort};

use super::AiError;

/// The provider a model belongs to, such as `anthropic` or `openai`. API keys are saved by this name.
pub fn provider_of(model: &str) -> Result<&'static str, AiError> {
    Ok(one_per_company(AdapterKind::from_model(model)?).as_lower_str())
}

/// The provider's name for people, such as `OpenAI`.
pub(super) fn provider_name(model: &str) -> &'static str {
    AdapterKind::from_model(model).map_or("the provider", |kind| one_per_company(kind).as_str())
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
        let is_known = provider == AdapterKind::Ollama.as_lower_str()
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
/// and `-zero`. A model of Ollama has no such ending: genai sends its whole name.
pub fn without_effort(model: &str) -> &str {
    let is_ollama =
        matches!(AdapterKind::from_model(model), Ok(AdapterKind::Ollama | AdapterKind::OllamaCloud));
    if is_ollama {
        return model;
    }
    let name = without_provider(model);
    let (_, shorter) = ReasoningEffort::from_model_name(name);
    &model[..model.len() - (name.len() - shorter.len())]
}

/// True for a model that runs on the user's computer through Ollama, which costs nothing. Ollama's cloud
/// is not local.
pub(super) fn is_local(model: &str) -> bool {
    matches!(AdapterKind::from_model(model), Ok(AdapterKind::Ollama))
}

/// Ollama's local models read pictures at most.
pub fn reads_pdf(model: &str) -> bool {
    !is_local(model)
}

/// The environment variable that can hold the API key of this model's provider, such as
/// `ANTHROPIC_API_KEY`. `None` if the provider needs no key, as Ollama.
pub fn key_variable(model: &str) -> Option<&'static str> {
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
        assert_eq!(without_effort("ollama::my-model-high"), "ollama::my-model-high");
    }

    #[test]
    fn a_wrong_model_name_is_refused() {
        for model in ["claude-opus-5-5-high", "groq::any", "ollama::qwen3-coder:30b", "qwen3-coder:30b"] {
            assert!(check_model(model).is_ok(), "refused {model}");
        }
        for model in ["", "  ", "nobody::any", "groq::"] {
            assert!(check_model(model).is_err(), "accepted {model:?}");
        }
    }
}
