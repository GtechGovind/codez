//! Shared test helpers: a fake AI provider on this computer, so tests cost nothing.

#![allow(dead_code)] // Each test file uses only some of these.

use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use codez_backend::{
    domain::{Event, Settings},
    keys::Keys,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// Answers each request with the next prepared reply, and remembers the requests.
pub struct FakeAi {
    pub url: String,
    requests: Arc<Mutex<Vec<Value>>>,
    /// The replies of each queue. A request takes the next reply of the queue that `route` picks for it.
    queues: Arc<Mutex<Vec<VecDeque<FakeReply>>>>,
}

/// Picks the queue of a request from its body.
pub type Route = fn(&Value) -> usize;

pub struct FakeReply {
    status: u16,
    body: String,
    /// More header lines, each ending with `\r\n`.
    headers: String,
    /// How long the AI takes before it answers.
    delay: Duration,
}

impl FakeReply {
    pub fn after(self, delay: Duration) -> Self {
        Self { delay, ..self }
    }
}

impl FakeAi {
    pub async fn start(replies: Vec<FakeReply>) -> Self {
        Self::routed(|_| 0, vec![replies]).await
    }

    /// With several queues of replies, for agents that send at the same time.
    pub async fn routed(route: Route, queues: Vec<Vec<FakeReply>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let queues = Arc::new(Mutex::new(queues.into_iter().map(VecDeque::from).collect::<Vec<_>>()));
        let (seen, replies) = (requests.clone(), queues.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let request = read_request(&mut stream).await;
                let queue = route(&request);
                seen.lock().unwrap().push(request);
                let reply = replies.lock().unwrap()[queue].pop_front();
                answer(stream, reply.unwrap_or(error(404, "no more replies"))).await;
            }
        });
        Self { url, requests, queues }
    }

    /// More replies for a queue.
    pub fn add(&self, queue: usize, replies: Vec<FakeReply>) {
        self.queues.lock().unwrap()[queue].extend(replies);
    }

    /// The bodies of all requests so far.
    pub fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }

    pub fn settings(&self, model: &str) -> Settings {
        Settings { model: model.into(), endpoint: Some(self.url.clone()), ..Settings::default() }
    }
}

async fn read_request(stream: &mut TcpStream) -> Value {
    // Read the headers, then as many bytes as they announce.
    let mut request = Vec::new();
    let body_start = loop {
        if let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
            break end + 4;
        }
        assert!(stream.read_buf(&mut request).await.unwrap() > 0, "incomplete request");
    };
    let headers = String::from_utf8_lossy(&request[..body_start]).to_lowercase();
    let header = |name: &str| headers.lines().find_map(|line| line.strip_prefix(name)).map(str::trim);
    if headers.starts_with("get ") {
        let path = headers.split(' ').nth(1);
        return json!({ "get": path, "authorization": header("authorization:") });
    }
    let length: usize = header("content-length:").unwrap().parse().unwrap();
    while request.len() < body_start + length {
        assert!(stream.read_buf(&mut request).await.unwrap() > 0, "incomplete request");
    }
    serde_json::from_slice(&request[body_start..]).unwrap()
}

async fn answer(mut stream: TcpStream, reply: FakeReply) {
    let FakeReply { status, body, headers, delay } = reply;
    tokio::time::sleep(delay).await;
    let kind = if status == 200 { "text/event-stream" } else { "application/json" };
    let length = body.len();
    let response = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {length}\r\n{headers}\
         connection: close\r\n\r\n{body}"
    );
    stream.write_all(response.as_bytes()).await.unwrap();
    stream.shutdown().await.ok();
}

pub fn error(status: u16, message: &str) -> FakeReply {
    error_body(status, json!({ "error": { "message": message } }))
}

/// The answer of a models endpoint.
pub fn model_list(ids: &[&str]) -> FakeReply {
    let data: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    error_body(200, json!({ "data": data }))
}

pub fn error_body(status: u16, body: Value) -> FakeReply {
    FakeReply { status, body: body.to_string(), headers: String::new(), delay: Duration::ZERO }
}

/// A rate limit that asks to wait `seconds`.
pub fn rate_limited(seconds: u64) -> FakeReply {
    FakeReply { headers: format!("retry-after: {seconds}\r\n"), ..error(429, "rate limited") }
}

/// A reply in Anthropic's format: some thinking, then text, then bash commands.
pub fn anthropic(text: &str, commands: &[&str]) -> FakeReply {
    let calls: Vec<(&str, Value)> =
        commands.iter().map(|command| ("bash", json!({ "command": command }))).collect();
    anthropic_calls(text, &calls)
}

/// A reply in Anthropic's format with calls of any tool.
pub fn anthropic_calls(text: &str, calls: &[(&str, Value)]) -> FakeReply {
    let calls: Vec<(&str, String)> = calls.iter().map(|(tool, input)| (*tool, input.to_string())).collect();
    anthropic_reply(text, &calls, if calls.is_empty() { "end_turn" } else { "tool_use" })
}

