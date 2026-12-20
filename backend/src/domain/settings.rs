use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::CustomProvider;

/// What the user can change. A field missing from the file gets its default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Selects the provider too: `claude-opus-5-5`, `gpt-6-sol`, `gemini-4-carbon`, `groq::<model>`,
    /// `open_router::<model>`, `ollama::<model>`, or `<id>::<model>` for a [`CustomProvider`]. An ending
    /// such as `-high` sets how much the AI thinks, for Anthropic, OpenAI and Gemini.
    pub model: String,
    /// From before there were custom providers, and no longer offered. Replaces the address of every other
    /// provider, such as with `http://localhost:8000/v1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// The providers that the user added.
    pub custom_providers: Vec<CustomProvider>,
    /// The models that the user chose from a provider that Codez knows, by its id. Without an entry, all of
    /// its models can be picked.
    pub chosen_models: BTreeMap<String, Vec<String>>,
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
            custom_providers: Vec::new(),
            chosen_models: BTreeMap::new(),
            bash_path: None,
            command_timeout_s: 120,
            output_limit: 16_000,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        ensure!(is_model(&self.model), "choose a model");
        ensure!(self.command_timeout_s > 0, "the command timeout must be at least 1 second");
        ensure!(self.output_limit > 0, "the output limit must be at least 1 byte");
        if let Some(endpoint) = &self.endpoint {
            ensure!(is_web_address(endpoint), "the endpoint must start with http:// or https://");
        }
        for (index, provider) in self.custom_providers.iter().enumerate() {
            provider.check()?;
            let is_twice = self.custom_providers[..index].iter().any(|other| other.id == provider.id);
            ensure!(!is_twice, "two providers have the id {}", provider.id);
        }
        Ok(())
    }

    pub fn custom_provider(&self, id: &str) -> Option<&CustomProvider> {
        self.custom_providers.iter().find(|provider| provider.id == id)
    }

    /// The same settings, with the default for each value that [`Settings::check`] refuses, such as one
    /// written by hand in the file. A wrong endpoint is kept: without it, the requests and the key would go
    /// to the provider's public address instead of the user's own server. A task refuses it with
    /// [`Settings::check`], and Settings shows it so that it can be fixed.
    pub fn or_defaults(self) -> Self {
        let default = Self::default();
        Self {
            model: if is_model(&self.model) { self.model } else { default.model },
            endpoint: self.endpoint,
            custom_providers: self.custom_providers,
            chosen_models: self.chosen_models,
            bash_path: self.bash_path,
            command_timeout_s: match self.command_timeout_s {
                0 => default.command_timeout_s,
                seconds => seconds,
            },
            output_limit: match self.output_limit {
                0 => default.output_limit,
                bytes => bytes,
            },
        }
    }
}

fn is_model(model: &str) -> bool {
    !model.trim().is_empty()
}

pub(super) fn is_web_address(endpoint: &str) -> bool {
    endpoint.starts_with("http://") || endpoint.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_that_are_refused_get_their_default() {
        let wrong = Settings {
            model: " ".into(),
            endpoint: None,
            custom_providers: Vec::new(),
            chosen_models: BTreeMap::new(),
            bash_path: None,
            command_timeout_s: 0,
            output_limit: 0,
        };
        assert_eq!(wrong.or_defaults(), Settings::default());
        let good =
            Settings { command_timeout_s: 5, endpoint: Some("http://a/v1".into()), ..Settings::default() };
        assert_eq!(good.clone().or_defaults(), good);
    }

    #[test]
    fn a_wrong_endpoint_is_kept_and_refused() {
        let wrong = Settings { endpoint: Some("localhost:8000/v1".into()), ..Settings::default() };
        let read = wrong.clone().or_defaults();
        assert_eq!(read, wrong);
        assert!(read.check().unwrap_err().to_string().contains("http://"));
    }
}
