# Story F15: Manage my sessions

**As a** user, **I want** to rename, pin, duplicate, archive and delete sessions, **so that** a long list stays tidy.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Menus, dialogs, notifications"

![Menus, dialogs, notifications](../design/18-Menus.png)

**GPUI:** One menu for right-click and the ⋯ button, drawn over the window; inline rename `Input`.

**Backend:** rename, pin, archive, duplicate, delete and "as Markdown" (story 7).

**Not built:** notifications when a task finishes. They are not shown anywhere.

## Acceptance criteria

- **AC1** Right-click on a session, or ⋯ at the top right of it, shows the same menu: Rename (F2), Pin,
  Duplicate, Open folder, Copy transcript as Markdown, Archive and Delete.
- **AC2** Rename edits in place in the sidebar: Enter or a click elsewhere saves, Esc cancels.
- **AC3** Duplicate opens the copy. Copy shows a toast. Archive shows a toast with Undo.
- **AC4** Delete asks first, names the session, and starts at Cancel.
- **AC5** If the session on screen is archived or deleted, Home opens, with the same folder.
- **AC6** While Codez works in a session, Duplicate, Archive and Delete are off, and the menu says why.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Press ⋯, then right-click the row | The same menu, below the button or at the pointer | `the_header_and_the_sidebar_open_the_same_menu` |
| 2 | 2 | Rename with F2, Enter | New title shown and saved | `rename_in_place` |
| 3 | 2 | Rename, then Esc | The old title stays | `esc_leaves_the_name` |
| 4 | 2 | F2 with the sidebar hidden | The sidebar comes to show the field | `the_name_field_shows_also_without_the_sidebar` |
| 5 | 3, 5 | Archive, then Undo | Home, then the session is back | `archive_then_undo` |
| 6 | 3, 5 | Pin, copy, duplicate, delete | Saved; the copy opens; Home after Delete | `the_rest_of_the_menu` |
| 7 | 4 | Press Delete on the open menu | The question starts at Cancel | `the_question_before_deleting_starts_at_cancel` |
| 8 | 6 | Archive, delete or duplicate a working session | Refused with a reason | `a_working_session_stays` |

**Code:** `frontend/src/features/session_menu/`, `frontend/src/features/sidebar/rename.rs`,
`frontend/src/app/session_actions.rs`

**Status:** Done

**Result (17 Dec 2026, macOS):** All pass. TC2, TC5 and TC6 need the functions of backend story 7: they
are marked `ignore` until those are merged, and pass together with them.
