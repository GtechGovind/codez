//! A small index of each project, so the agent does not have to explore the code at every task.
//!
//! It is built without any AI: files are cut into chunks by symbol ([`outline`]), and kept in
//! `<project>/.codez/index.json`. The first open reads every file. After that only the files
//! whose size or time changed are read again. The agent gets a [`map`] in its prompt and asks the index
//! with the `search` tool ([`search`]). What it learns about a module it keeps with `remember`.
//!
//! See `.context/backend/stories/08-know-my-project.md`.

pub mod map;
pub mod outline;
pub mod search;

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::files::{read_json, write};
use outline::Chunk;

/// The folder inside a project where its index is kept.
const STORE: &str = ".codez";
/// Change this when the stored format changes. An index with another version is built again.
const VERSION: u32 = 2;
const MAX_FILE_BYTES: u64 = 1_000_000;
/// More files than this are not indexed, so that a folder such as the home folder stays usable.
const MAX_FILES: usize = 50_000;
/// Folders that are never code, also without a `.gitignore`.
pub(crate) const SKIPPED_FOLDERS: &[&str] = &[".git", STORE, "node_modules", "__pycache__", ".venv", "venv"];
/// A file changed less than this long ago may change again within the same time stamp, so it is read again
/// at the next refresh, the way git does.
const RACY: Duration = Duration::from_secs(2);
/// The index is a cache, so it is saved at most this often. What is not saved is read again at the next start.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Text files that say nothing about the code.
const SKIPPED_NAMES: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "poetry.lock",
    "go.sum",
    "composer.lock",
];
const SKIPPED_ENDINGS: &[&str] = &[".min.js", ".min.css", ".map", ".svg", ".lock"];
/// The folder name for a note about the whole project. It is never dropped.
pub const PROJECT_NOTE: &str = "project";
/// Where that note is kept: a name that cannot be a folder.
const PROJECT_KEY: &str = "(project)";
/// Longest note, so that notes cannot fill the map.
const NOTE_LIMIT: usize = 300;
/// What the agent sees when the index is not ready.
pub const BUSY: &str = "The project index is still being built. Use grep for now.";

#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    version: u32,
    /// By path relative to the project, with `/`.
    files: BTreeMap<String, FileEntry>,
    /// By module.
    notes: BTreeMap<String, Note>,
    #[serde(skip)]
    stats: Option<search::Stats>,
    /// Changed since it was saved.
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    saved: Option<Instant>,
}

#[derive(Serialize, Deserialize)]
pub struct FileEntry {
    modified: u64,
    size: u64,
    /// Number of lines. 0 for a file that is not indexed (binary, too large, a lock file).
    lines: u32,
    chunks: Vec<Chunk>,
}

/// A one-line summary of a module, written by the agent.
#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub summary: String,
    /// The names of the folder's files when it was written. The note is dropped when a file is added
    /// to the folder or removed from it.
    stamp: u64,
}

/// What [`Project::refresh`] did.
#[derive(Debug, Default, PartialEq)]
pub struct Refreshed {
    pub read: usize,
    pub removed: usize,
}

/// The index of one project folder. Safe to share: the index is behind a lock.
pub struct Project {
    folder: PathBuf,
    file: PathBuf,
    index: Mutex<Option<Index>>,
    /// The index was brought up to date once. After that, a busy index is only a short refresh, worth waiting for.
    ready: AtomicBool,
}

