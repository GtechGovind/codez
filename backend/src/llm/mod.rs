//! Talking to the AI. Only `client.rs` knows the genai library; everything else uses `domain`.

mod client;
mod pricing;

pub use client::{AiClient, AiError, ErrorKind, Reply, provider_of};
pub use pricing::cost_usd;
