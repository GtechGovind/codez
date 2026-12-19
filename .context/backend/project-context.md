# Design: Mini RAG for each project

**Goal:** every project has a small index that Codez keeps on disk. It is built once, when the folder is
first opened, without any AI call. After that, only changed files are updated. The agent asks this index
instead of exploring the project with `ls`, `cat` and `grep` at the start of every task.

## 1. What we take from Microsoft

| Microsoft | Their idea | In Codez |
|---|---|---|
| **LazyGraphRAG** (Research, 2024) | Index **without an LLM**: concepts from NLP, a co-occurrence graph and communities. Indexing costs about the same as vector RAG, 0.1% of full GraphRAG | Index without an LLM: **symbols** are the concepts, **imports and calls** are the graph, **folders and modules** are the communities. Code already has this structure, so no clustering algorithm is needed |
| LazyGraphRAG | **Lazy:** spend LLM work only when a question needs it, never up front | No summaries are written up front. A module summary is written only after the agent has read that module, and it is stored for next time |
| LazyGraphRAG | Ranks **communities best-first** by their top chunks, and goes deeper only when nothing is found (iterative deepening) | Results are grouped by module, best module first. If a search finds little, it **expands along the graph** to callers, callees and imports |
| LazyGraphRAG | **One knob**, the relevance budget, sets cost against quality | One knob, `budget` (hits and graph depth), with a small default |
| **Azure AI Search agentic retrieval** | An LLM **splits the question into subqueries** and can use the chat history | The coding agent is already an LLM that knows the conversation, so **it** writes the subqueries. That costs no extra AI call |
| Azure | Subqueries run **in parallel**, each is **reranked**, then merged | `search` takes `queries: [...]`, runs them in parallel, reranks with BM25 and graph proximity, and merges duplicates |
| Azure | Returns **references and an activity log**, with no synthesis at "minimal" effort | Returns `path:line`, the symbol and a preview, with no synthesis. The agent reads the exact lines it wants |

Two things are deliberately **not** taken: full GraphRAG's LLM-written summaries of the whole corpus
(expensive, and stale after every commit), and a cloud vector store. Everything stays local and plain Rust.

## 2. The whole picture

```mermaid
flowchart TB
    subgraph Build["Index: once, then changed files only (no AI)"]
        G[git ls-files + stat<br/>milliseconds] -->|changed files only| C[chunk by symbol]
        C --> T[terms: split identifiers]
        C --> E[edges: imports, calls, defines]
        T --> DB[(index.db<br/>SQLite FTS5 + edges)]
        E --> DB
        DB --> MAP[map.md<br/>~1.5k tokens]
    end
    subgraph Ask["Every task (agentic)"]
        P[prompt + map + notes<br/>cached prefix] --> A{coding agent}
        A -->|"search {queries:[a,b,c]}"| R[parallel BM25<br/>+ graph expand<br/>+ rerank + merge]
        R --> DB
        R -->|"refs grouped by module"| A
        A -->|sed -n lines| F[(files)]
        A -->|"remember {module, summary}"| DB
    end
```

> **As built:** the index is `<project>/.codez/index.db`, SQLite through `rusqlite` (bundled), in `project/store.rs`:
> tables `files`, `chunks`, `idents` (the names each chunk uses), `links` (imports and paths named in documents,
> as written), `edges` (where they lead), `notes`, and the view `uses` (chunk → symbol). Only changed files are
> written, in one transaction per refresh. It replaced the first `index.json`, which is deleted when found.
> Search is still BM25 written in Rust over the index loaded in memory (about 9 ms on 360 files), with a bonus
> for doc comments and for folders whose `remember` note has the terms. Few hits follow the graph up to 2 steps:
> symbols, imports (`project/links.rs`: Rust, JS/TS, Python) and documents that name the file.
> Documents (`project/docs.rs`: PDF, DOCX, PPTX, XLSX/XLS/ODS) are read as Markdown into `.codez/docs/<path>.md`
> with `## Page N` / `## Slide N` / `## Sheet: X` headings, and their hits quote the matching line. Folders listed
> in `.codez/library.txt` are indexed as `@name/…`. No embeddings yet: a `vectors` table can be added later.
> The tool argument is `folder`, not `module`. Acceptance criteria and tests are in
> [stories/08-know-my-project.md](stories/08-know-my-project.md), which replaces section 8 below.

