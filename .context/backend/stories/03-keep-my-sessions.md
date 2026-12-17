# Story 3: Keep my sessions

**As a** user, **I want** my sessions saved, **so that** I can close the app and continue later.

## Acceptance criteria

- **AC1** A new session belongs to one existing folder.
- **AC2** Messages, usage and full command outputs are on disk as readable files.
- **AC3** I can list my sessions, the last used first, each with a title from my first message.
- **AC4** I can open a session and continue where it stopped.
- **AC5** One damaged session does not hide the others.
- **AC6** Each session keeps its own model. A new one gets the model of the settings.
- **AC7** I see how the last task ended and what it took, also after a restart.
- **AC8** Sessions of older versions open.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2, 4 | Save a session and open it again | The same messages and usage | `a_saved_session_opens_unchanged` |
| 2 | 1 | Create a session for a missing folder | A clear error | `the_folder_must_exist` |
| 3 | 3 | Save two sessions and list them | Last used first, with titles | `lists_the_last_used_session_first` |
| 4 | 5 | Break one `session.json` and list | The other session is listed | `a_damaged_session_does_not_hide_the_others` |
| 5 | 4 | Open a session that does not exist | A clear error | `opening_an_unknown_session_fails` |
| 6 | 3 | Titles from long messages and Markdown | First line with text, cut at a word | tests in `domain/session.rs` |
| 7 | 6 | Change the settings, and the model of one session | Each session uses its own model | `each_session_keeps_its_model` |
| 8 | 7 | Finish, stop and fail a task | Its end is saved, with the numbers of that task alone | `the_end_of_the_last_task_is_kept` |
| 9 | 8 | Open a session without the newer fields | It opens, with the model of its last reply | `a_session_of_an_older_version_opens` |
| 10 | 2 | Use two models in one session | Usage in total and for each model | `each_model_has_its_own_usage` |

**Code:** `backend/src/session/store.rs`, `backend/src/session/transcript.rs`

**Result (17 Dec 2026, Windows 11):** all test cases pass.

**Result (17 Dec 2026, macOS):** all automatic test cases pass.
