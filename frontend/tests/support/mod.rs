//! Help for the tests that save API keys.

use std::sync::Once;

use codez_backend::keys::Keys;

/// Keys in memory, so that tests never touch the credential store of this computer.
pub fn test_keys(name: &str) -> Keys {
    static IN_MEMORY: Once = Once::new();
    IN_MEMORY.call_once(|| {
        // The first use sets the real store. Replace it after that.
        let _ = keyring::Entry::store_status();
        keyring_core::set_default_store(keyring_core::sample::Store::new().unwrap());
    });
    Keys::new(&format!("codez-test-{name}"))
}
