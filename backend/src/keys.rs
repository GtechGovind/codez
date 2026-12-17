//! API keys, kept in the operating system's credential store.

use anyhow::{Context, Result};
use keyring::{Entry, Error};

#[derive(Debug, Clone)]
pub struct Keys {
    /// The name our entries have in the credential store.
    service: String,
}

impl Keys {
    pub fn new(service: &str) -> Self {
        Self { service: service.into() }
    }

    /// `None` if no key is saved for this provider.
    pub fn get(&self, provider: &str) -> Result<Option<String>> {
        match self.entry(provider)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context("could not read the API key"),
        }
    }

    pub fn set(&self, provider: &str, key: &str) -> Result<()> {
        self.entry(provider)?.set_password(key).context("could not save the API key")
    }

    pub fn delete(&self, provider: &str) -> Result<()> {
        match self.entry(provider)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context("could not delete the API key"),
        }
    }

    fn entry(&self, provider: &str) -> Result<Entry> {
        Entry::new(&self.service, provider).context("could not open the credential store")
    }
}
