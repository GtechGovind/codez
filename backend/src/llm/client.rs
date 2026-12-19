//! Sends the transcript to an AI provider and reads the reply.
//!
//! It translates between the types of the genai library and ours.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use futures::StreamExt;
use genai::{
    Client, ServiceTarget,
    adapter::AdapterKind,
    chat::{
        Binary, CacheControl, ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent, ContentPart,
        MessageContent, StopReason, StreamEnd, Tool, ToolCall as GenaiToolCall, ToolResponse,
    },
    resolver::{AuthData, Endpoint},
};
use serde_json::{Value, json};
use tokio::time::sleep;

use super::{AiError, ErrorKind, without_effort};
use crate::{
    domain::{AssistantMessage, Attached, Event, Message, Settings, Tokens, ToolCall},
    tools::ToolSpec,
};

/// Waits before each new try, in seconds.
const RETRY_WAITS: [u64; 5] = [1, 2, 4, 8, 16];
/// The longest wait that a provider's `retry-after` can ask for.
const MAX_RETRY_AFTER_S: u64 = 120;
/// A connection that stays silent this long is treated as broken.
const SILENCE_LIMIT: Duration = Duration::from_secs(600);
/// How often the app hears that the AI is still writing a tool call.
const WRITING_PERIOD: Duration = Duration::from_millis(250);

pub struct AiClient {
    client: Client,
    model: String,
    is_anthropic: bool,
    /// Where the pictures and PDFs of the user's messages are.
    attachments: PathBuf,
}

