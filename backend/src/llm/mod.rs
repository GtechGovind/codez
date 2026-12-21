//! Talking to the AI. Only this folder knows the genai library; everything else uses `domain`.

mod client;
mod error;
mod history;
mod model;
mod models;

pub use client::{AiClient, Reply};
pub use error::{AiError, ErrorKind};
pub use history::shortened;
pub use model::{check_model, full_name, key_variable, provider_of, reads_pdf, without_effort};
pub use models::{balance, list_models, models_url};
