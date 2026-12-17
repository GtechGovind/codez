//! What the AI can do on this computer. Each tool is one file.
//!
//! To add a tool: write its file, then add it to [`Tools::specs`] and [`Tools::run`].

pub mod bash;

use std::path::Path;

use anyhow::Result;
use serde_json::Value;

use crate::domain::{Settings, ToolCall};
use bash::Bash;

/// How a tool is described to the AI.
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the input.
    pub input: Value,
}

pub struct Tools {
    bash: Bash,
}

impl Tools {
    pub fn new(folder: &Path, settings: &Settings) -> Result<Self> {
        Ok(Self { bash: Bash::new(folder, settings)? })
    }

    pub fn specs() -> Vec<ToolSpec> {
        vec![bash::spec()]
    }

    /// Runs a tool and returns the text for the AI. A problem is also text, so the AI can react to it.
    pub async fn run(&self, call: &ToolCall, output_file: &Path) -> String {
        let result = match call.tool.as_str() {
            "bash" => self.bash.call(&call.input, output_file).await,
            other => return format!("There is no tool named {other:?}. Use bash."),
        };
        result.unwrap_or_else(|error| format!("The tool could not run: {error:#}"))
    }
}
