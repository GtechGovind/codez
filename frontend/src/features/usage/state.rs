//! Adds up the usage of the sessions for a range of days.
//!
//! The backend keeps one total per session, so all of it counts on the day the session was last used.

use codez_backend::domain::SessionInfo;

const DAY_S: i64 = 24 * 60 * 60;
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Today,
    Week,
    Month,
    All,
}

impl Range {
    pub const EACH: [Self; 4] = [Self::Today, Self::Week, Self::Month, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Week => "7 days",
            Self::Month => "30 days",
            Self::All => "All",
        }
    }

    /// How many days have a bar.
    fn bars(self) -> i64 {
        match self {
            Self::Today => 1,
            Self::Week => 7,
            Self::Month | Self::All => 30,
        }
    }

    fn includes(self, days_ago: i64) -> bool {
        self == Self::All || days_ago < self.bars()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub days_ago: i64,
    /// `Today`, or a date such as `Dec 12`.
    pub label: String,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub cost_usd: f64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Sessions whose cost is not known, so it is not in `cost_usd`.
    pub without_price: usize,
    /// One per bar, today last.
    pub days: Vec<Day>,
}

impl Summary {
    /// `now_ms` is in UTC, as the dates of the sessions are. A day starts at midnight local time.
    pub fn new(sessions: &[SessionInfo], range: Range, now_ms: u64, utc_offset_s: i64) -> Self {
        let today = local_day(now_ms, utc_offset_s);
        let mut summary = Self {
            cost_usd: 0.0,
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            without_price: 0,
            days: (0..range.bars()).rev().map(|days_ago| Day::new(today, days_ago)).collect(),
        };
        for session in sessions {
            let days_ago = today - local_day(session.updated_at, utc_offset_s);
            if range.includes(days_ago) {
                summary.add(session, days_ago);
            }
        }
        summary
    }

    fn add(&mut self, session: &SessionInfo, days_ago: i64) {
        let usage = &session.usage;
        let cost_usd = usage.cost_usd.unwrap_or(0.0);
        self.cost_usd += cost_usd;
        self.input_tokens += usage.input_tokens;
        self.cached_tokens += usage.cached_tokens;
        self.output_tokens += usage.output_tokens;
        self.without_price += usize::from(usage.cost_usd.is_none());
        if let Some(day) = self.days.iter_mut().find(|day| day.days_ago == days_ago) {
            day.cost_usd += cost_usd;
        }
    }

    /// The part of the input that came from the cache, such as `63%`.
    pub fn cached_share(&self) -> String {
        match self.input_tokens {
            0 => "–".into(),
            input => format!("{:.0}%", 100.0 * self.cached_tokens as f64 / input as f64),
        }
    }

    pub fn highest_day_usd(&self) -> f64 {
        self.days.iter().map(|day| day.cost_usd).fold(0.0, f64::max)
    }

    /// What the numbers alone do not say.
    pub fn note(&self) -> String {
        let when = "Each session counts on the day it was last used.";
        match self.without_price {
            0 => when.into(),
            1 => format!("{when} 1 session without a known price is not in the cost."),
            count => format!("{when} {count} sessions without a known price are not in the cost."),
        }
    }
}

impl Day {
    fn new(today: i64, days_ago: i64) -> Self {
        let label = if days_ago == 0 { "Today".into() } else { date(today - days_ago) };
        Self { days_ago, label, cost_usd: 0.0 }
    }
}

/// Days since 1970 in local time.
fn local_day(ms: u64, utc_offset_s: i64) -> i64 {
    ((ms / 1000) as i64 + utc_offset_s).div_euclid(DAY_S)
}

/// `Dec 12`, from days since 1970.
fn date(days_since_1970: i64) -> String {
    let (mut year, mut day) = (1970, days_since_1970);
    while day >= days_in_year(year) {
        day -= days_in_year(year);
        year += 1;
    }
    let mut month = 0;
    while day >= days_in_month(year, month) {
        day -= days_in_month(year, month);
        month += 1;
    }
    format!("{} {}", MONTHS[month], day + 1)
}

fn days_in_year(year: i64) -> i64 {
    if is_leap(year) { 366 } else { 365 }
}

/// January is month 0.
fn days_in_month(year: i64, month: usize) -> i64 {
    match month {
        1 if is_leap(year) => 29,
        1 => 28,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn dollars(usd: f64) -> String {
    match usd {
        0.0 => "$0".into(),
        usd if usd < 0.01 => "<$0.01".into(),
        usd => format!("${usd:.2}"),
    }
}

/// `4.9M`, `312k` or `940`.
pub fn tokens(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..999_500 => format!("{:.0}k", count as f64 / 1e3),
        _ => format!("{:.1}M", count as f64 / 1e6),
    }
}
