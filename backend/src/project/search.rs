//! Ranked search over the index, for the `search` tool.
//!
//! The agent splits its question into a few short queries, the way Azure AI Search's agentic retrieval
//! does with an extra AI call. Each query is ranked with BM25, with a bonus for symbol names and paths,
//! and the results are merged so that every query gets its share and no module fills the list. As in
//! Microsoft's LazyGraphRAG, hits far below the best are dropped, and when there are few hits the search goes
//! further along the code graph, up to [`STEPS`] steps: what uses the hits and what they use, the files they
//! import or that import them, and the documents that name their file.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
};

use super::{
    Index,
    links::{Kind, neighbours},
    module_of,
    outline::{Chunk, split},
};

const K1: f64 = 1.2;
const B: f64 = 0.75;
const PER_QUERY: usize = 20;
/// Hits taken from one module before the other modules get their turn.
const PER_MODULE: usize = 5;
/// Fewer hits than this, and related code is added.
const FEW: usize = 3;
/// How far related code is followed: a second step only when the first found too little.
const STEPS: usize = 2;
/// Hits with less than this part of the best score are noise, such as a match on the folder name only.
const RELEVANT: f64 = 0.2;
/// Tests repeat the names of what they test, so they come after the code unless the query asks for tests.
const TEST_WEIGHT: f64 = 0.5;
const TEST_TERMS: &[&str] = &["test", "spec", "fixture"];
pub const DEFAULT_BUDGET: usize = 12;
const MAX_BUDGET: usize = 40;
const STOPWORDS: &[&str] = &[
    "the", "an", "of", "to", "in", "for", "and", "or", "is", "are", "how", "what", "where", "which", "with",
    "on", "by", "it", "this", "that", "be", "do", "does", "from", "at", "as", "code", "file", "when", "why",
    "who", "there", "about", "into",
];

/// Numbers about the whole index that BM25 needs. Made again after the index changes.
pub struct Stats {
    chunks: f64,
    average_length: f64,
    /// In how many chunks each term appears.
    frequency: HashMap<String, u32>,
}

impl Stats {
    fn of(index: &Index) -> Self {
        let (mut chunks, mut length, mut frequency) = (0.0, 0.0, HashMap::<String, u32>::new());
        for chunk in index.files.values().flat_map(|entry| &entry.chunks) {
            chunks += 1.0;
            length += f64::from(chunk.length);
            let terms: HashSet<&String> = chunk.terms.keys().chain(&chunk.name_terms).collect();
            for term in terms {
                *frequency.entry(term.clone()).or_default() += 1;
            }
        }
        // Never 0: chunks without any identifier have a length of 0.
        let average_length = if length > 0.0 { length / chunks } else { 1.0 };
        Self { chunks, average_length, frequency }
    }

    fn idf(&self, term: &str) -> f64 {
        let found = f64::from(self.frequency.get(term).copied().unwrap_or(0));
        (1.0 + (self.chunks - found + 0.5) / (found + 0.5)).ln()
    }
}

#[derive(Clone)]
struct Hit<'a> {
    path: &'a str,
    chunk: &'a Chunk,
    /// Why a related hit was added.
    related: Option<String>,
}

