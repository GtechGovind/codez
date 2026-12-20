//! The list of providers and models fits the backend.

use std::collections::HashMap;

use codez_app::models::{self, Effort, MODELS, efforts, split_effort, with_effort};
use codez_backend::domain::{CustomProvider, ModelInfo, ModelList, Settings};

#[test]
fn the_backend_knows_every_provider() {
    for provider in models::known_providers() {
        assert_eq!(models::provider_of(provider.key_model), Some(provider), "{}", provider.name);
    }
}

#[test]
fn every_listed_model_has_a_provider() {
    for model in MODELS {
        assert_eq!(models::provider_of(model.name), Some(model.provider), "{}", model.name);
    }
}

#[test]
fn a_model_has_a_short_label() {
    assert_eq!(models::label("claude-sonnet-5-5"), "Sonnet 5.5");
    assert_eq!(models::label("ollama::qwen3-coder:30b"), "qwen3-coder:30b");
}

#[test]
fn the_composer_shows_the_name_without_maker_and_free() {
    let info = |id: &str, name: &str, is_free| ModelInfo {
        id: id.into(),
        name: Some(name.into()),
        is_free,
        ..ModelInfo::default()
    };
    let list = vec![
        info("nvidia/nemo:free", "NVIDIA: Nemo (free)", true),
        info("openrouter/auto", "Auto Router", false),
    ];
    let lists = HashMap::from([("open_router".into(), ModelList { models: list, loaded_at: 1 })]);
    models::set_groups(&Settings::default(), &lists, None);
    assert_eq!(models::short_label("open_router::nvidia/nemo:free"), "Nemo");
    assert_eq!(models::short_label("open_router::openrouter/auto"), "Auto Router");
    assert_eq!(models::short_label("claude-sonnet-5-5"), "Sonnet 5.5");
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
            assert_eq!(models::find(&name), Some(*model));
            assert_eq!(models::label(&name), model.label);
            assert_eq!(models::provider_of(&name), Some(model.provider), "{name}");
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

fn list(ids: &[&str]) -> ModelList {
    let info =
        |id: &&str| ModelInfo { id: (*id).into(), context_window: Some(500_000), ..ModelInfo::default() };
    ModelList { models: ids.iter().map(info).collect(), loaded_at: 1 }
}

/// The names that the picker shows of one provider.
fn shown(provider: &str) -> Vec<&'static str> {
    let groups = models::groups();
    let group = groups.iter().find(|group| group.provider.id == provider).expect("the provider is there");
    group.shown_models().map(|model| model.name).collect()
}

#[test]
fn loaded_models_take_the_place_of_the_known_ones() {
    let mut settings = Settings::default();
    let loaded = HashMap::from([
        ("open_router".to_owned(), list(&["qwen/qwen4-max", "x-ai/grok-5"])),
        ("openai".to_owned(), list(&["gpt-9", "gpt-6.2-sol"])),
    ]);
    models::set_groups(&settings, &loaded, None);
    assert_eq!(shown("open_router"), ["open_router::qwen/qwen4-max", "open_router::x-ai/grok-5"]);
    assert_eq!(shown("openai"), ["gpt-6.2-sol", "gpt-9"], "the well known ones come first");
    assert_eq!(shown("anthropic").len(), 4, "its list was not loaded");

    let grok = models::find("open_router::x-ai/grok-5").unwrap();
    assert_eq!(
        (grok.label, grok.provider.name, grok.context_window),
        ("x-ai/grok-5", "OpenRouter", Some(500_000))
    );
    assert_eq!(models::label("gpt-6.2-sol-high"), "GPT-6.2 Sol", "it keeps its short label");
    assert!(efforts("open_router::qwen/qwen4-max").is_empty());
    assert_eq!(models::sees_pictures("gpt-9"), None, "that is not known");

    settings.chosen_models.insert("open_router".into(), vec!["x-ai/grok-5".into()]);
    models::set_groups(&settings, &loaded, None);
    assert_eq!(shown("open_router"), ["open_router::x-ai/grok-5"]);

    settings.chosen_models.insert("open_router".into(), vec!["gone".into()]);
    models::set_groups(&settings, &loaded, None);
    assert_eq!(shown("open_router").len(), 2, "no empty list when the chosen ones are gone");
}

#[test]
fn a_custom_provider_shows_only_the_chosen_models() {
    let custom = CustomProvider {
        id: "custom.office".into(),
        name: "Office".into(),
        address: "https://llm.example.com/v1".into(),
        models_url: "https://llm.example.com/v1/models".into(),
        models: vec!["b".into(), "typed".into()],
    };
    let settings = Settings { custom_providers: vec![custom], ..Settings::default() };
    let loaded = HashMap::from([("custom.office".to_owned(), list(&["a", "b", "c"]))]);
    models::set_groups(&settings, &loaded, None);

    assert_eq!(shown("custom.office"), ["custom.office::b", "custom.office::typed"]);
    let provider = models::provider_of("custom.office::b").unwrap();
    assert_eq!((provider.name, provider.is_custom()), ("Office", true));
    assert_eq!(models::label("custom.office::b"), "b");

    models::set_groups(&Settings::default(), &HashMap::new(), None);
    assert_eq!(models::provider_of("custom.office::b"), None, "it was removed");
}