## 3. The index (on disk)

Original design (see the note above for what was built; the file is now `<project>/.codez/index.json`): one SQLite file, which needs the `rusqlite` crate with
the bundled feature. FTS5 provides BM25 ranking, so no search code has to be written by hand.

```sql
files    (path PRIMARY KEY, mtime, size, hash, lang, module)
chunks   (id, path, start, end, kind, name, signature, text)      -- one per symbol, or 60-line windows
chunks_fts USING fts5(name, path, signature, text)                 -- BM25, weights name > path > text
edges    (from_chunk, to_name, kind)                               -- imports | calls | defines
notes    (module PRIMARY KEY, summary, written_at, files_hash)     -- lazy summaries and facts
meta     (key, value)                                              -- git head, schema version
```

- **Chunks:** a regex outline per language finds `fn`, `struct`, `class`, `def`, `export` and similar.
  Each symbol runs to the next one. Tree-sitter can replace the regexes later behind the same function.
- **Terms:** identifiers are split, so `runTask`, `run_task` and `RunTask` all become `run task`.
- **Edges:** imports (`use`, `import`, `require`) and calls (the names of other symbols found in a chunk).
  This is coarse, but it is enough to say "what is around this".
- **Modules = communities:** the folder, or the crate or package. This gives a hierarchy for free.

### Never a full scan again

| When | What runs | Cost |
|---|---|---|
| First time a folder is opened | Full build in the background (about 1 s per 10k files) | Once |
| A session opens, and before each `search` | Compare `git ls-files` with mtime and size, then re-chunk only the files that differ | Milliseconds |
| Files deleted or renamed | Remove their rows and edges | Milliseconds |
| Schema version changes | Rebuild | Rare |

A file watcher (the `notify` crate) is an option for later. The stat check is simple and is already fast enough.

## 4. The two tools

```rust
// tools/search.rs
ToolSpec {
    name: "search",
    description: "Search this project's index. Give 1-5 short queries (names, words, paths) for the \
        parts of your question. Returns path:line refs grouped by module, best first, with neighbours \
        (callers, callees) when hits are few. Read the lines you need with bash afterwards.",
    input: json!({ "type": "object", "required": ["queries"], "properties": {
        "queries": { "type": "array", "items": { "type": "string" }, "maxItems": 5 },
        "budget":  { "type": "integer", "description": "Max refs, default 12" } } }),
}

// tools/remember.rs: the lazy part
ToolSpec {
    name: "remember",
    description: "Store a one-line summary of a module, or a fact about the project, after you have read it. \
        It is shown in the map of future sessions.",
    input: json!({ "type": "object", "required": ["module", "summary"], "properties": {
        "module": { "type": "string" }, "summary": { "type": "string" } } }),
}
```

What `search` does, step by step (fixed code, about 150 lines):

1. **Parallel:** run each query against FTS5 and take the top 20 each.
2. **Merge:** score = the best BM25 score + a small bonus for each query that also hit the chunk.
   Remove duplicates.
3. **Best-first by module:** rank modules by their top chunks, then fill the budget module by module.
4. **Deepen if thin:** fewer than 3 good hits means follow the edges one step (callers, callees, imports)
   and add those, marked `(related)`.
5. **References only:** return one line per hit, plus an activity line.

```
search: 3 queries, 41 hits, 9 shown, expanded 0
backend/src/llm (retries and errors)
  client.rs:81   pub async fn send(...)          retries with RETRY_WAITS
  client.rs:26   const RETRY_WAITS               waits before each new try
  error.rs:12    pub enum ErrorKind              Refused, Overloaded, Auth
backend/src/agent.rs
  agent.rs:51    Err(error) if error.kind == ErrorKind::Refused ...
```

Module summaries that were saved with `remember` appear in brackets next to the module. A summary is
dropped when the module's `files_hash` changes, so stale knowledge goes away on its own.

## 5. The map in the prompt (Layer 0)

