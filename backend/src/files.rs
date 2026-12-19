//! Reading and writing JSON files.

use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
    serde_json::from_str(without_bom(&text)).with_context(|| format!("{} is damaged", path.display()))
}

/// Some Windows editors start a UTF-8 file with a byte order mark, which JSON does not allow.
pub fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, &serde_json::to_string_pretty(value)?)
}

/// Writes a new file and then swaps it in, so a crash or a power loss cannot leave half a file.
pub fn write(path: &Path, text: &str) -> Result<()> {
    write_bytes(path, text.as_bytes())
}

/// Like [`write`], for any bytes.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    // The process id keeps two running copies of Codez from writing the same new file, and the count two
    // threads of one copy.
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let new = path.with_extension(format!("{}.{count}.new", std::process::id()));
    let written = fs::File::create(&new)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            // On the disk before the rename, or a power loss can leave an empty file under the real name.
            file.sync_all()
        })
        .and_then(|()| fs::rename(&new, path));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    } else {
        sync_folder(path);
    }
    written.with_context(|| format!("could not write {}", path.display()))
}

/// Puts the rename on the disk too. The file is already written, so a failure here only matters at a power
/// loss, and is ignored.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
        let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    }
    #[cfg(not(unix))]
    let _ = path;
}
