//! Story F12: see my usage.

use codez_app::features::usage::state::{Range, Summary, dollars, tokens};
use codez_backend::domain::{ModelUsage, SessionInfo, Usage};

const HOUR_MS: u64 = 60 * 60 * 1000;
const DAY_MS: u64 = 24 * HOUR_MS;
/// December 17, 2026, 12:00 UTC.
const NOW: u64 = 1_797_508_800_000;

fn session(updated_at: u64, cost_usd: Option<f64>) -> SessionInfo {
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
            cost_usd,
            ..Usage::default()
        },
    }
}

#[test]
fn usage_range_switches() {
    let days_ago = [0, 6, 7, 29, 30, 400];
    let sessions = days_ago.map(|days| session(NOW - days * DAY_MS, Some(1.0)));
    let in_range = |range| Summary::new(&sessions, range, NOW, 0);

    let costs = Range::EACH.map(|range| in_range(range).cost_usd);
    assert_eq!(costs, [1.0, 2.0, 4.0, 6.0]);
    let bars = Range::EACH.map(|range| in_range(range).days.len());
    assert_eq!(bars, [1, 7, 30, 30]);

    let labels: Vec<_> = in_range(Range::Week).days.into_iter().map(|day| day.label).collect();
    assert_eq!(labels, ["Dec 11", "Dec 12", "Dec 13", "Dec 14", "Dec 15", "Dec 16", "Today"]);
    assert_eq!(in_range(Range::Month).days[0].label, "Nov 18");
}

#[test]
fn usage_adds_up() {
    let sessions = [
        session(NOW, Some(1.5)),
        session(NOW - HOUR_MS, Some(0.5)),
        session(NOW - 2 * DAY_MS, Some(4.0)),
        session(NOW - 2 * DAY_MS, None),
    ];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);

    assert_eq!(summary.cost_usd, 6.0);
    assert_eq!((summary.input_tokens, summary.output_tokens), (4_000, 400));
    assert_eq!(summary.cached_share(), "60%");
    let costs: Vec<_> = summary.days.iter().map(|day| day.cost_usd).collect();
    assert_eq!(costs, [0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 2.0]);
    assert_eq!(summary.highest_day_usd(), 4.0);
    assert!(summary.note().ends_with("1 session without a known price is not in the cost."));

    let empty = Summary::new(&[], Range::All, NOW, 0);
    assert_eq!((empty.cost_usd, empty.cached_share().as_str()), (0.0, "–"));
    assert_eq!(empty.note(), "Each session counts on the day it was last used.");
}

#[test]
fn usage_by_model() {
    let part = |input_tokens, cost_usd| ModelUsage {
        input_tokens,
        cached_tokens: input_tokens / 2,
        output_tokens: 10,
        cost_usd,
    };
    let with = |commands, parts: &[(&str, ModelUsage)]| {
        let mut session = session(NOW, Some(1.0));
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
        session(NOW, Some(1.0)),
    ];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);

    assert_eq!(summary.commands, 21);
    let rows: Vec<_> =
        summary.models.iter().map(|row| (row.name.as_str(), row.usage.input_tokens, row.cost())).collect();
    let expected = [
        ("gpt-6.2-sol", 500, "$3.00"),
        ("claude-opus-5-5", 1_800, "$1.75"),
        // Part of its use had no price.
        ("gpt-unknown", 800, "≥ $0.50"),
        ("ollama::qwen3.8-max", 200, "Free"),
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
    let sessions = [session(NOW + 30 * HOUR_MS, Some(2.0))];
    let summary = Summary::new(&sessions, Range::Week, NOW, 0);
    assert_eq!(summary.cost_usd, 2.0);
    assert_eq!(summary.days.iter().map(|day| day.cost_usd).sum::<f64>(), 2.0, "it has a bar");
}

#[test]
fn usage_days_start_at_local_midnight() {
    // 22:00 UTC yesterday is already today, three hours east of it.
    let sessions = [session(NOW - 14 * HOUR_MS, Some(1.0))];
    let today = |utc_offset_s| Summary::new(&sessions, Range::Today, NOW, utc_offset_s).cost_usd;
    assert_eq!(today(0), 0.0);
    assert_eq!(today(3 * 60 * 60), 1.0);
}

#[test]
fn usage_numbers_are_short() {
    assert_eq!([0.0, 0.004, 18.62].map(dollars), ["$0", "<$0.01", "$18.62"]);
    assert_eq!([940, 312_400, 999_700, 4_900_000].map(tokens), ["940", "312k", "1.0M", "4.9M"]);
}
