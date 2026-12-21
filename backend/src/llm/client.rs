//! Sends the transcript to an AI provider and reads the reply.
//!
//! It translates between the types of the genai library and ours.

use std::{
    borrow::Cow,
    future::Future,
    path::PathBuf,
    pin::pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use futures::StreamExt;
use genai::{
    Client, ModelIden, ServiceTarget,
    adapter::AdapterKind,
    chat::{
        Binary, CacheControl, ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent, ContentPart,
        MessageContent, ReasoningEffort, StopReason, StreamEnd, Tool, ToolCall as GenaiToolCall,
        ToolResponse,
    },
    resolver::{AuthData, Endpoint},
};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use super::{
    AiError, ErrorKind, history,
    model::{api_of, custom, ends_in_effort, has_effort},
    without_effort,
};
use crate::{
    domain::{AssistantMessage, Attached, Event, Message, Settings, Tokens, ToolCall},
    tools::ToolSpec,
};

/// Waits before each new try, in seconds.
const RETRY_WAITS: [u64; 5] = [1, 2, 4, 8, 16];
/// The longest wait that a provider's `retry-after` can ask for.
const MAX_RETRY_AFTER_S: u64 = 120;
/// After this long without a sign of the AI, the app hears about it.
const SILENCE_NOTICE: Duration = Duration::from_secs(30);
/// A request that stays silent this long is sent again. Some models think for minutes without a sign, and their
/// provider charges for a second request.
const SILENCE_LIMIT: Duration = Duration::from_secs(600);
/// A free model is often just stuck in a queue, and asking again costs nothing.
const FREE_SILENCE_LIMIT: Duration = Duration::from_secs(120);
/// How often the app hears that the AI is still writing a tool call.
const WRITING_PERIOD: Duration = Duration::from_millis(250);

/// A shorter reply than this is of no use for a task.
const LEAST_ROOM: u32 = 1_000;
/// How often one request is made shorter to fit the user's credit.
const MOST_FITS: usize = 2;

pub struct AiClient {
    client: Client,
    model: String,
    /// The longest reply to ask for, in tokens, once the credit was too small for the provider's own limit.
    /// 0 means that limit.
    room: AtomicU32,
    is_anthropic: bool,
    /// The provider binds its thinking to the whole history before it, so nothing old may change. See
    /// [`history`].
    keeps_history_whole: bool,
    /// When the app hears of a silence, and when the request is sent again.
    silence: (Duration, Duration),
    /// Where the pictures and PDFs of the user's messages are.
    attachments: PathBuf,
}

pub struct Reply {
    pub message: AssistantMessage,
    pub tokens: Tokens,
    /// What the provider says this reply cost. Most do not say it.
    pub cost_usd: Option<f64>,
    /// The reply reached the provider's length limit before it was complete.
    pub cut_off: bool,
}

impl AiClient {
    /// Without an `api_key`, the provider's environment variable is used, such as `ANTHROPIC_API_KEY`.
    pub fn new(settings: &Settings, api_key: Option<String>) -> Result<Self, AiError> {
        let custom = match custom(&settings.model) {
            Some((id, model)) => {
                let provider = settings.custom_provider(id).ok_or_else(|| {
                    AiError::new(
                        ErrorKind::Permanent,
                        "the provider of this model was removed. Pick another model.",
                    )
                })?;
                Some((provider.address.clone(), model.to_owned()))
            }
            None => None,
        };
        let model = custom.as_ref().map(|(_, model)| format!("openai::{model}"));
        let endpoint = custom.map(|(address, _)| address).or_else(|| settings.endpoint.clone());
        // genai adds the rest of the path directly behind this.
        let endpoint = endpoint.map(|endpoint| format!("{}/", endpoint.trim_end_matches('/')));
        let client = Client::builder()
            .with_service_target_resolver_fn(move |mut target: ServiceTarget| {
                if let Some(endpoint) = &endpoint {
                    target.endpoint = Endpoint::from_owned(endpoint.as_str());
                }
                if let Some(api_key) = &api_key {
                    target.auth = AuthData::from_single(api_key.as_str());
                }
                if let Some(model) = &model {
                    target.model = ModelIden::new(AdapterKind::OpenAI, model.as_str());
                    if api_key.is_none() {
                        // genai wants a key, also for a server of the user that needs none.
                        target.auth = AuthData::from_single("none");
                    }
                }
                Ok(target)
            })
            .build()?;
        let api = api_of(&settings.model)?;
        let is_free = without_effort(&settings.model).ends_with(":free");
        let limit = if is_free { FREE_SILENCE_LIMIT } else { SILENCE_LIMIT };
        Ok(Self {
            client,
            model: settings.model.clone(),
            room: AtomicU32::new(0),
            is_anthropic: api == AdapterKind::Anthropic,
            keeps_history_whole: matches!(
                api,
                AdapterKind::Anthropic | AdapterKind::BedrockApi | AdapterKind::Vertex
            ),
            silence: (SILENCE_NOTICE, limit),
            attachments: PathBuf::new(),
        })
    }

    /// The session's folder of pictures and PDFs.
    pub fn with_attachments(mut self, folder: PathBuf) -> Self {
        self.attachments = folder;
        self
    }

    /// Other times for a silent AI: when the app hears of it, and when the request is sent again.
    pub fn with_silence(mut self, notice: Duration, limit: Duration) -> Self {
        self.silence = (notice, limit);
        self
    }

    /// Ollama's local models read pictures at most.
    pub fn reads_pdf(&self) -> bool {
        super::reads_pdf(&self.model)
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
            match self.send_affordable(prompt, messages, tools, on_event).await {
                Err(error) if error.kind == ErrorKind::Temporary => {
                    // A rate limit often lasts a minute, longer than all our own waits together.
                    let wait_s = wait_s.max(error.retry_after_s.unwrap_or(0).min(MAX_RETRY_AFTER_S));
                    on_event(Event::Retrying { reason: error.to_string(), wait_s });
                    sleep(Duration::from_secs(wait_s)).await;
                }
                result => return result,
            }
        }
        self.send_affordable(prompt, messages, tools, on_event).await
    }

    /// If the credit is too small for the longest reply, asks again at once for one that fits.
    async fn send_affordable(
        &self,
        prompt: &str,
        messages: &[Message],
        tools: &[ToolSpec],
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<Reply, AiError> {
        for _ in 0..MOST_FITS {
            match self.try_send(prompt, messages, tools, on_event).await {
                Err(AiError { affordable: Some(tokens), .. }) if tokens >= LEAST_ROOM => {
                    // A little less, because the credit can shrink in between.
                    self.room.store(tokens - tokens / 10, Ordering::Relaxed);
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
        let cost = Arc::new(Mutex::new(None));
        let seen = cost.clone();
        let mut options = ChatOptions::default()
            .with_capture_content(true)
            .with_capture_tool_calls(true)
            .with_capture_reasoning_content(true)
            .with_capture_usage(true)
            // genai does not pass on the cost that a few providers report, such as OpenRouter.
            .with_raw_frame_fn(move |_, frame| {
                if frame.data.contains("\"cost\"")
                    && let Some(cost) = frame.json().and_then(|frame| frame["usage"]["cost"].as_f64())
                {
                    *seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(cost);
                }
            });
        if !has_effort(&self.model) && ends_in_effort(&self.model) {
            // So that genai keeps the whole name, such as `qwen4-max`. It sends no level for a budget.
            options = options.with_reasoning_effort(ReasoningEffort::Budget(0));
        }
        let room = self.room.load(Ordering::Relaxed);
        if room > 0 {
            options = options.with_max_tokens(room);
        }
        let request = self.request(prompt, messages, tools);

        let response = self.client.exec_chat_stream(&self.model, request, Some(&options));
        let response = self.in_time(response, on_event).await?;
        let mut stream = response.map_err(|error| AiError::of_request(error, &self.model))?.stream;
        let mut last_writing: Option<Instant> = None;
        while let Some(event) = self.in_time(stream.next(), on_event).await? {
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
                ChatStreamEvent::End(end) => {
                    let mut reply = self.reply(end, self.is_anthropic && pauses_long(tools))?;
                    reply.cost_usd = *cost.lock().unwrap_or_else(PoisonError::into_inner);
                    return Ok(reply);
                }
                _ => {}
            }
        }
        Err(AiError::new(ErrorKind::Temporary, "the reply ended too early"))
    }

    /// Waits for the next sign of the AI. The lines that OpenRouter sends to keep the connection open are none, so
    /// a timeout of the connection would not see the silence.
    async fn in_time<T>(
        &self,
        next: impl Future<Output = T>,
        on_event: &(dyn Fn(Event) + Send + Sync),
    ) -> Result<T, AiError> {
        let (notice, limit) = self.silence;
        let mut next = pin!(next);
        if let Ok(next) = timeout(notice, &mut next).await {
            return Ok(next);
        }
        on_event(Event::Silent { seconds: notice.as_secs(), limit_s: limit.as_secs() });
        match timeout(limit.saturating_sub(notice), next).await {
            Ok(next) => {
                on_event(Event::Answering);
                Ok(next)
            }
            Err(_) => Err(AiError::new(ErrorKind::Temporary, "no answer from the model")),
        }
    }

    // ---- Ours to genai ----

    fn request(&self, prompt: &str, messages: &[Message], tools_specs: &[ToolSpec]) -> ChatRequest {
        let messages = match self.keeps_history_whole {
            true => Cow::Borrowed(messages),
            false => history::shortened(messages),
        };
        let mut messages: Vec<ChatMessage> =
            messages.iter().map(|message| self.chat_message(message)).collect();
        let tools: Vec<Tool> = tools_specs
            .iter()
            .map(|spec| {
                Tool::new(spec.name).with_description(spec.description).with_schema(spec.input.clone())
            })
            .collect();
        // Other providers cache by themselves.
        if !self.is_anthropic {
            return ChatRequest::new(messages).with_system(prompt).with_tools(tools);
        }
        // Anthropic only caches what we mark. Marking the last message caches the whole conversation, so the
        // next turn pays the full price only for what is new. The tools and the prompt, which come first, have
        // their own mark for an hour: other sessions of the folder and turns after a long pause read them.
        let last = if pauses_long(tools_specs) { CacheControl::Ephemeral1h } else { CacheControl::Ephemeral };
        if let Some(message) = messages.pop() {
            messages.push(message.with_options(last));
        }
        messages.insert(0, ChatMessage::system(prompt).with_options(CacheControl::Ephemeral1h));
        ChatRequest::new(messages).with_tools(tools)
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
        let file = |file: &str, name: Option<&str>| match is_plain_name(file)
            .then(|| Binary::from_file(self.attachments.join(file)))
        {
            Some(Ok(binary)) => {
                ContentPart::Binary(Binary { name: name.map(Into::into).or(binary.name.clone()), ..binary })
            }
            _ => ContentPart::Text(format!(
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

    /// `all_for_an_hour`: every cache mark of the request was for an hour.
    fn reply(&self, end: StreamEnd, all_for_an_hour: bool) -> Result<Reply, AiError> {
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
        let cache_write = count(details.cache_creation_tokens);
        let split = details.cache_creation_details.map(|split| count(split.ephemeral_1h_tokens));
        Ok(Reply {
            message,
            tokens: Tokens {
                input: count(usage.prompt_tokens),
                cached: count(details.cached_tokens),
                cache_write,
                cache_write_1h: written_for_an_hour(cache_write, split, all_for_an_hour),
                output: count(usage.completion_tokens),
            },
            cost_usd: None,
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

/// Whether the session often pauses for longer than Anthropic's 5 minutes of cache. Only the user's own
/// sessions manage subchats: they wait for the user after each task, and for their subchats. Writing to the
/// cache for an hour costs 2 times the input price instead of 1.25, which one such pause pays back.
fn pauses_long(tools: &[ToolSpec]) -> bool {
    tools.iter().any(|tool| tool.name == "agent")
}

/// The part of `cache_write` kept for an hour. Anthropic splits it by time in `split`. Without the split,
/// it is all when every mark was for an hour, and none otherwise: the prompt is the only part marked for an
/// hour then, and it is mostly read from the cache.
fn written_for_an_hour(cache_write: u64, split: Option<u64>, all_for_an_hour: bool) -> u64 {
    match split {
        Some(hour) => hour.min(cache_write),
        None if all_for_an_hour => cache_write,
        None => 0,
    }
}

fn count(tokens: Option<i32>) -> u64 {
    tokens.and_then(|tokens| u64::try_from(tokens).ok()).unwrap_or(0)
}

/// Whether `file` is only a file name, so that a changed transcript cannot send a file from elsewhere.
fn is_plain_name(file: &str) -> bool {
    let path = std::path::Path::new(file);
    !file.is_empty()
        && !file.contains(['/', '\\', ':'])
        && file != ".."
        && file != "."
        && !path.is_absolute()
        && path.components().count() == 1
}

#[cfg(test)]
mod tests {
    use super::{is_plain_name, written_for_an_hour};

    #[test]
    fn the_split_of_cache_writes_comes_from_the_provider_if_it_has_one() {
        assert_eq!(written_for_an_hour(500, Some(300), false), 300);
        assert_eq!(written_for_an_hour(500, Some(0), true), 0);
        assert_eq!(written_for_an_hour(500, None, true), 500);
        assert_eq!(written_for_an_hour(500, None, false), 0);
    }

    #[test]
    fn only_a_plain_file_name_is_an_attachment() {
        assert!(is_plain_name("1.png"));
        for name in ["", ".", "..", "../secret", "a/b.png", "a\\b.png", "/etc/passwd", "C:x"] {
            assert!(!is_plain_name(name), "{name}");
        }
    }
}
