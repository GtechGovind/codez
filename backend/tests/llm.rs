//! Story 2: talk to any AI.

mod support;

use codez_backend::{
    domain::{Event, Message, Tokens},
    llm::{AiClient, AiError, ErrorKind, Reply},
};
use serde_json::json;
use support::{EventLog, FakeAi, claude, error, openai};

const CLAUDE: &str = "claude-opus-5-5";
const OPENAI: &str = "openai::my-model";

async fn send(ai: &FakeAi, model: &str, messages: &[Message], log: &EventLog) -> Result<Reply, AiError> {
    let client = AiClient::new(&ai.settings(model), Some("test-key".into())).unwrap();
    client.send("the prompt", messages, &|event| log.add(event)).await
}

fn hello() -> Vec<Message> {
    vec![Message::User { text: "hello".into() }]
}

#[tokio::test]
async fn reads_a_claude_reply() {
    let ai = FakeAi::start(vec![claude("I will look.", &["ls -la"])]).await;
    let log = EventLog::default();
    let reply = send(&ai, CLAUDE, &hello(), &log).await.unwrap();

    assert_eq!(log.text(), "I will look.");
    assert!(log.all().len() > 1, "the text should arrive in pieces");
    assert_eq!(reply.message.text, "I will look.");
    assert_eq!(reply.message.tool_calls[0].tool, "bash");
    assert_eq!(reply.message.tool_calls[0].input, json!({ "command": "ls -la" }));
    assert_eq!(reply.tokens, Tokens { input: 1300, cached: 1000, cache_write: 200, output: 50 });

    let request = &ai.requests()[0];
    assert_eq!(request["model"], CLAUDE);
    assert_eq!(request["tools"][0]["name"], "bash");
    assert!(request["system"].to_string().contains("the prompt"));
    assert!(request["messages"].to_string().contains("cache_control"));
}

#[tokio::test]
async fn reads_an_openai_reply() {
    let ai = FakeAi::start(vec![openai("I will look.", "bash", r#"{"command":"ls -la"}"#)]).await;
    let log = EventLog::default();
    let reply = send(&ai, OPENAI, &hello(), &log).await.unwrap();

    assert_eq!(log.text(), "I will look.");
    assert_eq!(reply.message.text, "I will look.");
    assert_eq!(reply.message.tool_calls[0].input, json!({ "command": "ls -la" }));
    assert_eq!(reply.tokens, Tokens { input: 1300, cached: 1000, cache_write: 0, output: 50 });
    assert_eq!(ai.requests()[0]["model"], "my-model");
}

#[tokio::test]
async fn sends_the_whole_transcript_back() {
    let ai = FakeAi::start(vec![claude("Looking.", &["ls"]), claude("Done.", &[]), claude("Hi.", &[])]).await;
    let log = EventLog::default();
    let mut messages = hello();
    let first = send(&ai, CLAUDE, &messages, &log).await.unwrap().message;
    let call_id = first.tool_calls[0].id.clone();
    messages.push(Message::Assistant(first));
    messages.push(Message::Output { call_id: call_id.clone(), text: "a.txt".into() });
    send(&ai, CLAUDE, &messages, &log).await.unwrap();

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
    let ai = FakeAi::start(vec![error(529, "overloaded"), claude("Hi.", &[])]).await;
    let log = EventLog::default();
    let reply = send(&ai, CLAUDE, &hello(), &log).await.unwrap();

    assert_eq!(reply.message.text, "Hi.");
    assert!(matches!(&log.all()[0], Event::Retrying { reason, wait_s: 1 } if reason.contains("overloaded")));
    assert_eq!(ai.requests().len(), 2);
}

#[tokio::test]
async fn does_not_retry_a_wrong_key() {
    let ai = FakeAi::start(vec![error(401, "invalid x-api-key")]).await;
    let Err(problem) = send(&ai, CLAUDE, &hello(), &EventLog::default()).await else {
        panic!("a wrong key must fail");
    };
    assert_eq!(problem.kind, ErrorKind::Permanent);
    assert!(problem.to_string().contains("invalid x-api-key"));
    assert_eq!(ai.requests().len(), 1);
}
