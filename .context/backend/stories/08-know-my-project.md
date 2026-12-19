# Story 8: Know my project

**As a** user, **I want** each project to have its own small index, **so that** the agent knows my code
without exploring it at every task, and tasks cost less.

The design and the ideas taken from Microsoft (LazyGraphRAG, and agentic retrieval in Azure AI Search) are in
[../project-context.md](../project-context.md).

## Acceptance criteria

- **AC1** Opening a folder builds its index in the background, without any AI call. Nothing waits for it.
- **AC2** After that, only changed, added or deleted files are read again.
- **AC3** `search` takes several queries, gives each its share, and returns `path:START-END` refs grouped by
  folder, with the signature and the comment above it. Hits far below the best are dropped, and tests come
  after the code unless the query asks for tests.
- **AC4** When there are few hits, related code is added, up to 2 steps away: the code that uses them and the
  code they use, the files they import or that import them, and the documents that name their file.
- **AC5** `remember` keeps one line (at most 300 characters) about a folder or the project, and saves it at
  once. It is in the map of later sessions. A folder's line is dropped when a file is added to the folder or
  removed from it, and kept when files are edited, so that the agent's own changes do not drop it.
- **AC6** The prompt holds a project map within about 1,500 tokens. It is made once for each session, so that
  the provider can keep the prompt in its cache.
- **AC7** Files ignored by `.gitignore`, binary files, lock files and files over 1 MB are not indexed.
- **AC8** The app shows a search or remember call as one readable line, as done or failed like a command,
  and never takes its label for a shell command.
- **AC9** The index is a SQLite file, `<project>/.codez/index.db`, with the tables `files`, `chunks`, `idents`,
  `links`, `edges` and `notes`, and the view `uses`. A refresh writes only the rows of changed files, in one
  transaction. A damaged file is put aside as `index.db.bad` and built again. An old `index.json` is deleted.
- **AC10** Imports in Rust, JavaScript, TypeScript and Python, and file paths named in documents, are kept as
  edges between files of the project. Imports of other packages, and names that fit many files, lead nowhere.
- **AC11** PDF, Word (`.docx`), PowerPoint (`.pptx`) and spreadsheets (`.xlsx`, `.xlsm`, `.xls`, `.ods`) are read
  as Markdown into `.codez/docs/<path>.md`, with a heading for each page (`## Page N`), slide (`## Slide N`) or
  sheet (`## Sheet: X`). Search finds them there and quotes the matching line. Removing the document removes its
  text. A scanned PDF with no text is left out. No AI is called.
- **AC12** Folders listed in `.codez/library.txt`, one per line, absolute or relative to the project, are indexed
  too, and their files are named `@folder/…`. Lines that start with `#` and folders that do not exist are skipped.
- **AC13** A chunk whose doc comment has the query words ranks higher, and so does code in a folder whose
  `remember` note has them.

## Limits

- The index is saved at each refresh that found changes, and a note at once. Two running copies of Codez on the same folder each keep their own notes, and the last one to
  save wins.
- Methods of Java, C# and C/C++ are not found, only their classes and structs. A real parser such as
  tree-sitter would fix that behind `outline::chunks`.
- Documents up to 50 MB are read, and at most 2,000 rows of each sheet. A table or a picture in a PDF is
  only the text it holds, if any.
