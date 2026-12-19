//! Adds up the usage of the sessions for a range of days.
//!
//! The backend keeps one total per session, so all of it counts on the day the session was last used.

use codez_backend::domain::{ModelUsage, SessionInfo};

use crate::models::{OLLAMA, price, provider_of, split_effort};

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
    pub commands: u64,
    /// The most expensive first.
    pub models: Vec<ModelRow>,
    /// Sessions from before commands and models were counted, so they are not, or only partly, in the
    /// two above.
    pub not_counted: usize,
    /// One per bar, today last.
    pub days: Vec<Day>,
}

/// What one model used, at any thinking level.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRow {
    /// Without the thinking level.
    pub name: String,
    pub usage: ModelUsage,
    /// Some of its use had no price, so its cost is at least the one shown.
    pub is_partly_priced: bool,
}

impl Summary {
    /// Only local models were used, so there is no cost to show.
    pub fn is_free(&self) -> bool {
        self.cost_usd == 0.0
            && !self.models.is_empty()
            && self.models.iter().all(|model| provider_of(&model.name) == Some(OLLAMA))
    }
}

impl ModelRow {
    pub fn cost(&self) -> String {
        match self.usage.cost_usd {
            _ if provider_of(&self.name) == Some(OLLAMA) => "Free".into(),
            Some(cost) if self.is_partly_priced => format!("≥ {}", dollars(cost)),
            Some(cost) => dollars(cost),
            None => "–".into(),
        }
    }

    pub fn cached_share(&self) -> String {
        share(self.usage.cached_tokens, self.usage.input_tokens)
    }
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
            commands: 0,
            models: Vec::new(),
            not_counted: 0,
            days: (0..range.bars()).rev().map(|days_ago| Day::new(today, days_ago)).collect(),
        };
        for session in sessions {
            // A session from "the future", after the clock or the time zone changed, counts as today.
            let days_ago = (today - local_day(session.updated_at, utc_offset_s)).max(0);
            if range.includes(days_ago) {
                summary.add(session, days_ago);
            }
        }
        summary.models.sort_by(|a, b| {
            let cost = |row: &ModelRow| row.usage.cost_usd.unwrap_or(0.0);
            cost(b).total_cmp(&cost(a)).then(b.usage.input_tokens.cmp(&a.usage.input_tokens))
        });
        summary
    }

    fn add(&mut self, session: &SessionInfo, days_ago: i64) {
        let usage = &session.usage;
        let cost_usd = usage.cost_usd.unwrap_or(0.0);
        self.cost_usd += cost_usd;
        self.input_tokens += usage.input_tokens;
        self.cached_tokens += usage.cached_tokens;
        self.output_tokens += usage.output_tokens;
        // A local model has no price because it is free, which the note above the table says already.
        self.without_price += usize::from(usage.cost_usd.is_none() && !is_free(session));
        self.commands += usage.commands;
        for (name, part) in &usage.by_model {
            self.add_model(without_level(name), part);
        }
        let counted: u64 = usage.by_model.values().map(|part| part.input_tokens).sum();
        self.not_counted += usize::from(counted < usage.input_tokens);
        if let Some(day) = self.days.iter_mut().find(|day| day.days_ago == days_ago) {
            day.cost_usd += cost_usd;
        }
    }

    fn add_model(&mut self, name: &str, part: &ModelUsage) {
        let Some(row) = self.models.iter_mut().find(|row| row.name == name) else {
            let row = ModelRow { name: name.into(), usage: part.clone(), is_partly_priced: false };
            return self.models.push(row);
        };
        // A part without a price adds nothing, as in the total of the summary. The row says so.
        row.is_partly_priced |= row.usage.cost_usd.is_some() != part.cost_usd.is_some();
        let total = &mut row.usage;
        total.input_tokens += part.input_tokens;
        total.cached_tokens += part.cached_tokens;
        total.output_tokens += part.output_tokens;
        total.cost_usd = match (total.cost_usd, part.cost_usd) {
            (Some(total), Some(part)) => Some(total + part),
            (total, part) => total.or(part),
        };
    }

    /// The part of the input that came from the cache, such as `63%`.
    pub fn cached_share(&self) -> String {
        share(self.cached_tokens, self.input_tokens)
    }

    /// Below the table by model. `None` if every session is in it.
    pub fn not_counted_note(&self) -> Option<String> {
        match self.not_counted {
            0 => None,
            1 => Some("1 older session is not counted in full: Codez did not keep these numbers yet.".into()),
            count => Some(format!(
                "{count} older sessions are not counted in full: Codez did not keep these numbers yet."
            )),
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

fn share(part: u64, whole: u64) -> String {
    match whole {
        0 => "–".into(),
        whole => format!("{:.0}%", 100.0 * part as f64 / whole as f64),
    }
}

/// `claude-opus-5-5-high` -> `claude-opus-5-5`. The ending is how much the model thinks. Only for a model
/// we know, or one of a provider other than Ollama: a local model can end in such a word itself, as in
/// `qwen3.8-max`.
fn without_level(model: &str) -> &str {
    // A local model has no levels, though its name can end in one.
    if provider_of(model) == Some(OLLAMA) {
        return model;
    }
    if let (name, Some(_)) = split_effort(model) {
        return name;
    }
    let is_known =
        |name: &&str| price(name).is_some() || provider_of(name).is_some_and(|provider| provider != OLLAMA);
    let levels = ["-minimal", "-low", "-medium", "-xhigh", "-high", "-max"];
    levels.iter().filter_map(|level| model.strip_suffix(level)).find(is_known).unwrap_or(model)
}

/// The session used only local models.
pub fn is_free(session: &SessionInfo) -> bool {
    let is_local = |model: &str| provider_of(model) == Some(OLLAMA);
    match session.usage.by_model.is_empty() {
        true => session.model.as_deref().is_some_and(is_local),
        false => session.usage.by_model.keys().all(|model| is_local(model)),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_model_keeps_its_ending() {
        assert_eq!(without_level("claude-opus-5-5-high"), "claude-opus-5-5");
        assert_eq!(without_level("ollama::foo-low"), "ollama::foo-low");
        assert_eq!(without_level("ollama::qwen3.8-max"), "ollama::qwen3.8-max");
    }

    #[test]
    fn a_part_without_price_does_not_hide_the_cost_of_the_others() {
        let mut summary = Summary::new(&[], Range::All, 0, 0);
        let part = |cost_usd| ModelUsage { cost_usd, ..ModelUsage::default() };
        summary.add_model("gpt-6.2-sol", &part(Some(1.0)));
        summary.add_model("gpt-6.2-sol", &part(None));
        summary.add_model("gpt-6.2-sol", &part(Some(0.5)));
        assert_eq!(summary.models[0].usage.cost_usd, Some(1.5));
    }
}
