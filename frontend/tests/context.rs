//! Story F7: how full the context is, and what the session costs.

use codez_app::{
    app::{Command, CommandResult, Entry},
    features::session::context::state::{
        ContextFill, Warnings, is_high, split_by_kind, summary, tokens_text, totals, window_text,
    },
};
use codez_backend::domain::Usage;

/// Its window is 1M tokens.
const MODEL: &str = "claude-sonnet-5-5";

fn fill(context_tokens: u64, model: &str) -> ContextFill {
    ContextFill::new(&Usage { context_tokens, ..Usage::default() }, model)
}

#[test]
fn ring_shows_usage() {
    let known = fill(240_000, MODEL);
    assert_eq!(known.share(), Some(0.24));
    assert_eq!(summary(&known, Some(0.21)), "24% · $0.21");
    assert_eq!(summary(&known, None), "24%", "no cost is better than a wrong one");

    let unknown = fill(48_200, "ollama::qwen3-coder:30b");
    assert_eq!(unknown.share(), None);
    assert_eq!(summary(&unknown, Some(0.0)), "48.2k · $0.00");
}

#[test]
fn ring_turns_amber_past_80() {
    let is_amber = |tokens| fill(tokens, MODEL).share().is_some_and(is_high);
    assert!(!is_amber(800_000));
    assert!(is_amber(820_000));
}

#[test]
fn context_details_add_up() {
    let command = Command {
        call_id: "1".into(),
        text: "ls".into(),
        output: "a line of output\n".repeat(500),
        result: Some(CommandResult::Exit { code: 0, seconds: 0.1 }),
        ..Command::default()
    };
    let entries =
        [Entry::User("Explain this".into()), Entry::Reply("I'll look.".into()), Entry::Command(command)];
    for tokens in [0, 1, 7, 48_213, 1_000_000] {
        let split = split_by_kind(&entries, tokens);
        assert_eq!(split.iter().map(|(_, part)| part).sum::<u64>(), tokens);
    }

    let [system, user, replies, output] = split_by_kind(&entries, 48_213).map(|(_, part)| part);
    assert!(output > system && system > user && user > 0 && replies > 0);
    assert_eq!(split_by_kind(&[], 500)[0].1, 500, "only the system prompt is there");
}

#[test]
fn warning_near_full() {
    let mut warnings = Warnings::default();
    assert!(!warnings.is_shown("a", 0.85));
    assert!(warnings.is_shown("a", 0.86));

    warnings.close("a");
    assert!(!warnings.is_shown("a", 0.90), "once per session");
    assert!(warnings.is_shown("b", 0.90), "another session has its own");

    assert!(!warnings.is_shown("a", 0.30));
    assert!(warnings.is_shown("a", 0.87), "it was smaller in between");
}

#[test]
fn numbers_are_short() {
    assert_eq!([950, 6_000, 48_213, 1_050_000].map(tokens_text), ["950", "6.0k", "48.2k", "1.05M"]);
    assert_eq!([200_000, 1_000_000, 1_048_576].map(window_text), ["200k", "1M", "1.05M"]);

    let usage =
        Usage { input_tokens: 48_200, output_tokens: 3_100, cached_tokens: 31_000, ..Usage::default() };
    assert_eq!(totals(&usage), "In 48.2k · out 3.1k · cached 31.0k (64%)");
    assert_eq!(totals(&Usage::default()), "In 0 · out 0 · cached 0");
}
