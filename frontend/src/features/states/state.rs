//! What is in the way of working, found out from the state of the app. No GPUI here.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{
    app::{AppState, Overlay},
    models,
};

/// Faster than this, a skeleton would only flicker.
pub const SKELETON_DELAY: Duration = Duration::from_millis(300);
/// How long we trust the last look at a folder, so that not every redraw asks the disk.
const FOLDER_CHECK_AGE: Duration = Duration::from_secs(1);

/// What is shown in the place of the session.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// A session takes long to open.
    Loading,
    NoModel,
    /// The chosen model runs in Ollama, and Ollama does not.
    OllamaDown,
    FolderGone(PathBuf),
}

impl Problem {
    pub fn of(app: &AppState, now: Instant) -> Option<Self> {
        if app.current.is_some() {
            return is_loading_slowly(app, now).then_some(Self::Loading);
        }
        // The model picker is part of Home, and another model may be the way out.
        if app.overlay == Some(Overlay::ModelPicker) {
            return None;
        }
        Self::of_model(app).or_else(|| {
            let folder = app.folder().filter(|folder| !folder_exists(folder, now))?;
            Some(Self::FolderGone(folder.into()))
        })
    }

    fn of_model(app: &AppState) -> Option<Self> {
        // `None` until the providers were checked.
        let connected = app.connected.as_ref()?;
        let runs_ollama = app.ollama_models.is_some();
        if models::provider_of(app.model()) == Some(models::OLLAMA) {
            // With an endpoint in the settings, the model is somewhere else.
            let is_down = !runs_ollama && app.settings.endpoint.is_none();
            return is_down.then_some(Self::OllamaDown);
        }
        let has_custom = !app.settings.custom_providers.is_empty();
        (connected.is_empty() && !runs_ollama && !has_custom).then_some(Self::NoModel)
    }
}

/// A session that is read again while it is on screen stays there.
fn is_loading_slowly(app: &AppState, now: Instant) -> bool {
    let waited = app.loading_since.map(|since| now.saturating_duration_since(since));
    app.session().is_none() && waited.is_some_and(|waited| waited >= SKELETON_DELAY)
}

struct FolderCheck {
    folder: PathBuf,
    at: Instant,
    exists: bool,
}

thread_local! {
    static LAST_CHECK: RefCell<Option<FolderCheck>> = const { RefCell::new(None) };
}

fn folder_exists(folder: &Path, now: Instant) -> bool {
    LAST_CHECK.with_borrow_mut(|last| {
        let is_fresh = |check: &&FolderCheck| {
            check.folder == folder && now.saturating_duration_since(check.at) < FOLDER_CHECK_AGE
        };
        if let Some(check) = last.as_ref().filter(is_fresh) {
            return check.exists;
        }
        let exists = folder.is_dir();
        *last = Some(FolderCheck { folder: folder.into(), at: now, exists });
        exists
    })
}
