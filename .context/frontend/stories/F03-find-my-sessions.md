# Story F3: Find my sessions

**As a** user, **I want** my sessions grouped by folder in a sidebar, with their status, **so that** I can jump back into any task.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Home"

![Home](../design/07-Main.png)

**GPUI:** Flex rows, status dots, folding folder rows. The cost card bars are plain `div`s.

**Backend:** `list_sessions` with folder, title, dates and usage (story 3).

## Acceptance criteria

- **AC1** The sidebar lists folders, each with a coloured letter and its sessions, pinned first, then newest
  first. Archived sessions are in an "Archived" fold at the end, which is only there if there are any.
- **AC2** Each session shows a dot: working (orange, breathing), just done (green), error (red), else grey.
- **AC3** Clicking a session opens it. Ctrl Up and Ctrl Down move between sessions, in the order of
  the sidebar.
- **AC4** New session (Ctrl N, or the pen icon) starts a session in the current folder. The + on a folder starts
  one there.
- **AC5** At the bottom are the settings, and today's cost with a small bar for each of the last 7 days.
- **AC6** A click on a folder folds it, and this is remembered while Codez runs. The open session stays in
  sight. If Codez works in a hidden one, the folder has an orange dot.
- **AC7** At most 6 folders and 5 sessions of each are shown. "Show all" and "more folders" bring the rest.
- **AC8** A thin line ties the sessions to their folder. The open session is a ring on the line in the colour of
  the folder, with a bold title and no box. The way to it on the line has that colour too. What the session does
  is the dot in the ring, which does not breathe.
- **AC9** The ring slides to the session that is opened next, and to the settings and back. There it is a rounded
  square around the tile of the page.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Open with 3 folders and 9 sessions | Grouped, newest first | `sidebar_groups_sessions_by_folder` |
| 2 | 2 | A task runs, then finishes | Dot goes amber, then green | `status_dot_follows_the_task` |
| 3 | 3 | Click a session, then press Ctrl Down | The next session opens | manual |
| 4 | 4 | Press Ctrl N | A new session in the same folder | `main_key_n_starts_a_session` |
| 5 | 1 | Pin an older session | It is first in its folder, also for Ctrl Down | `pinned_sessions_are_first_in_their_folder` |
| 6 | 1 | Archive a session | It leaves its folder and is in "Archived" | `archived_sessions_are_apart` |
| 7 | 5 | Sessions with usage today and earlier | Card totals match the sessions' usage | `cost_card_sums_today` |
| 8 | 1 | Use a new folder | The others keep their colour | `a_new_folder_does_not_change_the_colour_of_the_others` |
| 9 | 6, 7 | Fold a folder, press "Show all" | As described | checked in pictures |
| 10 | 9 | Open another session, also before the ring arrived | It slides from where it is | `the_ring_slides_from_where_it_is` |
| 11 | 9 | Open the settings | The ring fits around a tile | `a_tile_gets_a_rounded_square` |
| 12 | 8 | Open, fold, rename and archive sessions, in light and dark | As described | checked in pictures |

**Code:** `frontend/src/features/sidebar/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, macOS):** All pass, but TC3 is manual and left for Govind. The session header
shows a short path ("~", and a shortened middle), with the full path in its tooltip. Today's cost
counts a session without a known price as $0. There is no loading list, because the sessions are read
before the window opens.
