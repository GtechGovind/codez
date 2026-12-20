use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::settings::is_web_address;

/// What the id of every custom provider starts with. No provider that Codez knows has such a name.
const CUSTOM: &str = "custom.";

/// A provider that the user added: any server that speaks OpenAI's chat format. Its models are named
/// `<id>::<model>`. Its key is in the credential store, under the id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomProvider {
    /// Never changes, also when the name does: sessions and the key refer to it.
    pub id: String,
    pub name: String,
    /// Where the chat requests go. Includes the version, such as `https://llm.example.com/v1`.
    pub address: String,
    /// Gives the list of models, such as `https://llm.example.com/v1/models`.
    pub models_url: String,
    /// The models that the user chose to use.
    pub models: Vec<String>,
}

impl CustomProvider {
    pub fn is_custom(provider: &str) -> bool {
        provider.starts_with(CUSTOM)
    }

    /// An id for a new provider with this name, which none of the `others` has.
    pub fn new_id(name: &str, others: &[Self]) -> String {
        let letters = name.to_lowercase();
        let words = letters.split(|letter: char| !letter.is_ascii_alphanumeric());
        let slug = words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join("-");
        let id = format!("{CUSTOM}{}", if slug.is_empty() { "provider" } else { &slug });
        let is_free = |id: &String| !others.iter().any(|other| other.id == *id);
        let numbered = (2..).map(|number| format!("{id}-{number}"));
        std::iter::once(id.clone()).chain(numbered).find(is_free).unwrap_or(id)
    }

    pub fn check(&self) -> Result<()> {
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
        let id = self.id.strip_prefix(CUSTOM).unwrap_or_default();
        ensure!(!id.is_empty() && id.chars().all(is_plain), "the provider has a wrong id: {:?}", self.id);
        ensure!(!self.name.trim().is_empty(), "write a name for the provider");
        ensure!(is_web_address(&self.address), "the address must start with http:// or https://");
        ensure!(is_web_address(&self.models_url), "the models endpoint must start with http:// or https://");
        Ok(())
    }
}

/// A model that a provider offers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelInfo {
    /// The provider's own name for it, such as `qwen/qwen4-max`.
    pub id: String,
    /// The name for people, if the provider gives one.
    pub name: Option<String>,
    /// How many tokens fit, if the provider says it.
    pub context_window: Option<u64>,
    /// The provider says that it costs nothing.
    pub is_free: bool,
    /// Whether it sees pictures, if the provider says it.
    pub sees_pictures: Option<bool>,
}

/// The models of a provider, as they were when they were last asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelList {
    pub models: Vec<ModelInfo>,
    /// Seconds since 1970.
    pub loaded_at: u64,
}

/// What is left to use at a provider, as the provider itself reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    pub left: f64,
    /// What `left` started from, if the provider says it.
    pub total: Option<f64>,
    /// Such as `USD`.
    pub currency: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_custom_provider_has_its_own_plain_id() {
        let first = CustomProvider::new_id("Office: Gateway!", &[]);
        assert_eq!(first, "custom.office-gateway");
        let others = [CustomProvider { id: first, ..CustomProvider::default() }];
        assert_eq!(CustomProvider::new_id("office gateway", &others), "custom.office-gateway-2");
        assert_eq!(CustomProvider::new_id("कार्यालय", &[]), "custom.provider");
    }

    #[test]
    fn a_wrong_custom_provider_is_refused() {
        let good = CustomProvider {
            id: "custom.a".into(),
            name: "A".into(),
            address: "http://a/v1".into(),
            models_url: "http://a/v1/models".into(),
            models: Vec::new(),
        };
        assert!(good.check().is_ok());
        for wrong in [
            CustomProvider { id: "openai".into(), ..good.clone() },
            CustomProvider { id: "custom.a::b".into(), ..good.clone() },
            CustomProvider { name: " ".into(), ..good.clone() },
            CustomProvider { address: "a/v1".into(), ..good.clone() },
            CustomProvider { models_url: String::new(), ..good.clone() },
        ] {
            assert!(wrong.check().is_err(), "accepted {wrong:?}");
        }
    }
}
