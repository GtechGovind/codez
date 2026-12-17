# Story F15: Manage my sessions (later)

**As a** user, **I want** to rename, pin, duplicate, archive, delete and search sessions, and get a notification when a task finishes, **so that** a long list stays tidy and I can leave the app while it works.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Menus, dialogs, notifications"

![Menus, dialogs, notifications](../design/18-Menus.png)

**GPUI:** GPUI Kit `PopupMenu` (right-click and the ⋯ button), inline rename `Input`, Windows toasts via a small crate.

**Backend:** Blocked on backend story 7: rename, delete and search. Pin, archive and notifications come after.

## Acceptance criteria

- **AC1** Right-click or ⋯ on a session shows Rename (F2), Pin, Duplicate from here, Open folder, Copy as Markdown, Archive and Delete.
- **AC2** Rename edits in place: Enter saves, Esc cancels.
- **AC3** Search finds sessions by title and message text.
- **AC4** When the app is in the background, a Windows notification says a task finished or failed.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2 | Rename with F2, Enter | New title shown and saved | `rename_in_place` |
| 2 | 3 | Search "deploy" | Matching sessions | manual |
| 3 | 4 | Finish a task with the app minimised | One Windows notification | manual |

**Code:** `frontend/src/features/sidebar/menu.rs`, `frontend/src/platform/windows.rs`

**Status:** Waits for the backend

**Result (17 Dec 2026, Windows 11):** The menu is there with everything in it. Only "Open folder in
Explorer" works; the rest shows "Coming soon". TC1 to TC3 are blocked: the backend cannot rename,
search, archive or delete, and notifications are not built.
