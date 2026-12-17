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
    /// `None` once a turn used a model whose price we do not know: no cost is better than a wrong one.
    pub cost_usd: Option<f64>,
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
        self.cost_usd = self.cost_usd.zip(cost_usd).map(|(total, turn)| total + turn);

        let free = ModelUsage { cost_usd: Some(0.0), ..ModelUsage::default() };
        let model = self.by_model.entry(model.into()).or_insert(free);
        model.input_tokens += tokens.input;
        model.cached_tokens += tokens.cached;
        model.output_tokens += tokens.output;
        model.cost_usd = model.cost_usd.zip(cost_usd).map(|(total, turn)| total + turn);
    }

    /// The line the AI sees after each turn, so that it can manage its context and cost.
    pub fn status_line(&self) -> String {
        let cost = match self.cost_usd {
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
