//! Story F13: handle problems clearly.

use std::{
    collections::HashSet,
    fs,
    time::{Duration, Instant},
};

use codez_app::{
    app::{AppState, Overlay},
    bridge::Bridge,
    features::states::state::Problem,
};
use codez_backend::{Backend, keys::Keys};
use tempfile::{TempDir, tempdir};
use tokio::runtime::Runtime;

/// An app on Home, in a folder that exists, with a key for Anthropic.
fn working_app() -> (AppState, TempDir) {
    let home = tempdir().unwrap();
    let tokio = Runtime::new().unwrap();
    let backend = Backend::new(home.path(), Keys::new("codez-test-states"));
    let mut app = AppState::new(home.path().into(), Bridge::new(backend, tokio.handle().clone()));
    app.preferences.folder = Some(home.path().into());
    app.connected = Some(HashSet::from(["anthropic"]));
    (app, home)
}

fn problem(app: &AppState) -> Option<Problem> {
    Problem::of(app, Instant::now())
}

#[test]
fn ollama_down_state() {
    let (mut app, _home) = working_app();
    assert_eq!(problem(&app), None);

    app.settings.model = "ollama::qwen3-coder:30b".into();
    assert_eq!(problem(&app), Some(Problem::OllamaDown));
    app.overlay = Some(Overlay::ModelPicker);
    assert_eq!(problem(&app), None, "the user can pick another model");
    app.overlay = None;
    app.connected = None;
    assert_eq!(problem(&app), None, "not checked yet");

    app.connected = Some(HashSet::new());
    app.ollama_models = Some(vec!["qwen3-coder:30b".into()]);
    assert_eq!(problem(&app), None, "Ollama needs no key");
}

#[test]
fn no_model_state() {
    let (mut app, _home) = working_app();
    app.connected = Some(HashSet::new());
    assert_eq!(problem(&app), Some(Problem::NoModel));

    app.current = Some("open".into());
    assert_eq!(problem(&app), None, "an open session stays readable");
}

#[test]
fn folder_gone_state() {
    let (mut app, home) = working_app();
    let gone = home.path().join("old-site");
    app.preferences.folder = Some(gone.clone());
    assert_eq!(problem(&app), Some(Problem::FolderGone(gone.clone())));

    fs::create_dir(&gone).unwrap();
    let later = Instant::now() + Duration::from_secs(2);
    assert_eq!(Problem::of(&app, later), None, "it is back");
}

#[test]
fn skeleton_waits_300_ms() {
    let (mut app, _home) = working_app();
    let start = Instant::now();
    app.current = Some("slow".into());
    app.loading_since = Some(start);

    let after = |ms| Problem::of(&app, start + Duration::from_millis(ms));
    assert_eq!(after(0), None);
    assert_eq!(after(299), None);
    assert_eq!(after(300), Some(Problem::Loading));
}
