# Story F13: Handle problems clearly

**As a** user, **I want** every empty, loading and error state to tell me the next step, **so that** I am never stuck.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Empty, loading and problem states", "Menus, dialogs, notifications"

![Empty, loading and problem states](../design/19-EmptyStates.png)
![Menus, dialogs, notifications](../design/18-Menus.png)

**GPUI:** Plain views; GPUI Kit `Dialog` and notifications for confirmations and toasts.

**Later:** Folder relocate, retry countdown, delete, archive and Windows notifications are shown with a LATER badge.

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
| 3 | 4 | Archive, then Undo | Session is back | manual |
| 4 | 5 | Command over the limit | Time-limit row shows | `time_limit_row` |

**Code:** `frontend/src/features/states/`, `frontend/src/ui/toast.rs`

**Status:** Partly done: waits for the backend

**Result (17 Dec 2026, Windows 11):** TC1, TC2 and TC4 pass. TC3 is blocked: sessions cannot be
archived or deleted (AC3 and the Undo of AC4). Offline shows as a red card in the session.