Built from the index, so building it costs no extra work: languages, build and test commands, and modules
with their main symbols and remembered summaries. It has a budget of about 1,500 tokens, so small folders
are folded into one line each. **It is frozen for the session** so that the provider cache keeps working.
Search results come back as tool output, so they are always fresh.

## 6. How it plugs in

```diff
 // backend.rs
+ projects: Projects,                          // folder -> Arc<ProjectIndex>, opened lazily
  create_session / open_session:
+     self.projects.open_in_background(&folder); // build or update, on a blocking thread
  send():
-     let tools = Tools::new(&folder, &settings)?;
+     let index = self.projects.get(&folder);
+     let tools = Tools::new(&folder, &settings, index.clone())?;

 // agent.rs  prompt()
+     .replace("{project}", &session.frozen_map(&index))

 // tools/mod.rs
-     vec![bash::spec()]
+     vec![bash::spec(), search::spec(), remember::spec()]
```

```
backend/src/project/
├─ mod.rs      ProjectIndex::open(folder), update(), map()
├─ scan.rs     git ls-files / ignore walk, stat diff
├─ outline.rs  symbols, imports and calls per language (regex)
├─ store.rs    SQLite schema and queries
└─ search.rs   parallel queries, merge, best-first, deepen
```

`prompts/system_prompt.md` gets one short section: *"Start from the project map. Use `search` with a few short
queries, then read only the lines you need. After you understand a module, `remember` it in one line."*

If the index is still being built, `search` says so, and the agent uses `grep`. Nothing ever waits for it.

## 7. Why it costs less

- **Indexing:** $0. No AI call ever runs during indexing, which is LazyGraphRAG's main point.
- **Query planning:** $0 extra. Azure pays for a separate planner LLM, but here the coding agent writes
  the subqueries inside its normal turn.
- **Exploring:** a single `search` call returns references for 3-5 subqueries, instead of several turns
  of `ls`, `cat` and `grep`, each of which resends the whole transcript.
- **Knowledge builds up:** what `remember` stored makes later sessions start further along.

These are expectations and have not been measured. Check them with the usage that Codez already records
(see TC 7).

## 8. Story 8: Know my project

**As a** user, **I want** each project to have its own small index, **so that** the agent knows my code
without exploring it every time, and tasks cost less.

- **AC1** The first time a folder is opened, the index is built in the background with no AI call, and the app never waits for it.
- **AC2** After that, only changed, added or deleted files are processed.
- **AC3** `search` takes several queries, runs them in parallel, and returns merged `path:line` refs grouped by module, best first.
- **AC4** When hits are few, it adds related code by following imports and calls.
- **AC5** `remember` stores module summaries, they appear in later maps, and they are dropped when the module changes.
- **AC6** The map in the prompt stays within its budget and does not change during a session.
- **AC7** Ignored, binary and very large files are never indexed.

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Open a temp repo | index.db exists, no AI request | `opening_a_folder_builds_the_index` |
| 2 | 2 | Change one file, reopen | Only that file is re-chunked | `only_changed_files_are_indexed` |
| 3 | 3 | `queries: ["run task", "tool output"]` | `agent.rs run_task` and `run_tools` first, no duplicates | `subqueries_are_merged_and_ranked` |
| 4 | 4 | Search a rare name with 1 hit | Its callers are added as related | `few_hits_expand_along_the_graph` |
| 5 | 5 | Remember, change the module, rebuild the map | Summary shown, then dropped | `stale_summaries_are_dropped` |
| 6 | 6 | Two turns, a file changes between them | Same system prompt | `the_map_is_frozen_for_a_session` |
| 7 | all | 15 tasks on 3 repos, with and without the feature | Fewer turns, less cost, same success | manual, compare usage |

## 9. Build order

1. `scan` + `outline` + `store`, incremental updates, and the map in the prompt.
2. The `search` tool (parallel, merge, best-first, deepen).
3. `remember` and stale-summary dropping.
4. Measure with TC 7. Then decide on tree-sitter, a file watcher, or optional embeddings (Ollama,
   mixed into the ranking), and only where the measurements show a miss.
