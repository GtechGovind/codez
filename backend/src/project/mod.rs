//! A small index of each project, so the agent does not have to explore the code at every task.
//!
//! It is built without any AI: files are cut into chunks by symbol ([`outline`]), and kept in
//! `<project>/.codez/index.db`, a SQLite file ([`store`]). The first open reads every file. After that only the files
//! whose size or time changed are read again. The agent gets a [`map`] in its prompt and asks the index
//! with the `search` tool ([`search`]). What it learns about a module it keeps with `remember`.
//!
//! See `.context/backend/stories/08-know-my-project.md`.

pub mod docs;
pub mod links;
pub mod map;
pub mod outline;
pub mod search;
mod store;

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

use anyhow::{Result, bail};

use links::{Edge, Link};
use outline::Chunk;
use store::Store;

/// The folder inside a project where its index is kept.
pub(crate) const STORE: &str = ".codez";
/// Folders outside the project whose files are indexed too, one on each line, in [`STORE`].
const LIBRARY_FILE: &str = "library.txt";
/// The index file in [`STORE`].
const INDEX_FILE: &str = "index.db";
/// What older versions kept there, removed when the index is opened.
const OLD_FILES: &[&str] = &["index.json", "index.json.bad"];
const MAX_FILE_BYTES: u64 = 1_000_000;
/// More files than this are not indexed, so that a folder such as the home folder stays usable.
const MAX_FILES: usize = 50_000;
/// Folders that are never code, also without a `.gitignore`.
pub(crate) const SKIPPED_FOLDERS: &[&str] = &[".git", STORE, "node_modules", "__pycache__", ".venv", "venv"];
/// A file changed less than this long ago may change again within the same time stamp, so it is read again
/// at the next refresh, the way git does.
const RACY: Duration = Duration::from_secs(2);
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
/// Where that note is kept, and what [`Project::remember`] returns for it: a name that cannot be a folder.
pub const PROJECT_KEY: &str = "(project)";
/// Longest note, so that notes cannot fill the map.
const NOTE_LIMIT: usize = 300;
/// What the agent sees when the index is not ready.
pub const BUSY: &str = "The project index is still being built. Use grep for now.";

#[derive(Default)]
pub struct Index {
    /// By path relative to the project, with `/`.
    files: BTreeMap<String, FileEntry>,
    /// By module.
    notes: BTreeMap<String, Note>,
    stats: Option<search::Stats>,
    /// Links between files that lead to a file of the project, made again when a file changes.
    edges: Vec<Edge>,
    /// The library folders, by the name their files have in the index: `@name/…`.
    libraries: Vec<(String, PathBuf)>,
    /// The project folder.
    root: PathBuf,
    /// Where it is kept. `None` if the file cannot be opened: the index then lives in memory only.
    store: Option<Store>,
}

pub struct FileEntry {
    modified: u64,
    size: u64,
    /// Number of lines. 0 for a file that is not indexed (binary, too large, a lock file).
    lines: u32,
    chunks: Vec<Chunk>,
    /// Its imports, or the files it names, as written.
    links: Vec<Link>,
}

/// A one-line summary of a module, written by the agent.
#[derive(Clone)]
pub struct Note {
    pub summary: String,
    /// The names of the folder's files when it was written. The note is dropped when a file is added
    /// to the folder or removed from it.
    stamp: u64,
}

/// The files and notes read from the [`Store`].
type Stored = (BTreeMap<String, FileEntry>, BTreeMap<String, Note>);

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
    /// Reads documents, which can take long, without holding the index for that long.
    reader: Arc<docs::Reader>,
}

impl Project {
    /// The index is kept in `.codez` inside the project. Nothing is read yet.
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
            file: folder.join(STORE).join(INDEX_FILE),
            index: Mutex::new(None),
            ready: AtomicBool::new(false),
            reader: Arc::default(),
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
    /// [`PROJECT_KEY`]. The folder may also be absolute, or written with `\\`.
    pub fn remember(&self, folder: &str, summary: &str) -> Result<Option<String>> {
        let folder = folder.trim().replace('\\', "/");
        // The real paths, so that `/var` and `/private/var` on macOS, or `c:\Work` and `C:\work` on
        // Windows, are the same.
        let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let path = Path::new(&folder);
        let (path, root) = if path.is_absolute() {
            (real(path), real(&self.folder))
        } else {
            (path.into(), self.folder.clone())
        };
        // By whole parts of the path: the root `/a/codez` is not the start of `/a/codez-old`.
        let folder = match path.strip_prefix(&root) {
            Ok(rest) if rest.as_os_str().is_empty() => ".".to_string(),
            Ok(rest) => rest.to_string_lossy().replace('\\', "/"),
            Err(_) => folder,
        };
        let folder = folder.as_str();
        let kept = self.with_fresh(|index| -> Result<String> {
            let kept = index.remember(folder, summary)?;
            if let Some(store) = &mut index.store {
                store.save([], &[], &index.notes, None)?;
            }
            Ok(kept)
        })?;
        kept.transpose()
    }

