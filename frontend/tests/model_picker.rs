//! Story F8: pick a model.

use std::collections::HashMap;

use codez_app::{
    features::model_picker::state::{Access, Choice, choices, columns, highlighted},
    models::{self, ANTHROPIC, OLLAMA, OPENAI, Provider},
};
use codez_backend::domain::{ModelInfo, ModelList, Settings};

const CURRENT: &str = "claude-sonnet-5-5";

fn find(search: &str, access: impl Fn(Provider) -> Access) -> Vec<Choice> {
    models::set_groups(&Settings::default(), &HashMap::new(), Some(&["qwen3-coder:30b".into()]));
    choices(search, CURRENT, access)
}

fn ready(_: Provider) -> Access {
    Access::Ready
}

fn labels<'a>(choices: impl IntoIterator<Item = &'a Choice>) -> Vec<&'a str> {
    choices.into_iter().map(|choice| choice.label.as_str()).collect()
}

#[test]
fn picker_shows_models() {
    let all = find("", ready);
    let expected = [
        "Opus 5.5",
        "Sonnet 5.5",
        "Haiku 5.5",
        "Fable 5.2",
        "GPT-6.2 Astra",
        "GPT-6.2 Sol",
        "Gemini 4 Neon",
        "Gemini 4 Carbon",
        "qwen3-coder:30b",
    ];
    assert_eq!(labels(&all), expected);
    assert_eq!(all[1].detail, "Anthropic · fast and cheaper");
    assert_eq!(all[8].name, "ollama::qwen3-coder:30b");
    assert_eq!(all[8].detail, "Ollama · runs on this computer, free");
    assert_eq!((all[0].window.as_deref(), all[8].window.as_deref()), (Some("1M"), None));

    assert_eq!(labels(all.iter().filter(|choice| choice.is_current)), ["Sonnet 5.5"]);
    assert_eq!(highlighted(&all, None, ""), 1, "the current model");
    assert_eq!(highlighted(&all, Some("gpt-6.2-sol"), ""), 5, "the arrow keys moved there");
}

#[test]
fn a_current_model_we_do_not_list_is_shown_too() {
    let all = choices("", "groq::some-model", ready);
    assert_eq!((all[0].label.as_str(), all[0].detail.as_str()), ("some-model", "Groq · not in the list"));
    assert!(all[0].is_current);

    let unknown = choices("", "sonnet", ready);
    assert_eq!(unknown[0].detail, "Unknown provider · not in the list");
}

#[test]
fn the_effort_does_not_change_the_list() {
    let all = choices("", "claude-sonnet-5-5-high", ready);
    assert_eq!(labels(all.iter().filter(|choice| choice.is_current)), ["Sonnet 5.5"]);
    assert_eq!(labels(&find("claude-opus-5-5-max", ready)), ["Opus 5.5"]);
}

#[test]
fn typing_filters_models() {
    assert_eq!(labels(&find("qwen", ready)), ["qwen3-coder:30b"]);
    assert_eq!(labels(&find("sonnet", ready)), ["Sonnet 5.5"]);
    assert_eq!(labels(&find("OPENAI sol", ready)), ["GPT-6.2 Sol"]);
    assert_eq!(labels(&find(" gpt-6.2-sol ", ready)), ["GPT-6.2 Sol"]);
}

#[test]
fn a_name_that_is_not_in_the_list_is_offered_with_its_provider() {
    let found = find("groq::any-model", ready);
    assert_eq!(labels(&found), ["Use the model name “groq::any-model”"]);
    assert_eq!(found[0].name, "groq::any-model");
    assert_eq!(found[0].detail, "Groq · not in the list");
    assert_eq!(find("claude-opus-4-8", ready)[0].detail, "Anthropic · not in the list");
    assert_eq!(find("ollama::mistral", ready)[0].detail, "Ollama · not in the list");

    for unknown in ["mistral-large", "claude::", "groq::", "two words", "nobody::model"] {
        assert!(find(unknown, ready).is_empty(), "{unknown}: its provider is not known");
    }
    let no_key = find("groq::any-model", |_| Access::NoKey);
    assert_eq!((no_key[0].detail.as_str(), no_key[0].is_broken), ("Groq · needs a key", true));
}

#[test]
fn broken_provider_is_greyed() {
    let access = |provider| if provider == OPENAI { Access::KeyRejected } else { Access::Ready };
    let all = find("", access);
    let broken: Vec<_> = all.iter().filter(|choice| choice.is_broken).collect();
    assert_eq!(labels(broken.iter().copied()), ["GPT-6.2 Astra", "GPT-6.2 Sol"]);
    assert!(broken.iter().all(|choice| choice.detail == "OpenAI · key needs fixing"));

    let found = find("gpt", access);
    assert_eq!(labels(&found), ["GPT-6.2 Astra", "GPT-6.2 Sol"], "no name is offered instead");

    let no_key = find("gemini", |_| Access::NoKey);
    assert_eq!(no_key[0].detail, "Gemini · needs a key");
    assert!(no_key[0].is_broken);
}

#[test]
fn the_left_side_lists_the_providers() {
    let access = |provider| match provider {
        ANTHROPIC => Access::Ready,
        OLLAMA => Access::NotRunning,
        _ => Access::NoKey,
    };
    let shown = |current: &str| -> Vec<(&str, String)> {
        columns(current, access).iter().map(|column| (column.provider.name, column.note())).collect()
    };
    let main =
        [("Anthropic", "4"), ("OpenAI", "No key"), ("Gemini", "No key")].map(|(a, b)| (a, b.to_owned()));
    assert_eq!(shown(CURRENT), main, "the others only when they can be used");
    assert!(shown("groq::any-model").contains(&("Groq", "No key".into())), "the one in use is always there");
    assert!(shown("ollama::mistral").contains(&("Ollama", "Off".into())));
}

#[test]
fn a_search_goes_through_every_loaded_model() {
    let names =
        (0..400).map(|number| ModelInfo { id: format!("maker/model-{number}"), ..ModelInfo::default() });
    let list = ModelList { models: names.collect(), loaded_at: 1 };
    models::set_groups(&Settings::default(), &HashMap::from([("open_router".into(), list)]), None);
    let found = choices("openrouter model-39", CURRENT, ready);
    assert_eq!(found.len(), 11, "39 and 390 to 399");
    assert_eq!(
        (found[0].name.as_str(), found[0].detail.as_str()),
        ("open_router::maker/model-39", "OpenRouter")
    );
}

#[test]
fn free_models_are_marked_and_found() {
    let info = |id: &str, is_free| ModelInfo { id: id.into(), is_free, ..ModelInfo::default() };
    let list = ModelList { models: vec![info("maker/paid", false), info("maker/gift", true)], loaded_at: 1 };
    models::set_groups(&Settings::default(), &HashMap::from([("open_router".into(), list)]), None);
    let found = choices("free", CURRENT, ready);
    assert_eq!(labels(&found), ["maker/gift"]);
    assert!(found[0].is_free);
}