/// The answer for the agent: one line for each hit, grouped by module.
pub fn search(index: &mut Index, queries: &[String], budget: Option<usize>) -> String {
    let budget = budget.unwrap_or(DEFAULT_BUDGET).clamp(1, MAX_BUDGET);
    let queries: Vec<Vec<String>> =
        queries.iter().map(|query| query_terms(query)).filter(|terms| !terms.is_empty()).collect();
    if queries.is_empty() {
        return "Give at least one query with words or names.".into();
    }
    if index.stats.is_none() {
        index.stats = Some(Stats::of(index));
    }
    let stats = index.stats.as_ref().expect("just made");
    // What the agent wrote about a folder with `remember` says what its code is for.
    let note_terms: HashMap<&str, Vec<String>> =
        index.notes.iter().map(|(module, note)| (module.as_str(), split(&note.summary))).collect();
    let files: Vec<(&str, Vec<String>, &[Chunk])> = index
        .files
        .iter()
        .map(|(path, entry)| (path.as_str(), split(path), entry.chunks.as_slice()))
        .collect();
    let all: Vec<(&str, &[String], &Chunk)> = files
        .iter()
        .flat_map(|(path, path_terms, chunks)| {
            chunks.iter().map(move |chunk| (*path, path_terms.as_slice(), chunk))
        })
        .collect();

    // Each query on its own: its best chunks, without the noise far below its best one.
    let mut lists: Vec<Vec<(usize, f64)>> = Vec::new();
    for terms in &queries {
        let wants_tests = terms.iter().any(|term| TEST_TERMS.contains(&term.as_str()));
        let weight = |path_terms: &[String]| {
            let is_test = path_terms.iter().any(|term| TEST_TERMS.contains(&term.as_str()));
            if is_test && !wants_tests { TEST_WEIGHT } else { 1.0 }
        };
        let mut scored: Vec<(usize, f64)> = all
            .iter()
            .enumerate()
            .map(|(at, (path, path_terms, chunk))| {
                let note = note_terms.get(module_of(path)).map_or(&[][..], Vec::as_slice);
                (at, score(stats, terms, path_terms, note, chunk) * weight(path_terms))
            })
            .filter(|(_, score)| *score > 0.0)
            .collect();
        sort(&mut scored);
        scored.truncate(PER_QUERY);
        let best = scored.first().map_or(0.0, |(_, score)| *score);
        scored.retain(|(_, score)| *score >= best * RELEVANT);
        lists.push(scored);
    }
    let candidates = lists.iter().flatten().map(|(at, _)| at).collect::<HashSet<_>>().len();

    let mut hits: Vec<Hit> = pick(&all, &lists, budget)
        .into_iter()
        .map(|at| Hit { path: all[at].0, chunk: all[at].2, related: None })
        .collect();
    let chunks_of: HashMap<&str, &[Chunk]> = files.iter().map(|(path, _, chunks)| (*path, *chunks)).collect();
    let around = neighbours(&index.edges);
    let graph = Graph { all: &all, chunks_of: &chunks_of, around: &around };
    let mut from = hits.clone();
    for _ in 0..STEPS {
        if hits.len() >= FEW || from.is_empty() {
            break;
        }
        let found = graph.related(&from, &hits, budget.saturating_sub(hits.len()));
        hits.extend(found.iter().cloned());
        from = found;
    }
    if hits.is_empty() {
        return "search: no matches. Try other words, or use grep.".into();
    }
    let terms: HashSet<&String> = queries.iter().flatten().collect();
    format(index, &hits, &terms, queries.len(), candidates)
}

fn query_terms(query: &str) -> Vec<String> {
    // Compared after stemming, the same way: `does` becomes `doe`.
    let stopwords: HashSet<String> = STOPWORDS.iter().flat_map(|word| split(word)).collect();
    let mut terms = split(query);
    terms.retain(|term| !stopwords.contains(term));
    let mut seen = HashSet::new();
    terms.retain(|term| seen.insert(term.clone()));
    terms
}

/// BM25 on the chunk's text, a bonus for its name, its doc comment and its path, and more for chunks that have
/// more of the terms. A chunk that matches gets more when its folder's note has the terms too.
fn score(
    stats: &Stats,
    terms: &[String],
    path_terms: &[String],
    note_terms: &[String],
    chunk: &Chunk,
) -> f64 {
    let (mut total, mut matched) = (0.0, 0.0);
    let length = f64::from(chunk.length) / stats.average_length;
    for term in terms {
        let idf = stats.idf(term);
        let count = f64::from(chunk.terms.get(term).copied().unwrap_or(0));
        let mut part = idf * count * (K1 + 1.0) / (count + K1 * (1.0 - B + B * length));
        if chunk.name_terms.contains(term) {
            part += 2.0 * idf;
        }
        if chunk.doc_terms.contains(term) {
            part += idf;
        }
        if path_terms.contains(term) {
            part += 0.5 * idf;
        }
        if part > 0.0 {
            matched += 1.0;
        }
        total += part;
    }
    // Only for chunks that match: else the note would bring in every chunk of its folder.
    let in_note = terms.iter().filter(|term| note_terms.contains(term)).count() as f64;
    let note_bonus = if total > 0.0 { 1.0 + 0.5 * in_note / terms.len() as f64 } else { 1.0 };
    total * note_bonus * matched / terms.len() as f64
}

