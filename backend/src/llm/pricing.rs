//! What a turn costs. Prices change, so this table must be kept up to date by hand.

use super::model::{is_local, without_effort, without_provider};
use crate::domain::Tokens;

/// US dollars per million tokens: input, read from cache, written to cache for 5 minutes, output.
type Rates = [f64; 4];

/// Writing to the cache for an hour costs this many times the input price. Only Anthropic offers it.
const HOUR_WRITE_FACTOR: f64 = 2.0;

struct Price {
    model: &'static str,
    rates: Rates,
    /// Some providers charge the whole request at other rates when the input is above a limit.
    long: Option<(u64, Rates)>,
}

const fn price(model: &'static str, rates: Rates) -> Price {
    Price { model, rates, long: None }
}

const fn tiered(model: &'static str, rates: Rates, limit: u64, long: Rates) -> Price {
    Price { model, rates, long: Some((limit, long)) }
}

/// List prices as published in October and November 2026.
const PRICES: &[Price] = &[
    price("claude-fable-5-2", [8.0, 0.20, 10.0, 40.0]),
    price("claude-opus-5-5", [4.0, 0.20, 5.0, 20.0]),
    price("claude-opus-5", [5.0, 0.50, 6.25, 25.0]),
    price("claude-sonnet-5-5", [2.0, 0.10, 2.50, 10.0]),
    tiered("claude-haiku-5-5", [0.10, 0.01, 0.125, 0.50], 100_000, [0.50, 0.05, 0.625, 2.50]),
    tiered("gpt-6.2-astra", [8.0, 0.40, 10.0, 40.0], 272_000, [16.0, 0.80, 20.0, 60.0]),
    tiered("gpt-6.2-sol", [2.0, 0.10, 2.50, 10.0], 272_000, [4.0, 0.20, 5.0, 15.0]),
    tiered("gpt-6-astra", [10.0, 1.0, 12.50, 50.0], 272_000, [20.0, 2.0, 25.0, 75.0]),
    tiered("gpt-6-sol", [2.0, 0.20, 2.50, 10.0], 272_000, [4.0, 0.40, 5.0, 15.0]),
    tiered("gpt-6-luna", [0.10, 0.01, 0.125, 0.50], 272_000, [0.20, 0.02, 0.25, 0.75]),
    price("gemini-4-neon", [3.0, 0.15, 3.0, 15.0]),
    price("gemini-4-carbon", [2.0, 0.10, 2.0, 10.0]),
    price("gemini-4-hydrogen", [1.50, 0.075, 1.50, 7.50]),
    price("deepseek-v4-pro", [0.66, 0.022, 0.66, 1.98]),
    price("deepseek-v4.1-flash", [0.15, 0.003, 0.15, 0.60]),
];

/// `None` if the model is not in the table. Local models through Ollama cost nothing.
pub fn cost_usd(model: &str, tokens: Tokens) -> Option<f64> {
    if is_local(model) {
        return Some(0.0);
    }
    let name = without_provider(without_effort(model));
    let price = PRICES.iter().find(|price| price.model == name)?;
    let [input, cached, cache_write, output] = match price.long {
        Some((limit, long)) if tokens.input > limit => long,
        _ => price.rates,
    };

    let new_input = tokens.input.saturating_sub(tokens.cached + tokens.cache_write);
    let hour_write = tokens.cache_write_1h.min(tokens.cache_write);
    let total = new_input as f64 * input
        + tokens.cached as f64 * cached
        + (tokens.cache_write - hour_write) as f64 * cache_write
        + hour_write as f64 * input * HOUR_WRITE_FACTOR
        + tokens.output as f64 * output;
    Some(total / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILLION: u64 = 1_000_000;

    #[test]
    fn each_kind_of_token_has_its_own_price() {
        let tokens = Tokens {
            input: 3 * MILLION,
            cached: MILLION,
            cache_write: MILLION,
            output: MILLION,
            ..Tokens::default()
        };
        assert_eq!(cost_usd("claude-opus-5-5", tokens), Some(4.0 + 0.20 + 5.0 + 20.0));
    }

    #[test]
    fn writing_to_the_cache_for_an_hour_costs_twice_the_input() {
        let tokens = Tokens {
            input: 3 * MILLION,
            cache_write: 3 * MILLION,
            cache_write_1h: MILLION,
            ..Tokens::default()
        };
        assert_eq!(cost_usd("claude-opus-5-5", tokens), Some(2.0 * 5.0 + 2.0 * 4.0));
    }

    #[test]
    fn provider_and_thinking_level_do_not_matter() {
        let tokens = Tokens { output: MILLION, ..Tokens::default() };
        assert_eq!(cost_usd("anthropic::claude-opus-5-5-xhigh", tokens), Some(20.0));
    }

    #[test]
    fn a_long_context_has_its_own_rates() {
        let tokens = Tokens { input: MILLION, ..Tokens::default() };
        assert_eq!(cost_usd("gpt-6-sol", tokens), Some(4.0));
    }

    #[test]
    fn an_unknown_model_has_no_cost() {
        assert_eq!(cost_usd("groq::my-model", Tokens::default()), None);
        assert_eq!(cost_usd("claude-opus-5-9", Tokens::default()), None);
    }

    #[test]
    fn a_local_model_is_free() {
        let tokens = Tokens { input: MILLION, output: MILLION, ..Tokens::default() };
        assert_eq!(cost_usd("ollama::llama4", tokens), Some(0.0));
        assert_eq!(cost_usd("my-local-model", tokens), Some(0.0));
    }
}