    /// Like [`Project::refresh`], but does nothing if another thread is using the index.
    fn refresh_if_idle(&self) {
        let mut index = match self.index.try_lock() {
            Ok(index) => index,
            Err(TryLockError::Poisoned(error)) => error.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        // An error shows again at the next refresh, where someone waits for it.
        let _ = self.refresh_locked(&mut index);
    }

    fn refresh_locked(&self, index: &mut Option<Index>) -> Result<Refreshed> {
        let index = index.get_or_insert_with(|| self.load());
        let mut refreshed = Refreshed::default();
        let mut seen = Vec::new();
        let mut changed = Vec::new();
        let now = SystemTime::now();
        let docs = Documents {
            folder: self.file.with_file_name("docs"),
            reader: &self.reader,
            until: Instant::now()
                + if self.ready.load(Ordering::Acquire) { docs::WAIT } else { docs::FIRST_WAIT },
        };
        index.libraries = self.libraries();
        index.root.clone_from(&self.folder);
        let mut found = self.walk(&self.folder, "");
        for (name, folder) in &index.libraries {
            found.extend(self.walk(folder, &format!("{name}/")));
        }
        found.truncate(MAX_FILES);
        for (path, full) in found {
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
                // A time in the future is not racy: else the file would be read again at every refresh.
                let is_racy = now.duration_since(time).is_ok_and(|age| age < RACY);
                let stamp = if is_racy { 0 } else { modified };
                let entry = read_file(&path, &full, (modified, meta.len()), stamp, &docs);
                index.files.insert(path.clone(), entry);
                changed.push(path.clone());
                refreshed.read += 1;
            }
        }
        seen.sort();
        let removed: Vec<String> =
            index.files.keys().filter(|path| seen.binary_search(path).is_err()).cloned().collect();
        for path in &removed {
            index.files.remove(path);
            if docs::is_document(path) {
                drop(fs::remove_file(docs.folder.join(format!("{path}.md"))));
            }
        }
        refreshed.removed = removed.len();

        if refreshed != Refreshed::default() {
            index.drop_stale_notes();
            index.stats = None;
            index.edges = index.resolve();
            if let Some(store) = &mut index.store {
                let changed = changed.iter().map(|path| (path.as_str(), &index.files[path]));
                // Not saving only costs reading the changed files again at the next start, because the
                // stored times are still the old ones. So a full disk must not stop the search.
                drop(store.save(changed, &removed, &index.notes, Some(&index.edges)));
            }
        }
        self.ready.store(true, Ordering::Release);
        Ok(refreshed)
    }

    /// Reads the stored index. A damaged file is put aside as `index.db.bad`, and the index is built again.
    fn load(&self) -> Index {
        for old in OLD_FILES {
            drop(fs::remove_file(self.file.with_file_name(old)));
        }
        let open = || -> Result<(Store, Stored)> {
            let store = Store::open(&self.file)?;
            let stored = store.load()?;
            Ok((store, stored))
        };
        let opened = open().or_else(|error| {
            if !self.file.exists() {
                return Err(error);
            }
            fs::rename(&self.file, self.file.with_extension("db.bad"))?;
            open()
        });
        let mut index = match opened {
            Ok((store, (files, notes))) => Index { files, notes, store: Some(store), ..Index::default() },
            Err(_) => Index::default(),
        };
        for entry in index.files.values_mut() {
            entry.chunks.iter_mut().for_each(Chunk::fill_terms);
        }
        index.edges = index.resolve();
        index
    }

