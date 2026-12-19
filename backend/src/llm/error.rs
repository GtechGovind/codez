//! What can go wrong with a request, and what to do about it.

use std::fmt;

use genai::Error;
use serde_json::Value;

use super::model::{provider_name, without_effort, without_provider};

#[derive(Debug)]
pub struct AiError {
    pub kind: ErrorKind,
    message: String,
    /// How long the provider asked to wait before trying again, in seconds.
    pub retry_after_s: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErrorKind {
    /// May work if sent again: network, rate limit, server error.
    Temporary,
    /// The provider does not accept the content of the request.
    Refused,
    /// Will not work without a change, such as a wrong key.
    Permanent,
}

impl AiError {
    pub(super) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), retry_after_s: None }
    }

    /// The error of a request to `model`, with a clear message if the provider does not know that model.
    pub(super) fn of_request(error: Error, model: &str) -> Self {
        if !is_unknown_model(&error, without_provider(without_effort(model))) {
            return Self::from(error);
        }
        let (provider, model) = (provider_name(model), without_provider(without_effort(model)));
        let advice = format!("The model \"{model}\" does not exist at {provider}. Pick another model.");
        Self::new(ErrorKind::Permanent, advice)
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AiError {}

impl From<Error> for AiError {
    fn from(error: Error) -> Self {
        match error {
            Error::HttpError { status, body, headers, .. } => {
                let kind = match status.as_u16() {
                    400 | 413 | 422 => ErrorKind::Refused,
                    408 | 409 | 429 | 500.. => ErrorKind::Temporary,
                    _ => ErrorKind::Permanent,
                };
                let header = |name| {
                    headers.get(name).and_then(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
                };
                let retry_after_s =
                    header("retry-after").or_else(|| header("retry-after-ms").map(|ms| ms.div_ceil(1000)));
                Self { retry_after_s, ..Self::new(kind, format!("HTTP {status}: {body}")) }
            }
            // While streaming, genai wraps the real error.
            Error::WebStream { error, cause, .. } => match error.downcast::<Error>() {
                Ok(inner) => Self::from(*inner),
                Err(_) => Self::new(ErrorKind::Temporary, format!("connection problem: {cause}")),
            },
            // The provider reported a problem in the middle of a reply.
            Error::ChatResponse { body, .. } => Self::new(ErrorKind::Temporary, body.to_string()),
            Error::Resolver {
                resolver_error: genai::resolver::Error::ApiKeyEnvNotFound { env_name },
                ..
            } => Self::new(ErrorKind::Permanent, format!("no API key: save one, or set {env_name}")),
            other => Self::new(ErrorKind::Permanent, other.to_string()),
        }
    }
}

/// Whether the provider says that there is no such model. A 404 alone is not enough: a wrong endpoint
/// gives one too. The providers answer:
///
/// - Anthropic: 404, `{"error": {"type": "not_found_error", "message": "model: <name>"}}`
/// - OpenAI: 404 or 400, `{"error": {"code": "model_not_found", "message": ...}}`
/// - Gemini: 404, `{"error": {"status": "NOT_FOUND", "message": "models/<name> is not found ..."}}`
/// - Ollama: 404, `{"error": "model '<name>' not found"}`
fn is_unknown_model(error: &Error, model: &str) -> bool {
    match error {
        Error::HttpError { status, body, .. } => {
            let Ok(body) = serde_json::from_str::<Value>(body) else { return false };
            // Gemini puts the error in a list while streaming.
            let error = &body.get(0).unwrap_or(&body)["error"];
            let message = error["message"].as_str().or(error.as_str()).unwrap_or_default();
            let names_model = message.contains(model) && !message.contains("://");
            error["code"] == "model_not_found" || (status.as_u16() == 404 && names_model)
        }
        // While streaming, genai wraps the real error.
        Error::WebStream { error, .. } => {
            error.downcast_ref::<Error>().is_some_and(|error| is_unknown_model(error, model))
        }
        _ => false,
    }
}
