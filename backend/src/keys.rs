//! API keys, kept in the operating system's credential store.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context, Result, bail};
use keyring_core::{Entry, Error};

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

    /// `None` if no key is saved for this provider, or if this computer has no credential store. Then a key
    /// can still come from a variable.
    pub fn get(&self, provider: &str) -> Result<Option<String>> {
        // Held while the store is read, so that a key saved at the same time cannot be replaced in the
        // cache by the old one.
        let mut read = self.read();
        if let Some(key) = read.get(provider) {
            return Ok(Some(key.clone()));
        }
        match self.entry(provider).and_then(|entry| entry.get_password()) {
            Ok(key) => {
                read.insert(provider.into(), key.clone());
                Ok(Some(key))
            }
            Err(Error::NoEntry | Error::NoDefaultStore) => Ok(None),
            Err(error) => Err(error).context("could not read the API key"),
        }
    }

    /// Whether a key is saved. A Mac never asks for the password here, because the key is not read.
    #[cfg(target_os = "macos")]
    pub fn has(&self, provider: &str) -> Result<bool> {
        open_store();
        let place = HashMap::from([("service", self.service.as_str()), ("user", provider)]);
        let found = Entry::search(&place).context("could not look for the API key")?;
        Ok(!found.is_empty())
    }

    #[cfg(not(target_os = "macos"))]
    pub fn has(&self, provider: &str) -> Result<bool> {
        Ok(self.get(provider)?.is_some())
    }

    pub fn set(&self, provider: &str, key: &str) -> Result<()> {
        let mut read = self.read();
        read.remove(provider);
        match self.entry(provider).and_then(|entry| entry.set_password(key)) {
            Err(Error::NoDefaultStore) => bail!(
                "this computer has no credential store. Start GNOME Keyring or KWallet, or set the key as a variable"
            ),
            result => result.context("could not save the API key"),
        }
    }

    pub fn delete(&self, provider: &str) -> Result<()> {
        let mut read = self.read();
        read.remove(provider);
        match self.entry(provider).and_then(|entry| entry.delete_credential()) {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context("could not delete the API key"),
        }
    }

    fn read(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn entry(&self, provider: &str) -> keyring_core::Result<Entry> {
        open_store();
        Entry::new(&self.service, provider)
    }
}

/// The first call opens the store of the system. If that fails, every use of it says `NoDefaultStore`.
fn open_store() {
    let _ = keyring::Entry::store_status();
}