    /// The folders listed in `.codez/library.txt` that exist, each with a name made from its own: `@specs`.
    /// Lines starting with `#` are comments.
    fn libraries(&self) -> Vec<(String, PathBuf)> {
        let text = fs::read_to_string(self.file.with_file_name(LIBRARY_FILE)).unwrap_or_default();
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let folder = self.folder.join(line);
            if !folder.is_dir() {
                continue;
            }
            let base =
                folder.file_name().map_or("library".into(), |name| name.to_string_lossy().into_owned());
            let mut name = format!("@{base}");
            let mut number = 2;
            while found.iter().any(|(known, _)| *known == name) {
                name = format!("@{base}-{number}");
                number += 1;
            }
            found.push((name, folder));
        }
        found
    }

    /// Files that git would track in `root`, named `prefix` and their path in it: `.gitignore` is followed,
    /// hidden files such as `.github` are kept.
    fn walk(&self, root: &Path, prefix: &str) -> Vec<(String, PathBuf)> {
        let walker = ignore::WalkBuilder::new(root)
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
                let relative = entry.path().strip_prefix(root).ok()?;
                let path = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                Some((format!("{prefix}{path}"), entry.into_path()))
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

    /// Where the agent reads a file of the index: the text of a document in `.codez/docs`, a file of a
    /// library by its full path, and any other file by its path in the project.
    pub fn readable(&self, path: &str) -> String {
        if docs::is_document(path) {
            return docs::text_path(path);
        }
        let library = self.libraries.iter().find_map(|(name, folder)| {
            let rest = path.strip_prefix(name.as_str())?.strip_prefix('/')?;
            let full = folder.join(rest).to_string_lossy().into_owned();
            // The agent reads it in bash, where `\` is an escape: Windows takes `/` too.
            Some(if cfg!(windows) { full.replace('\\', "/") } else { full })
        });
        library.unwrap_or_else(|| path.to_owned())
    }

    /// The links between files of the project: imports, and files named in documents.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    fn resolve(&self) -> Vec<Edge> {
        links::resolve(self.files.iter().map(|(path, entry)| (path.as_str(), entry.links.as_slice())))
    }

    /// Keeps a summary of a folder, or of the project with [`PROJECT_NOTE`]. A file path means its folder.
    /// Returns the folder, or [`PROJECT_KEY`] for the project.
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
            return Ok(PROJECT_KEY.into());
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

/// Where and how long a refresh reads documents.
struct Documents<'a> {
    /// Where their text is kept for the agent.
    folder: PathBuf,
    reader: &'a Arc<docs::Reader>,
    until: Instant,
}

/// Reads a file into chunks and links, with the time and size it has in `found`, and keeps `stamp` as its
/// time. A document is read as text, which is kept in `docs` for the agent.
fn read_file(path: &str, full: &Path, found: (u64, u64), stamp: u64, docs: &Documents) -> FileEntry {
    let (modified, size) = (stamp, found.1);
    let empty = FileEntry { modified, size, lines: 0, chunks: Vec::new(), links: Vec::new() };
    let name = path.rsplit('/').next().unwrap_or(path);
    let is_document = docs::is_document(path);
    // A file that may hold keys, such as `.env`, is never copied into the index, where any grep finds it.
    if size > if is_document { docs::MAX_BYTES } else { MAX_FILE_BYTES }
        || crate::attachments::looks_secret(Path::new(name))
        || SKIPPED_NAMES.contains(&name)
        || SKIPPED_ENDINGS.iter().any(|end| name.ends_with(end))
    {
        return empty;
    }
    let (text, as_path) = if is_document {
        let kept = docs.folder.join(format!("{path}.md"));
        match docs.reader.text(full, &kept, found.0, found.1, docs.until) {
            docs::Found::Text(text) => (text, format!("{path}.md")),
            docs::Found::Nothing => return empty,
            // A time of 0 never matches, so the next refresh asks again.
            docs::Found::Later => return FileEntry { modified: 0, ..empty },
        }
    } else {
        let Ok(bytes) = fs::read(full) else { return empty };
        if bytes[..bytes.len().min(8000)].contains(&0) {
            return empty;
        }
        (String::from_utf8_lossy(&bytes).into_owned(), path.to_owned())
    };
    FileEntry {
        modified,
        size,
        lines: text.lines().count() as u32,
        chunks: outline::chunks(&as_path, &text),
        links: links::links(&as_path, &text),
    }
}

/// FNV-1a: a hash that stays the same across Rust versions, for file names.
fn fnv(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))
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
        thread::spawn(move || project.refresh_if_idle());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_next_to_the_root_is_not_inside_it() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("codez");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let project = Project::new(&root);

        let next_to_it = format!("{}-old/src", root.display());
        assert!(project.remember(&next_to_it, "x").is_err(), "not taken as src");
        let inside = format!("{}/src", root.display());
        assert_eq!(project.remember(&inside, "x").unwrap().as_deref(), Some("src"));
    }

    #[cfg(unix)]
    #[test]
    fn an_absolute_folder_may_name_the_root_another_way() {
        let parent = tempfile::tempdir().unwrap();
        let root = parent.path().join("real");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        std::os::unix::fs::symlink(&root, parent.path().join("link")).unwrap();
        let project = Project::new(&parent.path().join("link"));

        let real = format!("{}/src", root.display());
        assert_eq!(project.remember(&real, "x").unwrap().as_deref(), Some("src"));
    }

    #[test]
    fn a_file_from_the_future_is_read_once() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("main.rs");
        fs::write(&file, "fn main() {}\n").unwrap();
        let future = SystemTime::now() + Duration::from_secs(3600);
        fs::File::options().write(true).open(&file).unwrap().set_modified(future).unwrap();
        let project = Project::new(folder.path());

        let mut index = None;
        assert_eq!(project.refresh_locked(&mut index).unwrap().read, 1);
        assert_eq!(project.refresh_locked(&mut index).unwrap().read, 0);
    }
}
