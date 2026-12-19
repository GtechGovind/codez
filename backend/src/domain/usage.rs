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
    /// What the turns of known price cost. Turns of a model whose price we do not know are counted in
    /// `unpriced_turns` instead. `None` only in sessions saved before that count was kept.
    pub cost_usd: Option<f64>,
    /// Turns whose cost is not in `cost_usd`, because the price of their model is not known.
    #[serde(default)]
    pub unpriced_turns: u64,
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
    /// `None` if its price is not known.
    pub cost_usd: Option<f64>,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            turns: 0,
            context_tokens: 0,
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
            cost_usd: Some(0.0),
            unpriced_turns: 0,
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
        match cost_usd {
            Some(turn) => self.cost_usd = self.cost_usd.map(|total| total + turn),
            None => self.unpriced_turns += 1,
        }

        let free = ModelUsage { cost_usd: Some(0.0), ..ModelUsage::default() };
        let model = self.by_model.entry(model.into()).or_insert(free);
        model.input_tokens += tokens.input;
        model.cached_tokens += tokens.cached;
        model.output_tokens += tokens.output;
        model.cost_usd = model.cost_usd.zip(cost_usd).map(|(total, turn)| total + turn);
    }

    /// True if every turn has a known price, so that `cost_usd` is the whole cost.
    pub fn is_cost_complete(&self) -> bool {
        self.cost_usd.is_some() && self.unpriced_turns == 0
    }

    /// The line the AI sees after each turn, so that it can manage its context and cost.
    pub fn status_line(&self) -> String {
        let cost = match self.cost_usd {
            Some(cost) if self.unpriced_turns > 0 => format!(" | ${cost:.2} + unpriced turns"),
            Some(cost) => format!(" | ${cost:.2}"),
            None => String::new(),
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unpriced_turn_keeps_the_known_cost() {
        let mut usage = Usage::default();
        usage.add_turn("claude-opus-5-5", Tokens::default(), Some(3.0));
        usage.add_turn("my-model", Tokens::default(), None);
        usage.add_turn("claude-opus-5-5", Tokens::default(), Some(1.0));
        assert_eq!((usage.cost_usd, usage.unpriced_turns), (Some(4.0), 1));
        assert!(!usage.is_cost_complete());
        assert_eq!(usage.by_model["my-model"].cost_usd, None);
        assert!(usage.status_line().contains("$4.00 + unpriced turns"));
    }
}