pub fn anthropic_cut_off(text: &str) -> FakeReply {
    anthropic_reply(text, &[], "max_tokens")
}

/// A reply cut off by the length limit while the AI wrote a bash call: `partial` is the start of its input.
pub fn anthropic_cut_in_call(text: &str, partial: &str) -> FakeReply {
    anthropic_reply(text, &[("bash", partial.to_owned())], "max_tokens")
}

fn anthropic_reply(text: &str, calls: &[(&str, String)], stop_reason: &str) -> FakeReply {
    let mut events = vec![json!({ "type": "message_start", "message": { "usage": {
        "input_tokens": 100, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 200,
        "output_tokens": 1 } } })];
    let mut block = |index: usize, start: Value, deltas: Vec<Value>| {
        events.push(json!({ "type": "content_block_start", "index": index, "content_block": start }));
        for delta in deltas {
            events.push(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
        }
        events.push(json!({ "type": "content_block_stop", "index": index }));
    };

    block(
        0,
        json!({ "type": "thinking", "thinking": "", "signature": "" }),
        vec![json!({ "type": "signature_delta", "signature": "signed" })],
    );
    let (first, second) = text.split_at(text.len() / 2);
    block(
        1,
        json!({ "type": "text", "text": "" }),
        vec![json!({ "type": "text_delta", "text": first }), json!({ "type": "text_delta", "text": second })],
    );
    for (number, (tool, input)) in calls.iter().enumerate() {
        block(
            number + 2,
            json!({ "type": "tool_use", "id": new_call_id(), "name": tool, "input": {} }),
            vec![json!({ "type": "input_json_delta", "partial_json": input })],
        );
    }
    events.push(json!({ "type": "message_delta", "delta": { "stop_reason": stop_reason },
        "usage": { "output_tokens": 50 } }));
    events.push(json!({ "type": "message_stop" }));

    let body = events
        .iter()
        .map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap()))
        .collect();
    FakeReply { status: 200, body, headers: String::new(), delay: Duration::ZERO }
}

/// A reply in OpenAI's chat format: text, then one call of the given tool.
pub fn openai(text: &str, tool: &str, input: &str) -> FakeReply {
    openai_with_cost(text, Some((tool, input)), None)
}

/// Like [`openai`], with no call if `call` is `None`, and with the cost that OpenRouter adds to the usage.
pub fn openai_with_cost(text: &str, call: Option<(&str, &str)>, cost: Option<f64>) -> FakeReply {
    let chunk = |delta: Value, finish: Option<&str>| {
        json!({ "id": "1", "object": "chat.completion.chunk", "model": "test",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
    };
    let mut events = vec![chunk(json!({ "role": "assistant", "content": text }), None)];
    if let Some((tool, input)) = call {
        let call = json!({ "index": 0, "id": new_call_id(), "type": "function",
            "function": { "name": tool, "arguments": input } });
        events.push(chunk(json!({ "tool_calls": [call] }), None));
    }
    events.push(chunk(json!({}), Some(if call.is_some() { "tool_calls" } else { "stop" })));
    let mut usage = json!({ "prompt_tokens": 1300, "completion_tokens": 50, "total_tokens": 1350,
        "prompt_tokens_details": { "cached_tokens": 1000 } });
    if let Some(cost) = cost {
        usage["cost"] = json!(cost);
    }
    events.push(
        json!({ "id": "1", "object": "chat.completion.chunk", "model": "test", "choices": [], "usage": usage }),
    );
    let mut body: String = events.iter().map(|event| format!("data: {event}\n\n")).collect();
    body.push_str("data: [DONE]\n\n");
    FakeReply { status: 200, body, headers: String::new(), delay: Duration::ZERO }
}

/// Real providers give every call its own id.
fn new_call_id() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    format!("call_{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Collects events, to look at them after the task.
#[derive(Default)]
pub struct EventLog(Mutex<Vec<Event>>);

impl EventLog {
    pub fn add(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }

    pub fn all(&self) -> Vec<Event> {
        self.0.lock().unwrap().clone()
    }

    pub fn text(&self) -> String {
        let texts = self.all().into_iter().filter_map(|event| match event {
            Event::Text { text } => Some(text),
            _ => None,
        });
        texts.collect()
    }
}

/// Keys in memory, so that tests never touch the credential store of this computer.
pub fn test_keys(name: &str) -> Keys {
    static IN_MEMORY: Once = Once::new();
    IN_MEMORY.call_once(|| {
        // The first use sets the real store. Replace it after that.
        let _ = keyring::Entry::store_status();
        keyring_core::set_default_store(keyring_core::sample::Store::new().unwrap());
    });
    Keys::new(&format!("codez-test-{name}"))
}

/// A path as bash wants it.
pub fn bash_path(path: &Path) -> String {
    codez_backend::tools::bash::bash_path(path)
}
