//! Story F2: get started in three steps.

mod support;

use std::{collections::HashMap, fs, path::Path};

use codez_app::{
    app::{AppState, Route},
    bridge::Bridge,
    features::onboarding::state::{PickedFolder, first_model, key_to_save},
    models::{self, ANTHROPIC, GEMINI, OLLAMA, OPENAI, OTHER_PROVIDERS},
    preferences::Preferences,
};
use codez_backend::{
    Backend,
    domain::{ModelInfo, ModelList, Settings},
};
use support::test_keys;
use tempfile::tempdir;
use tokio::runtime::Runtime;

/// The screen the app starts with.
fn first_route(home: &Path) -> Route {
    let tokio = Runtime::new().unwrap();
    let bridge = Bridge::new(Backend::new(home, test_keys("onboarding")), tokio.handle().clone());
    AppState::new(home.into(), bridge).route
}

#[test]
fn first_run_shows_welcome() {
    let home = tempdir().unwrap();
    assert_eq!(first_route(home.path()), Route::Onboarding);
}

#[test]
fn later_runs_skip_welcome() {
    let home = tempdir().unwrap();
    Preferences { onboarded: true, ..Preferences::default() }.save(home.path()).unwrap();
    assert_eq!(first_route(home.path()), Route::Session);
}

/// Only an empty key is known to be wrong: the backend cannot test a key yet.
#[test]
fn a_wrong_key_is_not_saved() {
    let home = tempdir().unwrap();
    let backend = Backend::new(home.path(), test_keys("onboarding"));

    for empty in ["", "  \n"] {
        let error = key_to_save(ANTHROPIC, empty, false).unwrap_err();
        assert_eq!(error.to_string(), "Paste your Anthropic API key first.");
        assert!(backend.set_api_key(ANTHROPIC.key_model, empty).is_err(), "the backend refuses it too");
    }
    assert!(!backend.has_api_key(ANTHROPIC.key_model).unwrap());
}

#[test]
fn a_connected_provider_needs_no_new_key() {
    assert_eq!(key_to_save(OPENAI, "", true).unwrap(), None);
    assert_eq!(key_to_save(OPENAI, " new-key ", true).unwrap(), Some("new-key"));
    assert_eq!(key_to_save(OLLAMA, "", true).unwrap(), None);
    assert!(key_to_save(OLLAMA, "", false).is_err(), "Ollama does not run");
}

#[test]
fn the_first_model_of_the_provider_is_used() {
    assert_eq!(first_model(ANTHROPIC, None).as_deref(), Some("claude-opus-5-5"));
    assert!(first_model(OPENAI, None).is_some());
    assert!(first_model(GEMINI, None).is_some());

    let installed = ["qwen3-coder:30b".to_owned(), "other".to_owned()];
    assert_eq!(first_model(OLLAMA, Some(&installed)).as_deref(), Some("ollama::qwen3-coder:30b"));
    assert_eq!(first_model(OLLAMA, Some(&[])), None);

    let model = |installed: &[&str]| {
        let installed: Vec<String> = installed.iter().map(|name| name.to_string()).collect();
        first_model(OLLAMA, Some(&installed))
    };
    let coder = model(&["nomic-embed-text", "llama3.2", "qwen2.5-coder:7b"]);
    assert_eq!(coder.as_deref(), Some("ollama::qwen2.5-coder:7b"), "a model for code first");
    assert_eq!(model(&["nomic-embed-text", "llama3.2"]).as_deref(), Some("ollama::llama3.2"));
    assert_eq!(model(&["nomic-embed-text"]).as_deref(), Some("ollama::nomic-embed-text"));
}

#[test]
fn a_provider_with_unknown_models_starts_with_one_of_its_list() {
    let open_router = OTHER_PROVIDERS.into_iter().find(|provider| provider.id == "open_router").unwrap();
    let show = |ids: &[&str]| {
        let models = ids.iter().map(|id| ModelInfo { id: (*id).into(), ..ModelInfo::default() }).collect();
        let list = ModelList { models, loaded_at: 1 };
        models::set_groups(&Settings::default(), &HashMap::from([("open_router".into(), list)]), None);
    };
    models::set_groups(&Settings::default(), &HashMap::new(), None);
    assert_eq!(first_model(open_router, None), None, "not loaded yet");
    show(&["maker/new", "openrouter/auto"]);
    assert_eq!(first_model(open_router, None).as_deref(), Some("open_router::openrouter/auto"));
    show(&["maker/new", "maker/old"]);
    assert_eq!(first_model(open_router, None).as_deref(), Some("open_router::maker/new"));
}

#[test]
fn a_picked_folder_says_what_is_in_it() {
    let folder = tempdir().unwrap();
    fs::create_dir(folder.path().join(".git")).unwrap();
    let file = folder.path().join("Cargo.toml");
    fs::write(&file, "").unwrap();

    let picked = PickedFolder::new(folder.path()).unwrap();
    assert_eq!(picked.detail, format!("{} · Rust · git", folder.path().display()));
    assert_eq!(PickedFolder::new(&file), None, "a file is not a folder");
}
