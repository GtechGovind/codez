//! Story F8: pick a model.

use codez_app::{
    features::model_picker::state::{Access, Choice, choices, highlighted},
    models::{OPENAI, Provider},
};

const CURRENT: &str = "claude-sonnet-5-5";

fn find(search: &str, access: impl Fn(Provider) -> Access) -> Vec<Choice> {
    choices(search, CURRENT, &["qwen3-coder:30b".into()], access)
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

    assert_eq!(labels(all.iter().filter(|choice| choice.is_current)), ["Sonnet 5.5"]);
    assert_eq!(highlighted(&all, None, ""), 1, "the current model");
    assert_eq!(highlighted(&all, Some("gpt-6.2-sol"), ""), 5, "the arrow keys moved there");
}

#[test]
fn a_current_model_we_do_not_list_is_shown_too() {
    let all = choices("", "groq::some-model", &[], ready);
    assert_eq!((all[0].label.as_str(), all[0].detail.as_str()), ("some-model", "Groq"));
    assert!(all[0].is_current);
}

#[test]
fn typing_filters_models() {
    let found = find("qwen", ready);
    assert_eq!(labels(&found), ["qwen3-coder:30b", "Use “qwen”"]);
    assert_eq!(found[1].name, "qwen");
    assert_eq!(highlighted(&found, None, "qwen"), 0);

    assert_eq!(labels(&find("OPENAI sol", ready))[0], "GPT-6.2 Sol");
    assert_eq!(labels(&find(" gpt-6.2-sol ", ready)), ["GPT-6.2 Sol"], "it has that name already");
    assert_eq!(labels(&find("groq::any-model", ready)), ["Use “groq::any-model”"]);
}

#[test]
fn broken_provider_is_greyed() {
    let access = |provider| if provider == OPENAI { Access::KeyRejected } else { Access::Ready };
    let all = find("", access);
    let broken: Vec<_> = all.iter().filter(|choice| choice.is_broken).collect();
    assert_eq!(labels(broken.iter().copied()), ["GPT-6.2 Astra", "GPT-6.2 Sol"]);
    assert!(broken.iter().all(|choice| choice.detail == "OpenAI · key needs fixing"));

    let found = find("gpt", access);
    assert_eq!(highlighted(&found, None, "gpt"), 2, "Enter uses the typed name, not a broken model");

    let no_key = find("gemini", |_| Access::NoKey);
    assert_eq!(no_key[0].detail, "Gemini · needs a key");
    assert!(no_key[0].is_broken);
}
