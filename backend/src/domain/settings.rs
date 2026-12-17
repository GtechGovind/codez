use std::path::PathBuf;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

/// What the user can change. A field missing from the file gets its default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Selects the provider too: `claude-opus-5-5`, `gpt-6-sol`, `gemini-4-carbon`, `groq::<model>`,
    /// `ollama::<model>`. An ending such as `-high` sets how much the AI thinks, but not for Ollama.
    pub model: String,
    /// Replaces the provider's own address, for a gateway or a local server. Includes the version, such
    /// as `http://localhost:8000/v1`.
    pub endpoint: Option<String>,
    /// The bash program. Found automatically if not set.
    pub bash_path: Option<PathBuf>,
    /// For commands where the AI does not set a time limit.
    pub command_timeout_s: u64,
    /// How many bytes of a command's output the AI sees.
    pub output_limit: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: "claude-opus-5-5".into(),
            endpoint: None,
            bash_path: None,
            command_timeout_s: 120,
            output_limit: 40_000,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        ensure!(!self.model.trim().is_empty(), "choose a model");
        ensure!(self.command_timeout_s > 0, "the command timeout must be at least 1 second");
        ensure!(self.output_limit > 0, "the output limit must be at least 1 byte");
        if let Some(endpoint) = &self.endpoint {
            let is_web_address = endpoint.starts_with("http://") || endpoint.starts_with("https://");
            ensure!(is_web_address, "the endpoint must start with http:// or https://");
        }
        Ok(())
    }
}