/// Every query gets its turn: the best hit of each, then the second of each, and so on, with at most a few
/// from one module. What is left of the budget goes to the rest, best first.
fn pick(all: &[(&str, &[String], &Chunk)], lists: &[Vec<(usize, f64)>], budget: usize) -> Vec<usize> {
    let mut taken: HashMap<&str, usize> = HashMap::new();
    let mut picked: Vec<usize> = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for rank in 0..longest {
        for list in lists {
            let Some(&(at, _)) = list.get(rank) else { continue };
            let count = taken.entry(module_of(all[at].0)).or_default();
            if picked.len() < budget && *count < PER_MODULE && !picked.contains(&at) {
                *count += 1;
                picked.push(at);
            }
        }
    }
    // Scores of different queries are not on one scale, so each is measured against its own best.
    let mut rest: Vec<(usize, f64)> = lists
        .iter()
        .flat_map(|list| {
            let best = list.first().map_or(1.0, |(_, score)| *score);
            list.iter().map(move |(at, score)| (*at, score / best))
        })
        .filter(|(at, _)| !picked.contains(at))
        .collect();
    sort(&mut rest);
    for (at, _) in rest {
        if picked.len() < budget && !picked.contains(&at) {
            picked.push(at);
        }
    }
    picked
}

/// What search needs to follow related code.
struct Graph<'g, 'a> {
    all: &'g [(&'a str, &'a [String], &'a Chunk)],
    chunks_of: &'g HashMap<&'a str, &'a [Chunk]>,
    around: &'g BTreeMap<&'a str, Vec<(&'a str, u32, Kind, bool)>>,
}

