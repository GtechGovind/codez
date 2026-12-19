//! The index on disk: one SQLite file, `<project>/.codez/index.db`.
//!
//! The tables keep what [`super::Index`] holds in memory, and the relations between code: each chunk's
//! identifiers are rows of `idents`, so "what uses X" and "where is X defined" are plain queries, and the
//! view `uses` joins them into edges from a chunk to the symbols it uses. `links` keeps each file's imports
//! and the files a document names as they are written, and `edges` where they lead: a file of the project.
//! Only the files that changed are written, in one transaction for each refresh, and the edges again.
//!
//! The file is a cache: a damaged one is put aside and built again, and another [`VERSION`] means a rebuild.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use super::{
    FileEntry, Note, Stored,
    links::{Edge, Kind, Link},
    outline::Chunk,
};

/// Change this when the tables change. A file with another version is emptied and built again.
const VERSION: i64 = 4;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files (
    path     TEXT PRIMARY KEY,
    modified INTEGER NOT NULL,
    size     INTEGER NOT NULL,
    lines    INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chunks (
    id        INTEGER PRIMARY KEY,
    path      TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
    start     INTEGER NOT NULL,
    end       INTEGER NOT NULL,
    kind      TEXT NOT NULL,
    name      TEXT NOT NULL,
    signature TEXT NOT NULL,
    doc       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS chunks_by_path ON chunks(path);
CREATE INDEX IF NOT EXISTS chunks_by_name ON chunks(name);
CREATE TABLE IF NOT EXISTS idents (
    chunk INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
    ident TEXT NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (chunk, ident)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS idents_by_ident ON idents(ident);
CREATE TABLE IF NOT EXISTS links (
    path   TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
    line   INTEGER NOT NULL,
    kind   TEXT NOT NULL,
    target TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS links_by_path ON links(path);
-- Made again from `links` whenever a file changes, because a link may lead to a file added later.
CREATE TABLE IF NOT EXISTS edges (
    from_path TEXT NOT NULL,
    line      INTEGER NOT NULL,
    kind      TEXT NOT NULL,
    to_path   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS edges_from ON edges(from_path);
CREATE INDEX IF NOT EXISTS edges_to ON edges(to_path);
CREATE TABLE IF NOT EXISTS notes (
    module  TEXT PRIMARY KEY,
    summary TEXT NOT NULL,
    stamp   INTEGER NOT NULL
);
-- A chunk uses a symbol when one of its identifiers is the name of that symbol.
CREATE VIEW IF NOT EXISTS uses AS
    SELECT i.chunk AS from_chunk, d.id AS to_chunk, i.ident AS name
    FROM idents i JOIN chunks d ON d.name = i.ident
    WHERE d.kind NOT IN ('head', 'text', 'section') AND d.id <> i.chunk;
";

pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the file, or makes it with its folder. The folder gets a `.gitignore`, so that the index
    /// stays out of git without touching the project's own one.
    pub fn open(file: &Path) -> Result<Self> {
        let folder = file.parent().expect("the file is in a folder");
        fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
        let ignore = folder.join(".gitignore");
        if !ignore.exists() {
            fs::write(&ignore, "*\n").with_context(|| format!("could not write {}", ignore.display()))?;
        }
        let connection =
            Connection::open(file).with_context(|| format!("could not open {}", file.display()))?;
        // A cache: losing the last write only means reading those files again.
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version != VERSION {
            connection.execute_batch(
                "DROP VIEW IF EXISTS uses; DROP TABLE IF EXISTS idents; DROP TABLE IF EXISTS chunks;
                 DROP TABLE IF EXISTS links; DROP TABLE IF EXISTS edges;
                 DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS notes;",
            )?;
        }
        connection.execute_batch(SCHEMA)?;
        connection.execute_batch(&format!("PRAGMA user_version = {VERSION}"))?;
        Ok(Self { connection })
    }

    /// Everything that is stored. The chunks' search terms are not filled.
    pub fn load(&self) -> Result<Stored> {
        let mut files = BTreeMap::new();
        let mut statement = self.connection.prepare("SELECT path, modified, size, lines FROM files")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let entry = FileEntry {
                modified: row.get::<_, i64>(1)? as u64,
                size: row.get::<_, i64>(2)? as u64,
                lines: row.get(3)?,
                chunks: Vec::new(),
                links: Vec::new(),
            };
            files.insert(row.get::<_, String>(0)?, entry);
        }

        // By id, which is the order they were written in.
        let mut place: HashMap<i64, (String, usize)> = HashMap::new();
        let mut statement = self
            .connection
            .prepare("SELECT id, path, start, end, kind, name, signature, doc FROM chunks ORDER BY id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(1)?;
            let Some(entry) = files.get_mut(&path) else { continue };
            entry.chunks.push(Chunk {
                start: row.get(2)?,
                end: row.get(3)?,
                kind: row.get(4)?,
                name: row.get(5)?,
                signature: row.get(6)?,
                doc: row.get(7)?,
                idents: BTreeMap::new(),
                terms: HashMap::new(),
                name_terms: Vec::new(),
                doc_terms: Vec::new(),
                length: 0,
            });
            place.insert(row.get(0)?, (path, entry.chunks.len() - 1));
        }

        let mut statement = self.connection.prepare("SELECT chunk, ident, count FROM idents")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let Some((path, at)) = place.get(&row.get::<_, i64>(0)?) else { continue };
            let chunk = &mut files.get_mut(path).expect("placed above").chunks[*at];
            chunk.idents.insert(row.get(1)?, row.get(2)?);
        }

        let mut statement =
            self.connection.prepare("SELECT path, line, kind, target FROM links ORDER BY rowid")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            let (Some(entry), Some(kind)) = (files.get_mut(&path), Kind::of(&row.get::<_, String>(2)?))
            else {
                continue;
            };
            entry.links.push(Link { line: row.get(1)?, kind, target: row.get(3)? });
        }

        let mut notes = BTreeMap::new();
        let mut statement = self.connection.prepare("SELECT module, summary, stamp FROM notes")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let note = Note { summary: row.get(1)?, stamp: row.get::<_, i64>(2)? as u64 };
            notes.insert(row.get::<_, String>(0)?, note);
        }
        Ok((files, notes))
    }

    /// Writes the files that were read again, removes the ones that are gone, keeps `notes`, and the
    /// `edges` if they are given, in one transaction.
    pub fn save<'a>(
        &mut self,
        changed: impl IntoIterator<Item = (&'a str, &'a FileEntry)>,
        removed: &[String],
        notes: &BTreeMap<String, Note>,
        edges: Option<&[Edge]>,
    ) -> Result<()> {
        let transaction = self.connection.transaction()?;
        {
            let mut remove = transaction.prepare_cached("DELETE FROM files WHERE path = ?1")?;
            let mut file = transaction
                .prepare_cached("INSERT INTO files (path, modified, size, lines) VALUES (?1, ?2, ?3, ?4)")?;
            let mut chunk = transaction.prepare_cached(
                "INSERT INTO chunks (path, start, end, kind, name, signature, doc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            let mut ident =
                transaction.prepare_cached("INSERT INTO idents (chunk, ident, count) VALUES (?1, ?2, ?3)")?;
            let mut link = transaction
                .prepare_cached("INSERT INTO links (path, line, kind, target) VALUES (?1, ?2, ?3, ?4)")?;
            for path in removed {
                remove.execute([path])?;
            }
            for (path, entry) in changed {
                // Its chunks and their identifiers go with it.
                remove.execute([path])?;
                file.execute(params![path, entry.modified as i64, entry.size as i64, entry.lines])?;
                for part in &entry.chunks {
                    chunk.execute(params![
                        path,
                        part.start,
                        part.end,
                        part.kind,
                        part.name,
                        part.signature,
                        part.doc
                    ])?;
                    let id = transaction.last_insert_rowid();
                    for (name, count) in &part.idents {
                        ident.execute(params![id, name, count])?;
                    }
                }
                for written in &entry.links {
                    link.execute(params![path, written.line, written.kind.name(), written.target])?;
                }
            }
            if let Some(edges) = edges {
                transaction.execute("DELETE FROM edges", [])?;
                let mut add = transaction.prepare_cached(
                    "INSERT INTO edges (from_path, line, kind, to_path) VALUES (?1, ?2, ?3, ?4)",
                )?;
                for edge in edges {
                    add.execute(params![edge.from, edge.line, edge.kind.name(), edge.to])?;
                }
            }
            transaction.execute("DELETE FROM notes", [])?;
            let mut note = transaction
                .prepare_cached("INSERT INTO notes (module, summary, stamp) VALUES (?1, ?2, ?3)")?;
            for (module, kept) in notes {
                note.execute(params![module, kept.summary, kept.stamp as i64])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }
}
