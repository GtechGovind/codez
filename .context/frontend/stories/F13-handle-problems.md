# Story F13: Handle problems clearly

**As a** user, **I want** every empty, loading and error state to tell me the next step, **so that** I am never stuck.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Empty, loading and problem states", "Menus, dialogs, notifications"

![Empty, loading and problem states](../design/19-EmptyStates.png)
![Menus, dialogs, notifications](../design/18-Menus.png)

**GPUI:** Plain views; GPUI Kit `Dialog` and notifications for confirmations and toasts.

**Not shown:** what the design draws but Codez cannot do yet: locating a moved folder, the retry countdown
and system notifications.

## Acceptance criteria

- **AC1** No sessions, no model, Ollama not running and offline each show a short message and one action.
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

**Result (17 Dec 2026, macOS):** All pass. TC3 needs the functions of backend story 7.
If a folder is gone, the page offers to choose another one. Offline shows as a red card in the session.
