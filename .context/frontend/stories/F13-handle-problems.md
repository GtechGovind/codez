# Story F13: Handle problems clearly

**As a** user, **I want** every empty, loading and error state to tell me the next step, **so that** I am never stuck.

**Design:** canvas boards "Empty, loading and problem states", "Menus, dialogs, notifications"

**GPUI:** Plain views; GPUI Kit `Dialog` and notifications for confirmations and toasts.

**Not built:** finding a moved folder, a countdown before a retry, and notifications of the system.

## Acceptance criteria

- **AC1** No sessions, no model, a folder that is gone and Ollama not running each show a short message and one action.
  Offline shows as a red card in the session.
- **AC2** Loading shows a skeleton only after 300 ms.
- **AC3** Deleting asks first and says the folder's files are not touched.
- **AC4** Toasts show for 4 s, pause on hover, and offer Undo where it applies.
- **AC5** A command that hits the time limit shows that it was stopped and the agent was told.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Start with Ollama stopped | "Ollama isn't answering" with Try again | `ollama_down_state` |
| 2 | 2 | Slow open (500 ms) | Skeleton appears after 300 ms | `skeleton_waits_300_ms` |
| 3 | 4 | Archive, then Undo | Session is back | `archive_then_undo` |
| 4 | 3 | Press Delete on the open menu | The question names the session, and Enter cancels | `the_question_before_deleting_starts_at_cancel` |
| 5 | 5 | Command over the limit | Time-limit row shows | `time_limit_row` |

**Code:** `frontend/src/features/states/`, `frontend/src/features/session_menu/delete.rs`, `frontend/src/ui/toast.rs`

**Status:** Done

**Checked (17 Dec 2026):** all tests pass.
