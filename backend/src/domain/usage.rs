use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Tokens of one turn. `input` is the whole context, including the two cache counts.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    pub input: u64,
    /// Part of `input` that was read from the provider's cache, at a lower price.
    pub cached: u64,
    /// Part of `input` that was written to the cache.
    pub cache_write: u64,
    /// Part of `cache_write` kept for an hour instead of 5 minutes, at a higher price.
    pub cache_write_1h: u64,
    pub output: u64,
}

/// Totals of a session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub turns: u64,
    /// Size of the conversation after the last turn.
    pub context_tokens: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// What the provider said the turns cost. `None` if it never said it. Not the `cost_usd` of older
    /// versions, which was worked out from a price table.
    #[serde(default)]
    pub reported_cost_usd: Option<f64>,
    /// Time spent working.
    pub seconds: f64,
    /// How many commands ran.
    #[serde(default)]
    pub commands: u64,
    /// The part of each model, by its name without the thinking level. Turns from before this was kept are
    /// only in the totals.
    #[serde(default)]
    pub by_model: BTreeMap<String, ModelUsage>,
}

/// What one model used in a session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelUsage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// `None` if the provider does not say it.
    #[serde(default)]
    pub reported_cost_usd: Option<f64>,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            turns: 0,
            context_tokens: 0,
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            reported_cost_usd: None,
            seconds: 0.0,
            commands: 0,
            by_model: BTreeMap::new(),
        }
    }
}

impl Usage {
    pub fn add_turn(&mut self, model: &str, tokens: Tokens, cost_usd: Option<f64>) {
        self.turns += 1;
        self.context_tokens = tokens.input + tokens.output;
        self.input_tokens += tokens.input;
        self.cached_tokens += tokens.cached;
        self.output_tokens += tokens.output;
        add(&mut self.reported_cost_usd, cost_usd);

        let model = self.by_model.entry(model.into()).or_default();
        model.input_tokens += tokens.input;
        model.cached_tokens += tokens.cached;
        model.output_tokens += tokens.output;
        add(&mut model.reported_cost_usd, cost_usd);
    }

    /// The line the AI sees after each turn, so that it can manage its context and cost.
    pub fn status_line(&self) -> String {
        let cost = self.reported_cost_usd.map(|cost| format!(" | ${cost:.2}")).unwrap_or_default();
        format!(
            "[codez] turn {} | context {} tokens | total in {} (cached {}) out {}{cost} | {:.1} min",
            self.turns,
            self.context_tokens,
            self.input_tokens,
            self.cached_tokens,
            self.output_tokens,
            self.seconds / 60.0,
        )
    }
}

/// Adds a cost to a total, if it is known.
fn add(total: &mut Option<f64>, cost: Option<f64>) {
    if let Some(cost) = cost {
        *total = Some(total.unwrap_or(0.0) + cost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_reported_cost_is_counted() {
        let mut usage = Usage::default();
        usage.add_turn("claude-opus-5-5", Tokens::default(), Some(3.0));
        usage.add_turn("my-model", Tokens::default(), None);
        usage.add_turn("claude-opus-5-5", Tokens::default(), Some(1.0));
        assert_eq!(usage.reported_cost_usd, Some(4.0));
        assert_eq!(usage.by_model["my-model"].reported_cost_usd, None);
        assert!(usage.status_line().contains(" | $4.00 | "));
        assert!(!Usage::default().status_line().contains('$'));
    }
}
