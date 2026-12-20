//! What the first three steps know, and their rules. No GPUI here.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::models::{self, Provider};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Welcome,
    ConnectModel,
    PickFolder,
}

impl Step {
    pub const ALL: [Self; 3] = [Self::Welcome, Self::ConnectModel, Self::PickFolder];
}

pub struct FirstTask {
    pub text: &'static str,
    /// What the user can expect of it.
    pub note: &'static str,
}

pub const FIRST_TASKS: [FirstTask; 2] = [
    FirstTask { text: "Explain how this project is laid out", note: "read-only" },
    FirstTask { text: "Run the tests and tell me what fails", note: "safe" },
];

/// OpenRouter chooses a model for each message. Its newest one, the first in the list, can be anything.
const OPEN_ROUTER_AUTO: &str = "open_router::openrouter/auto";

/// The folder of step 3.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedFolder {
    pub path: PathBuf,
    /// The path and what is in it: `F:\AI\Codez · Rust · git`.
    pub detail: String,
}

impl PickedFolder {
    /// `None` if it is not a folder, for example a dropped file.
    pub fn new(path: &Path) -> Option<Self> {
        const SIGNS: [(&str, &str); 5] = [
            ("Cargo.toml", "Rust"),
            ("package.json", "Node"),
            ("pyproject.toml", "Python"),
            ("go.mod", "Go"),
            (".git", "git"),
        ];
        if !path.is_dir() {
            return None;
        }
        let mut detail = path.display().to_string();
        for (_, name) in SIGNS.iter().filter(|(file, _)| path.join(file).exists()) {
            detail += &format!(" · {name}");
        }
        Some(Self { path: path.into(), detail })
    }
}

pub struct OnboardingState {
    pub step: Step,
    pub provider: Provider,
    /// The provider whose models are loading after Continue.
    pub connecting: Option<Provider>,
    /// Why step 2 cannot go on.
    pub error: Option<String>,
    pub folder: Option<PickedFolder>,
    /// `None`: the user writes the first task.
    pub task: Option<&'static str>,
}

impl OnboardingState {
    pub fn new(folder: Option<&Path>) -> Self {
        Self {
            step: Step::Welcome,
            provider: models::ANTHROPIC,
            connecting: None,
            error: None,
            folder: folder.and_then(PickedFolder::new),
            task: None,
        }
    }

    pub fn show(&mut self, step: Step) {
        self.step = step;
        self.connecting = None;
        self.error = None;
    }

    pub fn choose_provider(&mut self, provider: Provider) {
        self.provider = provider;
        self.connecting = None;
        self.error = None;
    }
}

/// The key to save before step 3. `None` if the provider already works without a new one.
pub fn key_to_save(provider: Provider, typed: &str, is_connected: bool) -> Result<Option<&str>> {
    if provider == models::OLLAMA {
        if !is_connected {
            bail!("Ollama isn't answering. Start it, then choose it again.");
        }
        return Ok(None);
    }
    let key = typed.trim();
    if key.is_empty() && !is_connected {
        bail!("Paste your {} API key first.", provider.name);
    }
    Ok(Some(key).filter(|key| !key.is_empty()))
}

/// The model a new user starts with. `None` if Ollama has no models, or if the list of a provider whose
/// models Codez does not know is not loaded.
pub fn first_model(provider: Provider, ollama_models: Option<&[String]>) -> Option<String> {
    if provider == models::OLLAMA {
        return first_ollama_model(ollama_models?).map(|name| format!("ollama::{name}"));
    }
    if let Some(model) = models::MODELS.iter().find(|model| model.provider == provider) {
        return Some(model.name.into());
    }
    let groups = models::groups();
    let group = groups.iter().find(|group| group.provider == provider)?;
    let chooses_itself = |model: &&models::Model| model.name == OPEN_ROUTER_AUTO;
    let model = group.shown_models().find(chooses_itself).or(group.shown_models().next())?;
    Some(model.name.into())
}

/// A model made for code first, then one that follows instructions. A model that only makes embeddings,
/// such as `nomic-embed-text`, cannot chat, so it is the last choice.
fn first_ollama_model(installed: &[String]) -> Option<&String> {
    let has = |name: &String, word: &str| name.to_lowercase().contains(word);
    let can_chat = |name: &&String| !has(name, "embed");
    let with = |word: &str| installed.iter().filter(can_chat).find(|name| has(name, word));
    with("coder")
        .or_else(|| with("instruct"))
        .or_else(|| installed.iter().find(can_chat))
        .or(installed.first())
}
