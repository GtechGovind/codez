//! Story 2: talk to any AI.

mod support;

use std::time::Duration;

use codez_backend::{
    domain::{Event, Message, Tokens},
    llm::{AiClient, AiError, ErrorKind, Reply},
    tools::{bash, remember, search, team},
};
use serde_json::json;
use support::{EventLog, FakeAi, anthropic, error, error_body, openai, openai_with_cost, rate_limited};

const ANTHROPIC: &str = "claude-opus-5-5";
const OPENAI: &str = "openai::my-model";

async fn send(ai: &FakeAi, model: &str, messages: &[Message], log: &EventLog) -> Result<Reply, AiError> {
    let client = AiClient::new(&ai.settings(model), Some("test-key".into())).unwrap();
    let tools = [bash::spec(), search::spec(), remember::spec()];
    client.send("the prompt", messages, &tools, &|event| log.add(event)).await
}

fn hello() -> Vec<Message> {
    vec![Message::user("hello")]
}

#[tokio::test]
async fn reads_an_anthropic_reply() {
    let ai = FakeAi::start(vec![anthropic("I will look.", &["ls -la"])]).await;
    let log = EventLog::default();
    let reply = send(&ai, ANTHROPIC, &hello(), &log).await.unwrap();

    assert_eq!(log.text(), "I will look.");
    assert!(log.all().len() > 1, "the text should arrive in pieces");
    // {"command":"ls -la"}
    assert_eq!(log.all().last(), Some(&Event::WritingCommand { characters: 20 }));
    assert_eq!(reply.message.text, "I will look.");
    assert_eq!(reply.message.tool_calls[0].tool, "bash");
    assert_eq!(reply.message.tool_calls[0].input, json!({ "command": "ls -la" }));
    assert_eq!(
        reply.tokens,
        Tokens { input: 1300, cached: 1000, cache_write: 200, output: 50, ..Tokens::default() }
    );

    let request = &ai.requests()[0];
    assert_eq!(request["model"], ANTHROPIC);
    assert_eq!(request["tools"][0]["name"], "bash");
    assert!(request["system"].to_string().contains("the prompt"));
    assert!(request["messages"].to_string().contains("cache_control"));
}

/// The cache marks of an Anthropic request: (where, ttl), in order.
fn cache_marks(request: &serde_json::Value) -> Vec<(String, String)> {
    let mut marks = Vec::new();
    for (place, part) in [("system", &request["system"]), ("messages", &request["messages"])] {
        let text = part.to_string();
        for (index, _) in text.match_indices("\"cache_control\"") {
            let rest = &text[index..];
            let end = rest.find('}').unwrap();
            let ttl = rest[..end].split("\"ttl\":\"").nth(1).map_or("5m", |ttl| &ttl[..2]);
            marks.push((place.to_owned(), ttl.to_owned()));
        }
    }
    marks
}

#[tokio::test]
async fn the_prompt_stays_cached_for_an_hour_and_the_conversation_for_5_minutes() {
    let ai = FakeAi::start(vec![anthropic("Done.", &[])]).await;
    let reply = send(&ai, ANTHROPIC, &hello(), &EventLog::default()).await.unwrap();

    let request = &ai.requests()[0];
    assert!(request["system"].to_string().contains("the prompt"));
    assert_eq!(cache_marks(request), [("system".into(), "1h".into()), ("messages".into(), "5m".into())]);
    assert_eq!(reply.tokens.cache_write_1h, 0, "without a split, the writes are of the conversation");
}

#[tokio::test]
async fn a_session_with_subchats_keeps_all_its_cache_for_an_hour() {
    let ai = FakeAi::start(vec![anthropic("Done.", &[])]).await;
    let client = AiClient::new(&ai.settings(ANTHROPIC), Some("test-key".into())).unwrap();
    let tools = [bash::spec(), team::spec()];
    let reply = client.send("the prompt", &hello(), &tools, &|_| {}).await.unwrap();

    let marks = cache_marks(&ai.requests()[0]);
    assert_eq!(marks, [("system".into(), "1h".into()), ("messages".into(), "1h".into())]);
    assert_eq!(reply.tokens.cache_write_1h, reply.tokens.cache_write);
}

