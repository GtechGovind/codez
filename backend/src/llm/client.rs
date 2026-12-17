//! Sends the transcript to an AI provider and reads the reply.
//!
//! This is the only file that uses the genai library. It translates between genai's types and ours.

use std::{fmt, time::Duration};

use futures::StreamExt;
use genai::{
    Client, ServiceTarget,
    adapter::AdapterKind,
    chat::{
        CacheControl, ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent, ContentPart, MessageContent,
        StopReason, StreamEnd, Tool, ToolCall as GenaiToolCall, ToolResponse,
    },
    resolver::{AuthData, Endpoint},
};
use serde_json::{Value, json};
use tokio::time::sleep;

use crate::{
    domain::{AssistantMessage, Event, Message, Settings, Tokens, ToolCall},
    tools::Tools,
};

/// Waits before each new try, in seconds.
const RETRY_WAITS: [u64; 5] = [1, 2, 4, 8, 16];
/// A connection that stays silent this long is treated as broken.
const SILENCE_LIMIT: Duration = Duration::from_secs(600);

pub struct AiClient {
    client: Client,
    model: String,
    is_claude: bool,
}

pub struct Reply {
    pub message: AssistantMessage,
    pub tokens: Tokens,
    /// The reply reached the provider's length limit before it was complete.
    pub cut_off: bool,
}

#[derive(Debug)]
pub struct AiError {
    pub kind: ErrorKind,
    message: String,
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

/// The provider a model belongs to, such as `anthropic` or `openai`. API keys are saved by this name.
pub fn provider_of(model: &str) -> Result<&'static str, AiError> {
    let kind = AdapterKind::from_model(model).map_err(AiError::from)?;
    Ok(match kind {
        // One company, two kinds of API, the same key.
        AdapterKind::OpenAIResp => AdapterKind::OpenAI.as_lower_str(),
        AdapterKind::GeminiIx => AdapterKind::Gemini.as_lower_str(),
        kind => kind.as_lower_str(),
    })
}

