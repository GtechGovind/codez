//! Story F12: see my usage.

use codez_app::features::usage::state::{Range, Summary, about_balance, dollars, money, tokens};
use codez_backend::domain::{Balance, ModelUsage, SessionInfo, Usage};

const HOUR_MS: u64 = 60 * 60 * 1000;
const DAY_MS: u64 = 24 * HOUR_MS;
/// December 17, 2026, 12:00 UTC.
const NOW: u64 = 1_797_508_800_000;

fn session(updated_at: u64) -> SessionInfo {
    SessionInfo {
        id: updated_at.to_string(),
        folder: "F:/Work/api".into(),
        title: "Add retry".into(),
        model: None,
        last_task: None,
        is_pinned: false,
        is_archived: false,
        parent: None,
        created_at: updated_at,
        updated_at,
        usage: Usage {
            turns: 3,
            input_tokens: 1_000,
            cached_tokens: 600,
            output_tokens: 100,
            ..Usage::default()
        },
    }
}

#[test]
fn usage_range_switches() {
    let days_ago = [0, 6, 7, 29, 30, 400];
    let sessions = days_ago.map(|days| session(NOW - days * DAY_MS));
    let in_range = |range| Summary::new(&sessions, range, NOW, 0);

    let used = Range::EACH.map(|range| in_range(range).input_tokens);
    assert_eq!(used, [1_000, 2_000, 4_000, 6_000]);
    let bars = Range::EACH.map(|range| in_range(range).days.len());
    assert_eq!(bars, [1, 7, 30, 30]);

    let labels: Vec<_> = in_range(Range::Week).days.into_iter().map(|day| day.label).collect();
    assert_eq!(labels, ["Dec 11", "Dec 12", "Dec 13", "Dec 14", "Dec 15", "Dec 16", "Today"]);
    assert_eq!(in_range(Range::Month).days[0].label, "Nov 18");
}

#[test]
fn usage_adds_up() {
    let sessions =
        [session(NOW), session(NOW - HOUR_MS), session(NOW - 2 * DAY_MS), session(NOW - 2 * DAY_MS)];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);

    assert_eq!((summary.input_tokens, summary.output_tokens), (4_000, 400));
    assert_eq!(summary.cached_share(), "60%");
    let used: Vec<_> = summary.days.iter().map(|day| day.tokens).collect();
    assert_eq!(used, [0, 0, 0, 0, 2_200, 0, 2_200]);
    assert_eq!(summary.highest_day(), 2_200);

    let empty = Summary::new(&[], Range::All, NOW, 0);
    assert_eq!((empty.highest_day(), empty.cached_share().as_str()), (0, "–"));
}

#[test]
fn usage_by_model() {
    let part = |input_tokens, reported_cost_usd| ModelUsage {
        input_tokens,
        cached_tokens: input_tokens / 2,
        output_tokens: 10,
        reported_cost_usd,
    };
    let with = |commands, parts: &[(&str, ModelUsage)]| {
        let mut session = session(NOW);
        session.usage.commands = commands;
        session.usage.by_model = parts.iter().map(|(name, part)| ((*name).into(), part.clone())).collect();
        session
    };
    let sessions = [
        with(
            12,
            &[("claude-opus-5-5-high", part(600, Some(0.25))), ("claude-opus-5-5", part(400, Some(0.5)))],
        ),
        with(8, &[("claude-opus-5-5-max", part(800, Some(1.0))), ("ollama::qwen3.8-max", part(200, None))]),
        with(
            1,
            &[
                ("gpt-6.2-sol", part(500, Some(3.0))),
                ("gpt-unknown-low", part(500, None)),
                ("gpt-unknown-medium", part(300, Some(0.5))),
            ],
        ),
        session(NOW),
    ];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);

    assert_eq!(summary.commands, 21);
    let rows: Vec<_> =
        summary.models.iter().map(|row| (row.name.as_str(), row.usage.input_tokens, row.cost())).collect();
    let expected = [
        ("claude-opus-5-5", 1_800, "$1.75"),
        // The provider reported nothing for a part of it.
        ("gpt-unknown", 800, "≥ $0.50"),
        ("gpt-6.2-sol", 500, "$3.00"),
        ("ollama::qwen3.8-max", 200, "–"),
    ];
    assert_eq!(rows, expected.map(|(name, input, cost)| (name, input, cost.to_owned())));
    assert_eq!(summary.models[0].cached_share(), "50%");
    assert_eq!(summary.not_counted, 1, "the session from before this was counted");
    assert!(summary.not_counted_note().unwrap().starts_with("1 older session is"));

    let old = Summary::new(&sessions[3..], Range::Week, NOW, 0);
    assert!(old.models.is_empty(), "then the page shows neither the table nor the commands");
}

#[test]
fn a_session_from_the_future_counts_as_today() {
    let sessions = [session(NOW + 30 * HOUR_MS)];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);
    assert_eq!(summary.days.iter().map(|day| day.tokens).sum::<u64>(), 1_100, "it has a bar");
}

#[test]
fn usage_days_start_at_local_midnight() {
    // 22:00 UTC yesterday is already today, three hours east of it.
    let sessions = [session(NOW - 14 * HOUR_MS)];
    let today = |utc_offset_s| Summary::new(&sessions, Range::Today, NOW, utc_offset_s).input_tokens;
    assert_eq!(today(0), 0);
    assert_eq!(today(3 * 60 * 60), 1_000);
}

#[test]
fn usage_numbers_are_short() {
    assert_eq!([0.0, 0.004, 18.62].map(dollars), ["$0", "<$0.01", "$18.62"]);
    assert_eq!([940, 312_400, 999_700, 4_900_000].map(tokens), ["940", "312k", "1.0M", "4.9M"]);
}

#[test]
fn what_is_left_is_shown_as_the_provider_tells_it() {
    let balance = |left, total, currency: &str| Balance { left, total, currency: currency.into() };
    let limited = balance(12.4, Some(20.0), "USD");
    assert_eq!(
        (money(&limited), about_balance(&limited)),
        ("$12.40".into(), "Of the $20 limit on this key".into())
    );
    let account = balance(110.5, None, "CNY");
    assert_eq!((money(&account), about_balance(&account)), ("110.50 CNY".into(), "Account balance".into()));
    assert_eq!(money(&balance(-0.5, None, "USD")), "-$0.50");
}
