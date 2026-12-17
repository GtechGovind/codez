# Story 7: Manage my sessions

**As a** user, **I want** to rename, sort, copy, find and delete my sessions, **so that** a long list stays
useful.

## Acceptance criteria

- **AC1** I can rename, pin and archive a session. Its place in the list, by last use, stays the same.
- **AC2** These changes, and a new model, also work while a task runs, and the task does not undo them.
- **AC3** A copy has the same messages, outputs, folder and model, and its own usage. It works without the
  original.
- **AC4** I can delete a session for good, but not while a task runs. Nothing outside the sessions folder
  can ever be deleted.
- **AC5** I can search titles and messages, and see the words around the match.
- **AC6** I can get a conversation as Markdown.
- **AC7** I can see the full output of a command whose output was cut.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Rename, pin, archive | Saved, and the date of last use is the same | `marks_do_not_move_a_session` |
| 2 | 2 | Change name, model and marks during a task | All kept. The model is used by the next task | `a_change_during_a_task_is_not_lost` |
| 3 | 3, 7 | Copy a session, delete the original, go on | Old and new outputs are all there | `a_copy_stands_alone` |
| 4 | 4 | Delete during a task, and after it | Refused, then the files are gone | `a_session_is_deleted_for_good` |
| 5 | 4 | Use ids such as `..` and `../outside` | Each call is refused | `a_wrong_id_never_leaves_the_sessions_folder` |
| 6 | 5 | Search in any case, for a title, a message, a command | Found, the last used first | `sessions_are_found_by_title_and_messages`, tests in `search.rs` |
| 7 | 6 | Write a conversation as Markdown | Headings, text, commands and outputs, no notes of Codez | `a_conversation_is_written_as_markdown`, tests in `markdown.rs` |
| 8 | 7 | Full output of a cut one, a deleted one, a huge one | The text, nothing, the text cut at 4 MB | tests in `output.rs` |
| 9 | 7 | An output that names a file outside the folder | Not read | `a_file_outside_the_folder_is_never_read` |

## Choices

- A running task holds its session in memory. What the user can change is therefore only changed on disk,
  and each save of the task takes it from there, under a lock.
- The search skips what commands printed: it would find nearly every session.
- A copy leaves the AI's reasoning out, because it is only valid with the prompt of the original.

**Code:** `backend/src/session/`, `backend/src/tools/output.rs`, `backend/src/backend.rs`

**Status:** Done

**Checked (17 Dec 2026):** all automatic test cases pass on macOS.