- At most 50,000 files are indexed. Each search walks the folder first (about 2 ms for 300 files, 46 ms for
  10,000).

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Create a session for a folder | Its index file appears | `opening_a_folder_builds_the_index` |
| 2 | 2 | Refresh, change one file, delete one, refresh, open again | 4 read, then 1 read and 1 removed, then nothing | `only_changed_files_are_indexed` |
| 3 | 3 | Search `run task` and `tool output` | `run_task` first with its comment, `record_output` found, no duplicates | `subqueries_are_merged_and_ranked` |
| 4 | 3 | Search `retrying waits` | `RETRY_WAITS` or `send` first | `words_find_their_other_forms` |
| 5 | 4 | Search `run_tools` | `record_output` added as used by `run_tools` | `few_hits_expand_along_the_graph` |
| 6 | 5 | Remember a folder and the project, edit a file of the folder, then add one | Both kept after the edit, then only the project line | `stale_summaries_are_dropped` |
| 7 | 5 | Remember a folder that does not exist | Refused | `remembering_an_unknown_folder_is_refused` |
| 8 | 7 | Ignored folder, PNG and lock file with a rare word | Not found, not in the map | `ignored_and_binary_files_are_skipped` |
| 9 | 6 | Make the map | Folders with their functions and types | `the_map_lists_folders_and_symbols` |
| 10 | 3, 5 | Call both tools as the AI does, and with a wrong input | Answers, then an error | `the_tools_answer_the_ai` |
| 11 | 6 | Two tasks, a new file between them | Same system prompt, and search finds the new file | `the_map_is_frozen_for_a_session` |
| 13 | 5 | Remember, then open the index again | The note is still there; a long note is refused | `notes_are_saved` |
| 14 | 5 | Folder as `src\\tools\\`, absolute, or a file; a folder named `project` | Each means its folder | `folders_can_be_named_in_many_ways` |
| 15 | 9 | Damaged `index.db` | Put aside as `index.db.bad`, built again | `a_damaged_index_is_put_aside_and_built_again` |
| 16 | 7 | `.codez` (the index itself) and `node_modules` inside the project | Not indexed, and a refresh reads nothing | `the_index_folder_inside_the_project_is_not_indexed` |
| 17 | 2 | Same size and time stamp, changed under 2 s ago | Read again | `a_file_changed_just_now_is_read_again` |
| 18 | 4 | A name defined in two files | Not shown as related | `a_name_defined_in_many_places_is_not_related` |
| 19 | 3 | Query of small words only | Asked for real words | `small_words_are_left_out_of_queries` |
| 20 | 6 | A tiny folder | Listed in full, no overflow | `a_tiny_folder_is_listed_in_full` |
| 21 | 8 | A search whose queries look like `cargo test` and `a > out.txt` | Shown as done, no shell guesses | `a_search_of_the_index_is_not_a_shell_command` (frontend) |
| 22 | 9 | Open a folder | The index is `.codez/index.db`, and `.codez/.gitignore` keeps it out of git | `the_index_is_kept_in_the_project_and_out_of_git` |
| 23 | 2 | A file with a time stamp in the future | Read once, not at every refresh | `a_file_from_the_future_is_read_once` (unit) |
| 24 | 5 | Remember `<root>-old/src`, or the root through a symlink | The first is refused, the second means `src` | `a_folder_next_to_the_root_is_not_inside_it`, `an_absolute_folder_may_name_the_root_another_way` (unit) |
| 25 | 10 | `mod`, `use crate::…` and a README that names a file | Six edges, `import` or `mention`, also after opening again | `imports_and_named_files_are_kept_as_edges` |
| 26 | 4, 10 | Search a name in a file that a document names | The document is added as related | `a_document_that_names_the_file_of_a_hit_is_related` |
| 27 | 10 | Rust `use`/`mod`, JS/TS `import`/`require`, Python `import` | Each link with its line | `finds_imports_in_rust`, `finds_imports_in_scripts_and_python` (unit) |
| 28 | 10 | A Markdown file names paths | They are kept as mentions | `finds_paths_named_in_documents` (unit) |
| 29 | 10 | Links of each kind against the files of a project | Each leads to its file; a name that fits many leads nowhere | `rust_paths_lead_to_their_files`, `scripts_python_and_documents_lead_to_their_files`, `a_name_that_fits_many_files_leads_nowhere` (unit) |
| 30 | 11 | A 2-page PDF and a Word file; then delete the Word file | Found in `.codez/docs/…`, under `## Page 2`, the line quoted; the text goes with the file | `documents_are_found_and_read_as_text` |
| 31 | 11 | Word headings, XML entities, file endings | `#` headings, plain text, only document endings | `word_paragraphs_keep_their_headings`, `entities_are_decoded`, `documents_are_known_by_their_ending` (unit) |
| 32 | 12 | `library.txt` with a comment, a folder outside the project and one that does not exist | Its Markdown and Word files are found under `@Handbook/` | `library_folders_outside_the_project_are_searched` |
| 33 | 13 | Two files with the word, one in a doc comment | The doc comment first | `a_doc_comment_that_says_it_ranks_first` |
| 34 | 13 | Same code in two folders, a note on one | The noted folder first | `a_folder_note_lifts_its_matching_code` |
| 12 | all | The same 15 tasks on 3 repos, with and without the index | Fewer turns and less cost, as many tasks done | manual, compare the usage |

Try it on any folder: `cargo run --release --example index -- FOLDER "query one" "query two"`. On this repo
(295 files) the first build takes 67 ms, a refresh with no changes 2 ms, and a search 6 ms.

**Code:** `backend/src/project/` (`store.rs` SQLite, `links.rs` edges, `docs.rs` documents), `backend/src/tools/search.rs`, `backend/src/tools/remember.rs`, `backend/prompts/system_prompt.md`

**Status:** Done, in PR #83; TC12 (manual) left