impl<'a> Graph<'_, 'a> {
    /// One step along the graph from `from`, leaving out what is `shown` already: the symbols that use a hit
    /// and that a hit uses, then the files linked to a hit's file.
    fn related(&self, from: &[Hit<'a>], shown: &[Hit<'a>], room: usize) -> Vec<Hit<'a>> {
        let mut found: Vec<Hit> = Vec::new();
        let known = |path: &str, chunk: &Chunk, found: &[Hit]| {
            shown.iter().chain(found).any(|hit| hit.path == path && hit.chunk.start == chunk.start)
        };
        for (path, chunk, why) in self.symbols(from).into_iter().chain(self.files(from)) {
            if found.len() >= room {
                break;
            }
            if !known(path, chunk, &found) {
                found.push(Hit { path, chunk, related: Some(why) });
            }
        }
        found
    }

    /// The symbols that use a hit, and the symbols that a hit uses.
    fn symbols(&self, from: &[Hit<'a>]) -> Vec<(&'a str, &'a Chunk, String)> {
        // A name defined in many places, such as `new` or `parse`, says nothing about which one is meant.
        let mut definitions: HashMap<&str, usize> = HashMap::new();
        for (_, _, chunk) in self.all.iter().filter(|(_, _, chunk)| chunk.is_symbol()) {
            *definitions.entry(chunk.name.as_str()).or_default() += 1;
        }
        let is_clear = |name: &str| definitions.get(name).is_some_and(|count| *count <= 2);
        let mut found = Vec::new();
        for hit in from.iter().filter(|hit| hit.chunk.is_symbol()) {
            for (path, _, chunk) in self.all.iter().filter(|(_, _, chunk)| chunk.is_symbol()) {
                // Its own name is in its text too, so a symbol of the same name is neither.
                if chunk.name == hit.chunk.name {
                    continue;
                }
                if is_clear(&hit.chunk.name) && chunk.idents.contains_key(&hit.chunk.name) {
                    found.push((*path, *chunk, format!("uses {}", hit.chunk.name)));
                } else if is_clear(&chunk.name) && hit.chunk.idents.contains_key(&chunk.name) {
                    found.push((*path, *chunk, format!("used by {}", hit.chunk.name)));
                }
            }
        }
        found
    }

    /// Along the links of a hit's file: the part of an imported file that the hit uses, a file that the hit's
    /// lines name, the part of an importing file that uses the hit, and the section of a document that names
    /// the hit's file.
    fn files(&self, from: &[Hit<'a>]) -> Vec<(&'a str, &'a Chunk, String)> {
        let mut found = Vec::new();
        for hit in from {
            let name = hit.path.rsplit('/').next().unwrap_or(hit.path);
            for &(other, line, kind, goes_out) in self.around.get(hit.path).into_iter().flatten() {
                let Some(chunks) = self.chunks_of.get(other) else { continue };
                let in_hit = (hit.chunk.start..=hit.chunk.end).contains(&line);
                let picked = if goes_out {
                    let used = chunks
                        .iter()
                        .find(|chunk| chunk.is_symbol() && hit.chunk.idents.contains_key(&chunk.name));
                    let why = match kind {
                        Kind::Import => format!("imported by {name}"),
                        Kind::Mention => format!("named in {name}"),
                    };
                    used.or(chunks.first().filter(|_| in_hit)).map(|chunk| (chunk, why))
                } else {
                    let uses = chunks.iter().find(|chunk| {
                        chunk.is_symbol()
                            && hit.chunk.is_symbol()
                            && chunk.idents.contains_key(&hit.chunk.name)
                    });
                    let at_line = chunks.iter().find(|chunk| (chunk.start..=chunk.end).contains(&line));
                    match kind {
                        Kind::Import => uses.map(|chunk| (chunk, format!("imports {name}"))),
                        Kind::Mention => at_line.map(|chunk| (chunk, format!("names {name}"))),
                    }
                };
                if let Some((chunk, why)) = picked {
                    found.push((other, chunk, why));
                }
            }
        }
        found
    }
}

/// The longest quote shown for a hit in a document.
const QUOTE_LIMIT: usize = 100;

fn format(
    index: &Index,
    hits: &[Hit],
    terms: &HashSet<&String>,
    queries: usize,
    candidates: usize,
) -> String {
    let mut texts: HashMap<String, Option<String>> = HashMap::new();
    let related = hits.iter().filter(|hit| hit.related.is_some()).count();
    let mut text = format!(
        "search: {queries} {}, {candidates} candidates, {} shown{}. Read a hit with: sed -n START,ENDp PATH\n",
        if queries == 1 { "query" } else { "queries" },
        hits.len() - related,
        if related > 0 { format!(", {related} related") } else { String::new() },
    );
    let mut modules: Vec<&str> = Vec::new();
    for hit in hits {
        let module = module_of(hit.path);
        if !modules.contains(&module) {
            modules.push(module);
        }
    }
    for module in modules {
        text.push_str(module);
        text.push('/');
        if let Some(note) = index.notes.get(module) {
            text.push_str(&format!(" ({})", note.summary));
        }
        text.push('\n');
        for hit in hits.iter().filter(|hit| module_of(hit.path) == module) {
            let chunk = hit.chunk;
            let path = index.readable(hit.path);
            text.push_str(&format!("  {path}:{}-{}  {}", chunk.start, chunk.end, chunk.signature));
            if !chunk.doc.is_empty() {
                text.push_str(&format!("  // {}", chunk.doc));
            }
            // A heading or a window of text says little: the line that matched is the evidence.
            if !chunk.is_symbol() {
                let file = texts
                    .entry(path.clone())
                    .or_insert_with(|| fs::read_to_string(index.root.join(&path)).ok());
                if let Some(line) = file.as_deref().and_then(|file| quote(file, chunk, terms)) {
                    text.push_str(&format!("  \"{line}\""));
                }
            }
            if let Some(why) = &hit.related {
                text.push_str(&format!("  (related: {why})"));
            }
            text.push('\n');
        }
    }
    text
}

/// The first line of the chunk below its heading that has a term of the query, cut to [`QUOTE_LIMIT`].
fn quote(file: &str, chunk: &Chunk, terms: &HashSet<&String>) -> Option<String> {
    // Saturating: the numbers come from the index file, which may be damaged.
    let length = chunk.end.saturating_sub(chunk.start).saturating_add(1);
    let lines = file.lines().skip((chunk.start as usize).saturating_sub(1)).take(length as usize);
    let line = lines
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != chunk.signature)
        .find(|line| split(line).iter().any(|term| terms.contains(term)))?;
    let line = line.replace('"', "'");
    Some(match line.char_indices().nth(QUOTE_LIMIT) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    })
}

fn sort(scored: &mut [(usize, f64)]) {
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
}