impl AiClient {
    /// Without an `api_key`, the provider's environment variable is used, such as `ANTHROPIC_API_KEY`.
    pub fn new(settings: &Settings, api_key: Option<String>) -> Result<Self, AiError> {
        let endpoint = settings.endpoint.as_ref().map(|endpoint| {
            // genai adds the rest of the path directly behind this.
            format!("{}/", endpoint.trim_end_matches('/'))
        });
        let client = Client::builder()
            .with_service_target_resolver_fn(move |mut target: ServiceTarget| {
                if let Some(endpoint) = &endpoint {
                    target.endpoint = Endpoint::from_owned(endpoint.as_str());
                }
                if let Some(api_key) = &api_key {
                    target.auth = AuthData::from_single(api_key.as_str());
                }
                Ok(target)
            })
            .build()?;
        Ok(Self {
            client,
            model: settings.model.clone(),
            is_claude: AdapterKind::from_model(&settings.model)? == AdapterKind::Anthropic,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Sends the conversation and waits for the whole reply. Text is reported as it arrives.
    pub async fn send(
        &self,
        prompt: &str,
        messages: &[Message],
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<Reply, AiError> {
        for wait_s in RETRY_WAITS {
            match self.try_send(prompt, messages, on_event).await {
                Err(error) if error.kind == ErrorKind::Temporary => {
                    on_event(Event::Retrying { reason: error.to_string(), wait_s });
                    sleep(Duration::from_secs(wait_s)).await;
                }
                result => return result,
            }
        }
        self.try_send(prompt, messages, on_event).await
    }

    async fn try_send(
        &self,
        prompt: &str,
        messages: &[Message],
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<Reply, AiError> {
        let options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_tool_calls(true)
            .with_capture_reasoning_content(true)
            .with_capture_usage(true)
            .with_stream_header_timeout(SILENCE_LIMIT)
            .with_stream_read_timeout(SILENCE_LIMIT);
        let request = self.request(prompt, messages);

        let response = self.client.exec_chat_stream(&self.model, request, Some(&options)).await?;
        let mut stream = response.stream;
        while let Some(event) = stream.next().await {
            match event? {
                ChatStreamEvent::Chunk(chunk) => on_event(Event::Text { text: chunk.content }),
                ChatStreamEvent::End(end) => return self.reply(end),
                _ => {}
            }
        }
        Err(AiError::new(ErrorKind::Temporary, "the reply ended too early"))
    }

    // ---- Ours to genai ----

    fn request(&self, prompt: &str, messages: &[Message]) -> ChatRequest {
        let mut messages: Vec<ChatMessage> =
            messages.iter().map(|message| self.chat_message(message)).collect();
        // Claude only caches what we mark. Marking the last message caches the whole conversation, so
        // the next turn pays the full price only for what is new. Other providers do this themselves.
        if self.is_claude
            && let Some(last) = messages.pop()
        {
            messages.push(last.with_options(CacheControl::Ephemeral));
        }
        let tools = Tools::specs()
            .into_iter()
            .map(|spec| Tool::new(spec.name).with_description(spec.description).with_schema(spec.input));
        ChatRequest::new(messages).with_system(prompt).with_tools(tools)
    }

    fn chat_message(&self, message: &Message) -> ChatMessage {
        match message {
            Message::User { text } => ChatMessage::user(text.as_str()),
            Message::Output { call_id, text } => {
                ChatMessage::from(ToolResponse::new(call_id.as_str(), text.as_str()))
            }
            Message::Assistant(message) => ChatMessage::assistant(self.assistant_content(message)),
        }
    }

    fn assistant_content(&self, message: &AssistantMessage) -> MessageContent {
        // Reasoning is only understood by the model that wrote it.
        let same_model = message.model == self.model;
        let mut parts: Vec<ContentPart> = Vec::new();
        if same_model {
            parts.extend(
                message.reasoning.iter().filter_map(|part| serde_json::from_value(part.clone()).ok()),
            );
        }
        if !message.text.is_empty() {
            parts.push(ContentPart::Text(message.text.clone()));
        }
        for call in &message.tool_calls {
            let signatures = same_model && !call.signatures.is_empty();
            parts.push(ContentPart::ToolCall(GenaiToolCall {
                call_id: call.id.clone(),
                fn_name: call.tool.clone(),
                fn_arguments: call.input.clone(),
                thought_signatures: signatures.then(|| call.signatures.clone()),
            }));
        }
        MessageContent::from_parts(parts)
    }

    // ---- genai to ours ----

    fn reply(&self, end: StreamEnd) -> Result<Reply, AiError> {
        let mut message = AssistantMessage { model: self.model.clone(), ..Default::default() };
        for part in end.captured_content.map(MessageContent::into_parts).unwrap_or_default() {
            match part {
                ContentPart::Text(text) => message.text.push_str(&text),
                ContentPart::ToolCall(call) => message.tool_calls.push(tool_call(call)),
                reasoning => message.reasoning.push(json!(reasoning)),
            }
        }

        if message.text.trim().is_empty() && message.tool_calls.is_empty() {
            let reason = match end.captured_stop_reason {
                Some(StopReason::ContentFilter(reason)) => {
                    format!("the provider's safety filter blocked the reply ({reason})")
                }
                Some(reason) => format!("the AI sent an empty reply ({reason:?})"),
                None => "the AI sent an empty reply".into(),
            };
            return Err(AiError::new(ErrorKind::Permanent, reason));
        }

        let usage = end.captured_usage.unwrap_or_default();
        let details = usage.prompt_tokens_details.unwrap_or_default();
        Ok(Reply {
            message,
            tokens: Tokens {
                input: count(usage.prompt_tokens),
                cached: count(details.cached_tokens),
                cache_write: count(details.cache_creation_tokens),
                output: count(usage.completion_tokens),
            },
            cut_off: matches!(end.captured_stop_reason, Some(StopReason::MaxTokens(_))),
        })
    }
}

fn tool_call(call: GenaiToolCall) -> ToolCall {
    // Providers require an object when the call is sent back, even if the AI wrote something else.
    let input = match call.fn_arguments {
        Value::Object(input) => Value::Object(input),
        other => json!({ "invalid": other }),
    };
    ToolCall {
        id: call.call_id,
        tool: call.fn_name,
        input,
        signatures: call.thought_signatures.unwrap_or_default(),
    }
}

fn count(tokens: Option<i32>) -> u64 {
    tokens.and_then(|tokens| u64::try_from(tokens).ok()).unwrap_or(0)
}

// ---- Errors ----

impl AiError {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for AiError {}

impl From<genai::Error> for AiError {
    fn from(error: genai::Error) -> Self {
        use genai::Error;
        match error {
            Error::HttpError { status, body, .. } => {
                let kind = match status.as_u16() {
                    400 | 413 | 422 => ErrorKind::Refused,
                    408 | 409 | 429 | 500.. => ErrorKind::Temporary,
                    _ => ErrorKind::Permanent,
                };
                Self::new(kind, format!("HTTP {status}: {body}"))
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
