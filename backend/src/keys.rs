//! API keys, kept in the operating system's credential store.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context, Result};
use keyring::{Entry, Error};

#[derive(Clone)]
pub struct Keys {
    /// The name our entries have in the credential store.
    service: String,
    /// The keys read so far, because a Mac can ask for the password each time a key is read.
    read: Arc<Mutex<HashMap<String, String>>>,
}

impl Keys {
    pub fn new(service: &str) -> Self {
        Self { service: service.into(), read: Arc::default() }
    }

    /// `None` if no key is saved for this provider.
    pub fn get(&self, provider: &str) -> Result<Option<String>> {
        if let Some(key) = self.read().get(provider) {
            return Ok(Some(key.clone()));
        }
        match self.entry(provider)?.get_password() {
            Ok(key) => {
                self.read().insert(provider.into(), key.clone());
                Ok(Some(key))
            }
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context("could not read the API key"),
        }
    }

    /// Whether a key is saved. A Mac never asks for the password here, because the key is not read.
    #[cfg(target_os = "macos")]
    pub fn has(&self, provider: &str) -> Result<bool> {
        // The first call opens the store. If that fails, the search says so.
        let _ = Entry::store_status();
        let place = HashMap::from([("service", self.service.as_str()), ("user", provider)]);
        let found = keyring_core::Entry::search(&place).context("could not look for the API key")?;
        Ok(!found.is_empty())
    }

    #[cfg(not(target_os = "macos"))]
    pub fn has(&self, provider: &str) -> Result<bool> {
        Ok(self.get(provider)?.is_some())
    }

    pub fn set(&self, provider: &str, key: &str) -> Result<()> {
        self.read().remove(provider);
        self.entry(provider)?.set_password(key).context("could not save the API key")
    }

    pub fn delete(&self, provider: &str) -> Result<()> {
        self.read().remove(provider);
        match self.entry(provider)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context("could not delete the API key"),
        }
    }

    fn read(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn entry(&self, provider: &str) -> Result<Entry> {
        Entry::new(&self.service, provider).context("could not open the credential store")
    }
}