#[tokio::test]
async fn reads_an_openai_reply() {
    let ai = FakeAi::start(vec![openai("I will look.", "bash", r#"{"command":"ls -la"}"#)]).await;
    let log = EventLog::default();
    let reply = send(&ai, OPENAI, &hello(), &log).await.unwrap();

    assert_eq!(log.text(), "I will look.");
    assert_eq!(reply.message.text, "I will look.");
    assert_eq!(reply.message.tool_calls[0].input, json!({ "command": "ls -la" }));
    assert_eq!(
        reply.tokens,
        Tokens { input: 1300, cached: 1000, cache_write: 0, output: 50, ..Tokens::default() }
    );
    assert_eq!(ai.requests()[0]["model"], "my-model");
}

#[tokio::test]
async fn sends_the_whole_transcript_back() {
    let ai =
        FakeAi::start(vec![anthropic("Looking.", &["ls"]), anthropic("Done.", &[]), anthropic("Hi.", &[])])
            .await;
    let log = EventLog::default();
    let mut messages = hello();
    let first = send(&ai, ANTHROPIC, &messages, &log).await.unwrap().message;
    let call_id = first.tool_calls[0].id.clone();
    messages.push(Message::Assistant(first));
    messages.push(Message::Output { call_id: call_id.clone(), text: "a.txt".into() });
    send(&ai, ANTHROPIC, &messages, &log).await.unwrap();

    let sent = &ai.requests()[1]["messages"];
    let reply = &sent[1]["content"];
    assert_eq!(reply[0], json!({ "type": "thinking", "thinking": "", "signature": "signed" }));
    assert_eq!(reply[1], json!({ "type": "text", "text": "Looking." }));
    assert_eq!(reply[2]["type"], "tool_use");
    assert_eq!(sent[2]["content"][0]["tool_use_id"], call_id);
    assert_eq!(sent[2]["content"][0]["content"], "a.txt");

    // Another model cannot read this reasoning, so it is left out.
    send(&ai, "claude-sonnet-5-5", &messages, &log).await.unwrap();
    assert!(!ai.requests()[2].to_string().contains("signed"));
}

#[tokio::test]
async fn retries_when_the_server_is_busy() {
    let ai = FakeAi::start(vec![error(529, "overloaded"), anthropic("Hi.", &[])]).await;
    let log = EventLog::default();
    let reply = send(&ai, ANTHROPIC, &hello(), &log).await.unwrap();

    assert_eq!(reply.message.text, "Hi.");
    assert!(matches!(&log.all()[0], Event::Retrying { reason, wait_s: 1 } if reason.contains("overloaded")));
    assert_eq!(ai.requests().len(), 2);
}

#[tokio::test]
async fn does_not_retry_when_the_requests_of_the_day_are_used_up() {
    let ai = FakeAi::start(vec![error(429, "Rate limit exceeded: free-models-per-day.")]).await;
    let Err(problem) = send(&ai, "open_router::z-ai/glm:free", &hello(), &EventLog::default()).await else {
        panic!("there are no requests left");
    };
    assert_eq!(problem.kind, ErrorKind::Permanent);
    assert_eq!(ai.requests().len(), 1);
}

#[tokio::test]
async fn asks_again_when_the_ai_stays_silent() {
    let late = anthropic("Too late.", &[]).after(Duration::from_millis(600));
    let ai = FakeAi::start(vec![late, anthropic("Hi.", &[])]).await;
    let client = AiClient::new(&ai.settings(ANTHROPIC), Some("test-key".into())).unwrap();
    let client = client.with_silence(Duration::from_millis(100), Duration::from_millis(400));
    let log = EventLog::default();
    let reply = client.send("the prompt", &hello(), &[], &|event| log.add(event)).await.unwrap();

    assert_eq!(reply.message.text, "Hi.");
    assert!(matches!(log.all()[0], Event::Silent { .. }));
    assert!(matches!(&log.all()[1], Event::Retrying { reason, .. } if reason == "no answer from the model"));
    assert_eq!(ai.requests().len(), 2);
}

#[tokio::test]
async fn a_slow_answer_is_used() {
    let ai = FakeAi::start(vec![anthropic("Hi.", &[]).after(Duration::from_millis(300))]).await;
    let client = AiClient::new(&ai.settings(ANTHROPIC), Some("test-key".into())).unwrap();
    let client = client.with_silence(Duration::from_millis(50), Duration::from_secs(20));
    let log = EventLog::default();
    let reply = client.send("the prompt", &hello(), &[], &|event| log.add(event)).await.unwrap();

    assert_eq!(reply.message.text, "Hi.");
    assert!(matches!(log.all()[..2], [Event::Silent { .. }, Event::Answering]));
    assert_eq!(ai.requests().len(), 1);
}

#[tokio::test]
async fn waits_as_long_as_the_provider_asks() {
    let ai = FakeAi::start(vec![rate_limited(3), anthropic("Hi.", &[])]).await;
    let log = EventLog::default();
    send(&ai, ANTHROPIC, &hello(), &log).await.unwrap();
    assert!(matches!(&log.all()[0], Event::Retrying { wait_s: 3, .. }), "{:?}", log.all()[0]);
}

fn too_expensive(affordable: u32) -> support::FakeReply {
    let advice = "This request requires more credits, or fewer max_tokens.";
    error(402, &format!("{advice} You requested up to 131072 tokens, but can only afford {affordable}."))
}

#[tokio::test]
async fn asks_for_a_reply_that_the_credit_pays_for() {
    let replies = vec![too_expensive(27_586), too_expensive(20_000), openai("Hi.", "bash", "{}")];
    let ai = FakeAi::start(replies).await;
    send(&ai, "open_router::qwen/qwen4", &hello(), &EventLog::default()).await.unwrap();

    let limits: Vec<_> = ai.requests().iter().map(|request| request["max_tokens"].clone()).collect();
    assert_eq!(limits, [serde_json::Value::Null, 24_828.into(), 18_000.into()]);
}

#[tokio::test]
async fn a_credit_that_is_too_small_is_an_error() {
    let ai = FakeAi::start(vec![too_expensive(40)]).await;
    let Err(problem) = send(&ai, "open_router::qwen/qwen4", &hello(), &EventLog::default()).await else {
        panic!("nothing useful fits in 40 tokens");
    };
    assert!(problem.to_string().starts_with("HTTP 402"), "{problem}");
    assert_eq!(ai.requests().len(), 1);
}

#[tokio::test]
async fn does_not_retry_a_wrong_key() {
    let ai = FakeAi::start(vec![error(401, "invalid x-api-key")]).await;
    let Err(problem) = send(&ai, ANTHROPIC, &hello(), &EventLog::default()).await else {
        panic!("a wrong key must fail");
    };
    assert_eq!(problem.kind, ErrorKind::Permanent);
    assert!(problem.to_string().contains("invalid x-api-key"));
    assert_eq!(ai.requests().len(), 1);
}

#[tokio::test]
async fn an_unknown_model_is_explained() {
    let anthropic = json!({ "type": "error",
        "error": { "type": "not_found_error", "message": "model: claude-nope-1" } });
    let openai = json!({ "error": { "message": "The requested model 'gpt-9' does not exist.",
        "type": "invalid_request_error", "param": "model", "code": "model_not_found" } });
    let gemini = json!({ "error": { "code": 404, "status": "NOT_FOUND",
        "message": "models/gemini-nope is not found for API version v1beta" } });
    let ollama = json!({ "error": "model 'nope:7b' not found" });
    let cases = [
        ("claude-nope-1-high", 404, anthropic, r#""claude-nope-1" does not exist at Anthropic"#),
        ("gpt-9", 400, openai.clone(), r#""gpt-9" does not exist at OpenAI"#),
        ("openai::gpt-9", 404, openai, r#""gpt-9" does not exist at OpenAI"#),
        ("gemini-nope", 404, gemini.clone(), r#""gemini-nope" does not exist at Gemini"#),
        ("gemini-nope", 404, json!([gemini]), r#""gemini-nope" does not exist at Gemini"#),
        ("ollama::nope:7b", 404, ollama, r#""nope:7b" does not exist at Ollama"#),
    ];
    for (model, status, body, expected) in cases {
        let ai = FakeAi::start(vec![error_body(status, body)]).await;
        let problem = send(&ai, model, &hello(), &EventLog::default()).await.err().unwrap();
        assert_eq!(problem.to_string(), format!("The model {expected}. Pick another model."));
        assert_eq!(problem.kind, ErrorKind::Permanent);
    }
}

#[tokio::test]
async fn another_404_keeps_its_own_message() {
    let ai = FakeAi::start(vec![error(404, "Not Found")]).await;
    let problem = send(&ai, ANTHROPIC, &hello(), &EventLog::default()).await.err().unwrap();
    assert!(problem.to_string().starts_with("HTTP 404"), "{problem}");
}

#[tokio::test]
async fn the_ending_of_a_model_name_sets_the_effort() {
    let cases = [
        ("claude-opus-5-5", "claude-opus-5-5", "/output_config/effort"),
        ("claude-sonnet-5-5", "claude-sonnet-5-5", "/output_config/effort"),
        ("claude-haiku-5-5", "claude-haiku-5-5", "/output_config/effort"),
        ("claude-fable-5-2", "claude-fable-5-2", "/output_config/effort"),
        ("gpt-6.2-astra", "gpt-6.2-astra", "/reasoning/effort"),
        ("gpt-6.2-sol", "gpt-6.2-sol", "/reasoning/effort"),
        ("gemini-4-neon", "gemini-4-neon", "/generation_config/thinking_level"),
        ("gemini-4-carbon", "gemini-4-carbon", "/generation_config/thinking_level"),
    ];
    for (model, sent, effort) in cases {
        for level in ["", "low", "medium", "high", "xhigh", "max"] {
            let ai = FakeAi::start(vec![error(401, "end of test")]).await;
            let name = if level.is_empty() { model.into() } else { format!("{model}-{level}") };
            send(&ai, &name, &hello(), &EventLog::default()).await.err().unwrap();
            let request = &ai.requests()[0];
            assert_eq!(request["model"], sent);
            let expected = match level {
                "" => None,
                // Gemini's highest level is high.
                "xhigh" | "max" if model.starts_with("gemini") => Some("high"),
                level => Some(level),
            };
            assert_eq!(request.pointer(effort).and_then(|effort| effort.as_str()), expected, "{name}");
        }
    }
}

#[tokio::test]
async fn reasoning_is_kept_when_only_the_effort_changes() {
    let ai = FakeAi::start(vec![anthropic("Looking.", &["ls"]), anthropic("Hi.", &[])]).await;
    let log = EventLog::default();
    let mut messages = hello();
    let first = send(&ai, ANTHROPIC, &messages, &log).await.unwrap().message;
    let call_id = first.tool_calls[0].id.clone();
    messages.extend([Message::Assistant(first), Message::Output { call_id, text: "a.txt".into() }]);
    send(&ai, "claude-opus-5-5-high", &messages, &log).await.unwrap();
    assert!(ai.requests()[1].to_string().contains("signed"));
}

#[tokio::test]
async fn a_name_that_ends_like_a_level_is_sent_whole_where_there_are_no_levels() {
    for (model, sent) in [
        ("open_router::qwen/qwen4-max", "qwen/qwen4-max"),
        ("groq::my-model-high", "my-model-high"),
        ("xai::my-model-low", "my-model-low"),
    ] {
        let ai = FakeAi::start(vec![error(401, "end of test")]).await;
        send(&ai, model, &hello(), &EventLog::default()).await.err().unwrap();
        let request = &ai.requests()[0];
        assert_eq!(request["model"], sent);
        for field in ["reasoning_effort", "reasoning", "thinking"] {
            assert_eq!(request.get(field), None, "{model}");
        }
    }
}

#[tokio::test]
async fn the_cost_is_only_what_the_provider_reports() {
    let replies = vec![openai_with_cost("Hi.", None, Some(0.0125)), openai_with_cost("Hi.", None, None)];
    let ai = FakeAi::start(replies).await;
    for cost in [Some(0.0125), None] {
        let reply = send(&ai, "open_router::a/b", &hello(), &EventLog::default()).await.unwrap();
        assert_eq!(reply.cost_usd, cost);
    }
}
