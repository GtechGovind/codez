# Story F3: Find my sessions

**As a** user, **I want** my sessions grouped by folder in a sidebar, with their status, **so that** I can jump back into any task.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Home"

![Home](../design/07-Main.png)

**GPUI:** Flex rows, status dots, folding folder rows. The cost card bars are plain `div`s.

**Backend:** `list_sessions` with folder, title, dates and usage (story 3).

## Acceptance criteria

- **AC1** The sidebar lists folders, each with its sessions, newest first, and a count.
- **AC2** Each session shows a dot: working (amber, breathing), done (green), error (red), idle (ring).
- **AC3** Clicking a session opens it. Ctrl Up and Ctrl Down move between sessions.
- **AC4** New session (Ctrl N) starts a session in the current folder. The + button adds a folder.
- **AC5** The cost card shows today's cost, tokens and a 7-day bar chart.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Open with 3 folders and 9 sessions | Grouped, counted, newest first | `sidebar_groups_sessions_by_folder` |
| 2 | 2 | A task runs, then finishes | Dot goes amber, then green | `status_dot_follows_the_task` |
| 3 | 3 | Click a session, then press Ctrl Down | The next session opens | manual |
| 4 | 4 | Press Ctrl N | A new session in the same folder | `main_key_n_starts_a_session` |
| 5 | 5 | Sessions with usage today and earlier | Card totals match the sessions' usage | `cost_card_sums_today` |

**Code:** `frontend/src/features/sidebar/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1, TC2, TC4 and TC5 pass. TC3 is manual and left for Govind.
Today's cost counts a session without a known price as $0. There is no loading list, because the
sessions are read before the window opens.