impl Project {
    /// The index is kept in `.codez` inside the project. Nothing is read yet.
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            file: folder.join(STORE).join("index.json"),
            index: Mutex::new(None),
            ready: AtomicBool::new(false),
        }
    }

    pub fn index_file(&self) -> &Path {
        &self.file
    }

    /// Brings the index up to date, waiting if another thread is doing it.
    pub fn refresh(&self) -> Result<Refreshed> {
        let mut index = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        self.refresh_locked(&mut index)
    }

    /// Like [`Project::refresh`], then gives the index to `work`. Returns `None` at once if another
    /// thread is building the index for the first time, so that the agent never waits for that.
    pub fn with_fresh<T>(&self, work: impl FnOnce(&mut Index) -> T) -> Result<Option<T>> {
        let mut index = match self.index.try_lock() {
            Ok(index) => index,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) if self.ready.load(Ordering::Acquire) => {
                self.index.lock().unwrap_or_else(PoisonError::into_inner)
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
        };
        self.refresh_locked(&mut index)?;
        Ok(Some(work(index.as_mut().expect("refresh fills it"))))
    }

    /// Keeps a note with [`Index::remember`], and saves it. Returns the folder it was kept for, or
    /// [`PROJECT_NOTE`]. The folder may also be absolute, or written with `\\`.
    pub fn remember(&self, folder: &str, summary: &str) -> Result<Option<String>> {
        let folder = folder.trim().replace('\\', "/");
        let root = self.folder.to_string_lossy().replace('\\', "/");
        let folder = folder.strip_prefix(root.trim_end_matches('/')).map_or(folder.as_str(), |rest| {
            if rest.is_empty() { "." } else { rest.strip_prefix('/').unwrap_or(rest) }
        });
        let kept = self.with_fresh(|index| -> Result<String> {
            let kept = index.remember(folder, summary)?;
            self.save(index)?;
            Ok(kept)
        })?;
        kept.transpose()
    }

    fn refresh_locked(&self, index: &mut Option<Index>) -> Result<Refreshed> {
        let index = index.get_or_insert_with(|| self.load());
        let mut refreshed = Refreshed::default();
        let mut seen = Vec::new();
        let now = SystemTime::now();
        for (path, full) in self.walk() {
            let Ok(meta) = fs::metadata(&full) else { continue };
            let time = meta.modified().unwrap_or(UNIX_EPOCH);
            let modified = time.duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u64);
            seen.push(path.clone());
            let same = index
                .files
                .get(&path)
                .is_some_and(|entry| entry.modified == modified && entry.size == meta.len());
            if !same {
                // 0 never matches, so a file that may change again in the same time stamp is read again.
                let is_racy = now.duration_since(time).map_or(true, |age| age < RACY);
                let stamp = if is_racy { 0 } else { modified };
                index.files.insert(path.clone(), read_file(&path, &full, stamp, meta.len()));
                refreshed.read += 1;
            }
        }
        seen.sort();
        let before = index.files.len();
        index.files.retain(|path, _| seen.binary_search(path).is_ok());
        refreshed.removed = before - index.files.len();

        if refreshed != Refreshed::default() || index.version != VERSION {
            index.version = VERSION;
            index.drop_stale_notes();
            index.stats = None;
            index.dirty = true;
        }
        if index.dirty && index.saved.is_none_or(|saved| saved.elapsed() >= SAVE_EVERY) {
            // Not saving only costs reading the changed files again at the next start, so a full disk
            // must not stop the search. It is tried again later.
            drop(self.save(index));
        }
        self.ready.store(true, Ordering::Release);
        Ok(refreshed)
    }

    /// A damaged index is put aside as `index.json.bad`, and the index is built again.
    fn load(&self) -> Index {
        let mut index = match read_json::<Index>(&self.file) {
            Ok(index) if index.version == VERSION => index,
            Err(_) if self.file.exists() => {
                drop(fs::rename(&self.file, self.file.with_extension("json.bad")));
                Index::default()
            }
            _ => Index::default(),
        };
        for entry in index.files.values_mut() {
            entry.chunks.iter_mut().for_each(Chunk::fill_terms);
        }
        index
    }

    fn save(&self, index: &mut Index) -> Result<()> {
        let folder = self.file.parent().expect("the file is in a folder");
        fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
        // The index is a cache, so it stays out of git without touching the project's own `.gitignore`.
        let ignore = folder.join(".gitignore");
        if !ignore.exists() {
            fs::write(&ignore, "*\n").with_context(|| format!("could not write {}", ignore.display()))?;
        }
        write(&self.file, &serde_json::to_string(index)?)?;
        (index.dirty, index.saved) = (false, Some(Instant::now()));
        Ok(())
    }

    /// Files that git would track: `.gitignore` is followed, hidden files such as `.github` are kept.
    fn walk(&self) -> Vec<(String, PathBuf)> {
        let walker = ignore::WalkBuilder::new(&self.folder)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| {
                let is_folder = entry.file_type().is_some_and(|kind| kind.is_dir());
                let skipped = SKIPPED_FOLDERS.iter().any(|name| entry.file_name() == *name);
                !(is_folder && skipped)
            })
            .build();
        walker
            .flatten()
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let relative = entry.path().strip_prefix(&self.folder).ok()?;
                let path = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                Some((path, entry.into_path()))
            })
            .take(MAX_FILES)
            .collect()
    }
}

impl Index {
    pub fn files(&self) -> impl Iterator<Item = (&str, u32, &[Chunk])> {
        self.files.iter().map(|(path, entry)| (path.as_str(), entry.lines, entry.chunks.as_slice()))
    }

