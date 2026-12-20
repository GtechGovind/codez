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
    /// The agent shows a plan and waits for the user's OK before it changes files.
    pub plan_first: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            model: "claude-opus-5-5".into(),
            endpoint: None,
            bash_path: None,
            command_timeout_s: 120,
            output_limit: 16_000,
            plan_first: true,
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
        Ok(())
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
            bash_path: self.bash_path,
            command_timeout_s: match self.command_timeout_s {
                0 => default.command_timeout_s,
                seconds => seconds,
            },
            output_limit: match self.output_limit {
                0 => default.output_limit,
                bytes => bytes,
            },
            plan_first: self.plan_first,
        }
    }
}

fn is_model(model: &str) -> bool {
    !model.trim().is_empty()
}

fn is_web_address(endpoint: &str) -> bool {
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
            bash_path: None,
            command_timeout_s: 0,
            output_limit: 0,
            plan_first: true,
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