pub struct Reply {
    pub message: AssistantMessage,
    pub tokens: Tokens,
    /// The reply reached the provider's length limit before it was complete.
    pub cut_off: bool,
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
            is_anthropic: AdapterKind::from_model(&settings.model)? == AdapterKind::Anthropic,
            attachments: PathBuf::new(),
        })
    }

    /// The session's folder of pictures and PDFs.
    pub fn with_attachments(mut self, folder: PathBuf) -> Self {
        self.attachments = folder;
        self
    }

    /// Ollama's models read pictures at most.
    pub fn reads_pdf(&self) -> bool {
        AdapterKind::from_model(&self.model).is_ok_and(|kind| kind != AdapterKind::Ollama)
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Sends the conversation and waits for the whole reply. Text is reported as it arrives.
    pub async fn send(
        &self,
        prompt: &str,
        messages: &[Message],
        tools: &[ToolSpec],
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<Reply, AiError> {
        for wait_s in RETRY_WAITS {
            match self.try_send(prompt, messages, tools, on_event).await {
                Err(error) if error.kind == ErrorKind::Temporary => {
                    // A rate limit often lasts a minute, longer than all our own waits together.
                    let wait_s = wait_s.max(error.retry_after_s.unwrap_or(0).min(MAX_RETRY_AFTER_S));
                    on_event(Event::Retrying { reason: error.to_string(), wait_s });
                    sleep(Duration::from_secs(wait_s)).await;
                }
                result => return result,
            }
        }
        self.try_send(prompt, messages, tools, on_event).await
    }

    async fn try_send(
        &self,
        prompt: &str,
        messages: &[Message],
        tools: &[ToolSpec],
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<Reply, AiError> {
        let options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_tool_calls(true)
            .with_capture_reasoning_content(true)
            .with_capture_usage(true)
            .with_stream_header_timeout(SILENCE_LIMIT)
            .with_stream_read_timeout(SILENCE_LIMIT);
        let request = self.request(prompt, messages, tools);

        let response = self.client.exec_chat_stream(&self.model, request, Some(&options)).await;
        let mut stream = response.map_err(|error| AiError::of_request(error, &self.model))?.stream;
        let mut last_writing: Option<Instant> = None;
        while let Some(event) = stream.next().await {
            match event.map_err(|error| AiError::of_request(error, &self.model))? {
                ChatStreamEvent::Chunk(chunk) => on_event(Event::Text { text: chunk.content }),
                // Each chunk has the whole call so far. Gemini and Ollama send a call in one chunk.
                ChatStreamEvent::ToolCallChunk(chunk) => {
                    let is_due = last_writing.is_none_or(|last| last.elapsed() >= WRITING_PERIOD);
                    let characters = if is_due { length(&chunk.tool_call.fn_arguments) } else { 0 };
                    if characters > 0 {
                        last_writing = Some(Instant::now());
                        on_event(Event::WritingCommand { characters });
                    }
                }
                ChatStreamEvent::End(end) => return self.reply(end),
                _ => {}
            }
        }
        Err(AiError::new(ErrorKind::Temporary, "the reply ended too early"))
    }

    // ---- Ours to genai ----

    fn request(&self, prompt: &str, messages: &[Message], tools: &[ToolSpec]) -> ChatRequest {
        let mut messages: Vec<ChatMessage> =
            messages.iter().map(|message| self.chat_message(message)).collect();
        // Anthropic only caches what we mark. Marking the last message caches the whole conversation, so
        // the next turn pays the full price only for what is new. Other providers do this themselves.
        if self.is_anthropic
            && let Some(last) = messages.pop()
        {
            messages.push(last.with_options(CacheControl::Ephemeral));
        }
        let tools = tools.iter().map(|spec| {
            Tool::new(spec.name).with_description(spec.description).with_schema(spec.input.clone())
        });
        ChatRequest::new(messages).with_system(prompt).with_tools(tools)
    }

    fn chat_message(&self, message: &Message) -> ChatMessage {
        match message {
            Message::User { text, attached } => ChatMessage::user(self.user_content(text, attached)),
            Message::Output { call_id, text } => {
                ChatMessage::from(ToolResponse::new(call_id.as_str(), text.as_str()))
            }
            Message::Assistant(message) => ChatMessage::assistant(self.assistant_content(message)),
        }
    }

    /// The text first, then what the user added to it. Text attachments are marked, so the AI knows
    /// where each one starts and ends.
    fn user_content(&self, text: &str, attached: &[Attached]) -> MessageContent {
        if attached.is_empty() {
            return MessageContent::from_text(text);
        }
        let mut parts = Vec::new();
        if !text.trim().is_empty() {
            parts.push(ContentPart::Text(text.into()));
        }
        let file = |file: &str, name: Option<&str>| match Binary::from_file(self.attachments.join(file)) {
            Ok(binary) => {
                ContentPart::Binary(Binary { name: name.map(Into::into).or(binary.name.clone()), ..binary })
            }
            Err(_) => ContentPart::Text(format!(
                "[codez] {} that the user sent is gone.",
                name.unwrap_or("A picture")
            )),
        };
        for attached in attached {
            parts.push(match attached {
                Attached::Picture { file: name } => file(name, None),
                Attached::Pdf { name, file: stored } => file(stored, Some(name)),
                Attached::File { path, text } => {
                    ContentPart::Text(format!("<file path=\"{path}\">\n{text}\n</file>"))
                }
                Attached::Folder { path, tree } => {
                    ContentPart::Text(format!("<folder path=\"{path}\">\n{tree}\n</folder>"))
                }
                Attached::Paste { text } => ContentPart::Text(format!("<pasted>\n{text}\n</pasted>")),
                Attached::Page { url, text } => {
                    ContentPart::Text(format!("<page url=\"{url}\">\n{text}\n</page>"))
                }
            });
        }
        MessageContent::from_parts(parts)
    }

    fn assistant_content(&self, message: &AssistantMessage) -> MessageContent {
        // Reasoning is only understood by the model that wrote it, with any effort.
        let same_model = without_effort(&message.model) == without_effort(&self.model);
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

        let cut_off = matches!(end.captured_stop_reason, Some(StopReason::MaxTokens(_)));
        if cut_off && message.text.trim().is_empty() && message.tool_calls.is_empty() {
            // It used all its room for thinking. Keep the turn so that it can continue, without the
            // thinking, which a provider may refuse when it has no text after it.
            message.reasoning.clear();
            message.text = "[cut off while thinking]".into();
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
            cut_off,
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

/// How many characters a tool call has. While it is written, its input is a text.
fn length(input: &Value) -> usize {
    match input {
        Value::String(text) => text.chars().count(),
        input => input.to_string().chars().count(),
    }
}

fn count(tokens: Option<i32>) -> u64 {
    tokens.and_then(|tokens| u64::try_from(tokens).ok()).unwrap_or(0)
}
