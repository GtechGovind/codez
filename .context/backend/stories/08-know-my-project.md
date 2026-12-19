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
- **AC4** When there are few hits, the code that uses them and the code they use is added.
- **AC5** `remember` keeps one line (at most 300 characters) about a folder or the project, and saves it at
  once. It is in the map of later sessions. A folder's line is dropped when a file is added to the folder or
  removed from it, and kept when files are edited, so that the agent's own changes do not drop it.
- **AC6** The prompt holds a project map within about 1,500 tokens. It is made once for each session, so that
  the provider can keep the prompt in its cache.
- **AC7** Files ignored by `.gitignore`, binary files, lock files and files over 1 MB are not indexed.
- **AC8** The app shows a search or remember call as one readable line, as done or failed like a command,
  and never takes its label for a shell command.

## Limits

- The index is saved at most every 30 seconds and when it is closed. What was not saved is read again at the
  next start. Two running copies of Codez on the same folder each keep their own notes, and the last one to
  save wins.
- Methods of Java, C# and C/C++ are not found, only their classes and structs. A real parser such as
  tree-sitter would fix that behind `outline::chunks`.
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
| 15 | 2 | Damaged `index.json` | Put aside as `.bad`, built again | `a_damaged_index_is_put_aside_and_built_again` |
| 16 | 7 | `.codez` (the index itself) and `node_modules` inside the project | Not indexed, and a refresh reads nothing | `the_index_folder_inside_the_project_is_not_indexed` |
| 17 | 2 | Same size and time stamp, changed under 2 s ago | Read again | `a_file_changed_just_now_is_read_again` |
| 18 | 4 | A name defined in two files | Not shown as related | `a_name_defined_in_many_places_is_not_related` |
| 19 | 3 | Query of small words only | Asked for real words | `small_words_are_left_out_of_queries` |
| 20 | 6 | A tiny folder | Listed in full, no overflow | `a_tiny_folder_is_listed_in_full` |
| 21 | 8 | A search whose queries look like `cargo test` and `a > out.txt` | Shown as done, no shell guesses | `a_search_of_the_index_is_not_a_shell_command` (frontend) |
| 12 | all | The same 15 tasks on 3 repos, with and without the index | Fewer turns and less cost, as many tasks done | manual, compare the usage |

Try it on any folder: `cargo run --release --example index -- FOLDER "query one" "query two"`. On this repo
(295 files) the first build takes 67 ms, a refresh with no changes 2 ms, and a search 6 ms.

**Code:** `backend/src/project/`, `backend/src/tools/search.rs`, `backend/src/tools/remember.rs`, `backend/prompts/system_prompt.md`
