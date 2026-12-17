//! Talking to the AI. Only this folder knows the genai library; everything else uses `domain`.

mod client;
mod error;
mod model;
mod pricing;

pub use client::{AiClient, Reply};
pub use error::{AiError, ErrorKind};
pub use model::{check_model, provider_of, without_effort};
pub use pricing::cost_usd;
