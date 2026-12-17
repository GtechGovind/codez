//! The list of providers and models fits the backend.

use codez_app::models::{self, Effort, MODELS, efforts, split_effort, with_effort};

#[test]
fn the_backend_knows_every_provider() {
    for provider in models::providers() {
        assert_eq!(models::provider_of(provider.key_model), Some(provider), "{}", provider.name);
    }
}

#[test]
fn every_listed_model_has_a_provider_and_a_price() {
    for model in MODELS {
        assert_eq!(models::provider_of(model.name), Some(model.provider), "{}", model.name);
        assert!(models::price(model.name).is_some(), "{}", model.name);
    }
}

#[test]
fn a_model_has_a_short_label() {
    assert_eq!(models::label("claude-sonnet-5-5"), "Sonnet 5.5");
    assert_eq!(models::label("ollama::qwen3-coder:30b"), "qwen3-coder:30b");
}

#[test]
fn a_name_the_backend_only_guesses_has_no_provider() {
    for name in ["sonnet", "mistral-large", "ollama", ""] {
        assert_eq!(models::provider_of(name), None, "{name}");
    }
    assert_eq!(models::provider_of("ollama::mistral"), Some(models::OLLAMA));
}

#[test]
fn every_effort_level_fits_the_backend() {
    for model in MODELS {
        assert!(!efforts(model.name).is_empty(), "{}", model.name);
        for effort in efforts(model.name) {
            let name = with_effort(model.name, Some(*effort));
            assert_ne!(name, model.name);
            assert_eq!(split_effort(&name), (model.name, Some(*effort)));
            assert_eq!(models::find(&name), Some(model));
            assert_eq!(models::label(&name), model.label);
            assert_eq!(models::provider_of(&name), Some(model.provider), "{name}");
            let output = |name| models::price(name).map(|price| price.output);
            assert_eq!(output(&name), output(model.name), "the price ignores the level of {name}");
            assert_eq!(with_effort(&name, None), model.name);
        }
    }
}

#[test]
fn only_the_levels_of_a_model_are_used() {
    assert_eq!(with_effort("claude-opus-5-5-low", Some(Effort::Max)), "claude-opus-5-5-max");
    assert_eq!(with_effort("gemini-4-carbon", Some(Effort::Max)), "gemini-4-carbon");

    // The end of an unlisted name can be part of the name.
    assert_eq!(split_effort("qwen_cloud::qwen3.8-max"), ("qwen_cloud::qwen3.8-max", None));
    assert!(efforts("ollama::qwen3-coder:30b").is_empty());
    assert_eq!(with_effort("ollama::qwen3-coder:30b", Some(Effort::High)), "ollama::qwen3-coder:30b");
}
