//! What can go wrong with a request, and what to do about it.

use std::{borrow::Cow, fmt};

use genai::Error;
use serde_json::{Value, json};

use super::model::{provider_name, without_effort, without_provider};

#[derive(Debug)]
pub struct AiError {
    pub kind: ErrorKind,
    message: String,
    /// How long the provider asked to wait before trying again, in seconds.
    pub retry_after_s: Option<u64>,
    /// The longest reply that the user's credit still pays for, in tokens, if the provider says it.
    pub affordable: Option<u32>,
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
        Self { kind, message: message.into(), retry_after_s: None, affordable: None }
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
                    // OpenRouter: `Rate limit exceeded: free-models-per-day`. Seconds later it is the same.
                    429 if body.contains("per-day") => ErrorKind::Permanent,
                    408 | 409 | 429 | 500.. => ErrorKind::Temporary,
                    _ => ErrorKind::Permanent,
                };
                let header = |name| {
                    headers.get(name).and_then(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
                };
                let retry_after_s =
                    header("retry-after").or_else(|| header("retry-after-ms").map(|ms| ms.div_ceil(1000)));
                let affordable = (status.as_u16() == 402).then(|| affordable(&body)).flatten();
                Self {
                    retry_after_s,
                    affordable,
                    ..Self::new(kind, format!("HTTP {status}: {}", own_reason(&body)))
                }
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

/// OpenRouter passes on what another company answered, and says only `Provider returned error` itself. The
/// reason stands in `metadata.raw`, next to a copy of the files that were sent, which can be very long.
fn own_reason(body: &str) -> Cow<'_, str> {
    let reason = || {
        let error = &serde_json::from_str::<Value>(body).ok()?["error"];
        let raw = error["metadata"]["raw"].as_str()?.trim();
        let inner = serde_json::from_str::<Value>(raw).ok();
        let reason = match &inner {
            Some(inner) => [&inner["error"]["message"], &inner["error"], &inner["message"], &inner["detail"]]
                .into_iter()
                .find_map(Value::as_str)
                .or(error["message"].as_str())?,
            None => raw,
        };
        let reason = match error["metadata"]["provider_name"].as_str() {
            Some(name) if !reason.is_empty() => format!("{name} says: {reason}"),
            _ => error["message"].as_str()?.to_owned(),
        };
        Some(json!({ "error": { "message": reason } }).to_string())
    };
    reason().map_or(Cow::Borrowed(body), Cow::Owned)
}

/// OpenRouter holds back the price of the longest reply before it starts one. If the credit is too small for
/// that, it says what would fit: `You requested up to 131072 tokens, but can only afford 27586.`
fn affordable(body: &str) -> Option<u32> {
    let (_, rest) = body.split_once("can only afford ")?;
    rest.split(|letter: char| !letter.is_ascii_digit()).next()?.parse().ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_of_the_company_behind_openrouter_is_kept() {
        let body = |raw: &str| {
            let metadata =
                json!({ "raw": raw, "provider_name": "Nvidia", "file_annotations": ["very long"] });
            json!({ "error": { "message": "Provider returned error", "metadata": metadata } }).to_string()
        };
        let busy = r#"{"error":{"message":"Nvidia says: busy"}}"#;
        assert_eq!(own_reason(&body(r#"{"error":{"message":"busy"}}"#)), busy);
        assert_eq!(own_reason(&body("busy")), busy);
        let own = r#"{"error":{"message":"bad key"}}"#;
        assert_eq!(own_reason(own), own);
        assert_eq!(own_reason("<html>"), "<html>");
    }
}
