//! Measures the numbers in README.md, with a fake AI, so it costs nothing.
//!
//! `cargo run --release -p codez-backend --example numbers`

#[path = "../tests/support/mod.rs"]
mod support;

use std::{fs, time::Instant};

use codez_backend::{
    Backend,
    domain::{Event, Tokens},
    llm::cost_usd,
};
use support::{FakeAi, anthropic, test_keys};

const MODEL: &str = "claude-opus-5-5";
const TURNS: usize = 200;
/// Prints 100 MB.
const LONG_OUTPUT: &str = "head -c 100000000 /dev/zero | tr '\\0' 'x'";

#[tokio::main]
async fn main() {
    let first = requests_of(&["true"]).await.0.swap_remove(0);
    let fixed = serde_json::json!([first["system"], first["tools"]]).to_string();
    println!("Sent with every request, before your message: {} bytes", fixed.len());
    fs::write("target/fixed-context.json", &fixed).unwrap();

    let (requests, seconds) = requests_of(&[LONG_OUTPUT]).await;
    let sent = requests[1].to_string().len() - requests[0].to_string().len();
    println!("A command that prints 100 MB adds {sent} bytes to the context, in {seconds:.2} s");

    let (requests, seconds) = requests_of(&["true"; TURNS]).await;
    let per_turn = seconds * 1000.0 / TURNS as f64;
    println!("One turn costs {per_turn:.1} ms besides the AI, with {} requests and bash", requests.len());

    for model in [MODEL, "claude-sonnet-5-5", "claude-haiku-5-5", "gpt-6.2-sol", "deepseek-v4.1-flash"] {
        let cached = task_cost(model, true);
        let full = task_cost(model, false);
        println!("{model}: ${cached:.3} with the cache, ${full:.3} without");
    }
}

/// Runs one task in which the AI asks for these commands, one per turn.
async fn requests_of(commands: &[&str]) -> (Vec<serde_json::Value>, f64) {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut replies: Vec<_> = commands.iter().map(|command| anthropic("Next.", &[command])).collect();
    replies.push(anthropic("Done.", &[]));
    let ai = FakeAi::start(replies).await;

    let keys = test_keys("numbers");
    let backend = Backend::new(home.path(), keys);
    backend.set_api_key(MODEL, "test").unwrap();
    backend.save_settings(&ai.settings(MODEL)).unwrap();
    let session = backend.create_session(project.path()).unwrap();

    let started = Instant::now();
    let mut events = backend.send(&session.id, "Go").unwrap();
    while let Some(event) = events.recv().await {
        assert!(!matches!(event, Event::Failed { .. }), "{event:?}");
    }
    (ai.requests(), started.elapsed().as_secs_f64())
}

/// List price of a task with 30 turns: it starts with 10,000 tokens, and each turn reads 2,000 new ones
/// and writes 300.
fn task_cost(model: &str, with_cache: bool) -> f64 {
    let (start, new, output) = (10_000, 2_000, 300);
    let turn = |number: u64| {
        let input = start + number * (new + output);
        let cached = if with_cache && number > 0 { input - new - output } else { 0 };
        let cache_write = if with_cache { input - cached } else { 0 };
        cost_usd(model, Tokens { input, cached, cache_write, output, ..Tokens::default() }).unwrap()
    };
    (0..30).map(turn).sum()
}