    pub fn notes(&self) -> &BTreeMap<String, Note> {
        &self.notes
    }

    /// Keeps a summary of a folder, or of the project with [`PROJECT_NOTE`]. A file path means its folder.
    /// Returns the folder.
    pub fn remember(&mut self, module: &str, summary: &str) -> Result<String> {
        let summary = summary.split_whitespace().collect::<Vec<_>>().join(" ");
        if summary.is_empty() {
            bail!("the summary is empty");
        }
        if summary.chars().count() > NOTE_LIMIT {
            bail!("the summary is longer than {NOTE_LIMIT} characters. Keep one short line");
        }
        if module.trim() == PROJECT_NOTE {
            self.notes.insert(PROJECT_KEY.into(), Note { summary, stamp: 0 });
            return Ok(PROJECT_NOTE.into());
        }
        let module = module.trim().trim_start_matches("./").trim_end_matches('/');
        let module = if module.is_empty() || module == "." {
            ".".to_owned()
        } else if self.files.contains_key(module) {
            module_of(module).to_owned()
        } else {
            module.to_owned()
        };
        let Some(&stamp) = self.module_stamps().get(module.as_str()) else {
            bail!("there is no folder {module:?} in the index. Use a folder path, or {PROJECT_NOTE:?}")
        };
        self.notes.insert(module.clone(), Note { summary, stamp });
        Ok(module)
    }

    fn drop_stale_notes(&mut self) {
        let stamps = self.module_stamps();
        self.notes
            .retain(|module, note| module == PROJECT_KEY || stamps.get(module.as_str()) == Some(&note.stamp));
    }

    /// A number for each folder that changes when a file is added to it or removed from it. Edits keep it,
    /// so that the agent's own changes do not drop what it wrote about the folder.
    fn module_stamps(&self) -> HashMap<String, u64> {
        let mut stamps: HashMap<String, u64> = HashMap::new();
        for path in self.files.keys() {
            let mut folder = module_of(path);
            let stamp = stamps.entry(folder.to_owned()).or_insert(0);
            *stamp = stamp.wrapping_add(fnv(path.as_bytes()));
            // The folders above it exist too, even without files of their own.
            while folder != "." {
                folder = module_of(folder);
                stamps.entry(folder.to_owned()).or_insert(0);
            }
        }
        stamps
    }
}

/// The folder of a path: `src/llm/client.rs` -> `src/llm`, `README.md` -> `.`.
pub fn module_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(folder, _)| folder)
}

fn read_file(path: &str, full: &Path, modified: u64, size: u64) -> FileEntry {
    let empty = FileEntry { modified, size, lines: 0, chunks: Vec::new() };
    let name = path.rsplit('/').next().unwrap_or(path);
    // A file that may hold keys, such as `.env`, is never copied into the index, where any grep finds it.
    if size > MAX_FILE_BYTES
        || crate::attachments::looks_secret(Path::new(name))
        || SKIPPED_NAMES.contains(&name)
        || SKIPPED_ENDINGS.iter().any(|end| name.ends_with(end))
    {
        return empty;
    }
    let Ok(bytes) = fs::read(full) else { return empty };
    if bytes[..bytes.len().min(8000)].contains(&0) {
        return empty;
    }
    let text = String::from_utf8_lossy(&bytes);
    FileEntry { modified, size, lines: text.lines().count() as u32, chunks: outline::chunks(path, &text) }
}

/// FNV-1a: a hash that stays the same across Rust versions, for file names.
fn fnv(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
}

impl Drop for Project {
    /// Saves what the last refreshes found, so that the next start does not read it again.
    fn drop(&mut self) {
        let index = self.index.get_mut().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(mut index) = index.filter(|index| index.dirty) {
            drop(self.save(&mut index));
        }
    }
}

/// The open projects, one index for each folder.
#[derive(Default)]
pub struct Projects {
    open: Mutex<HashMap<PathBuf, Arc<Project>>>,
}

impl Projects {
    pub fn get(&self, folder: &Path) -> Arc<Project> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.entry(folder.into()).or_insert_with(|| Arc::new(Project::new(folder))).clone()
    }

    /// Brings the index up to date on another thread. Does nothing if that is already happening.
    pub fn refresh_in_background(&self, folder: &Path) {
        let project = self.get(folder);
        thread::spawn(move || drop(project.with_fresh(|_| ())));
    }
}
