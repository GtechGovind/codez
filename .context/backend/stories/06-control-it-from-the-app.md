# Story 6: Control it from the app

**As a** frontend developer, **I want** one simple `Backend` object, **so that** the window only has to
call functions and show events.

## Acceptance criteria

- **AC1** `Backend` can create, list and open sessions, and send a message.
- **AC2** `send` returns at once. Events arrive on a channel, and the last one is done, stopped or failed.
- **AC3** `stop` ends the task within a second, also while a command runs. The session stays usable.
  What the command printed is kept, and the AI knows which commands were stopped or did not run.
- **AC4** A session runs one task at a time. Different sessions can run together.
- **AC5** Settings are saved and used by the next task. Wrong values are refused.
- **AC6** API keys go in the operating system's credential store, never in a file.
- **AC7** On a Mac, Codez knows that a key is saved without reading it. It reads a key once, when a task needs it,
  so that macOS asks for the password as rarely as it can.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2 | Create a session and send a message | Events, ending with done | `a_task_runs_through_the_backend` |
| 2 | 3 | Stop during a long command, then send again | Command killed, next task completes | `stop_kills_the_command_and_keeps_the_session` |
| 3 | 4 | Send twice to one session, and to another | Second is refused, other session works | `one_task_per_session` |
| 4 | 5 | Save settings and load them in a new `Backend` | The same settings | `settings_are_kept` |
| 5 | 5 | Save an empty model or a zero limit | A clear error | `wrong_settings_are_refused` |
| 6 | 6 | Save, read and delete a key | It works, and no file holds the key | `keys_live_in_the_credential_store` |
| 7 | 3 | Stop the first of two commands | Output kept, the next request tells about both | `a_stopped_command_keeps_its_output` |
| 8 | 3 | Stop while waiting for a busy server | Ends at once | `a_task_that_waits_for_the_ai_can_be_stopped` |
| 9 | 7 | Start a new build, then send a message | macOS asks at the message, not at the start | manual |

The tests keep their keys in memory, never in the credential store of the computer. That part of TC6 is
therefore checked by hand, in the app.

**Code:** `backend/src/backend.rs`, `backend/src/keys.rs`

**Status:** Done, TC9 left

**Checked (17 Dec 2026):** all automatic test cases pass on macOS and Windows 11. TC9 is left for Govind.
