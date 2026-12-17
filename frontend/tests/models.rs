//! The list of providers and models fits the backend.

use codez_app::models::{self, MODELS};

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
