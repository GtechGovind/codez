# Story F12: See my usage

**As a** user, **I want** to see what I spent by day and by model, **so that** I can choose cheaper models where they do the job.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Usage"

![Usage](../design/15-Usage.png)

**GPUI:** Stat tiles, bars as `div`s, GPUI Kit `Table`.

**Backend:** Needs usage per day and per model across sessions. If session usage has no model or dates per turn, add them.

## Acceptance criteria

- **AC1** Usage shows cost, tokens in and out, cache share and commands for Today, 7 days, 30 days or All.
- **AC2** A bar per day shows the cost; today is dark.
- **AC3** A table shows turns, tokens, cache share and cost per model. Local models say Free.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Switch to 30 days | Tiles and bars update | `usage_range_switches` |
| 2 | 2, 3 | Sessions with known usage | Totals match the sessions | `usage_adds_up` |

**Code:** `frontend/src/features/usage/`

**Status:** Partly done: waits for the backend

**Result (17 Dec 2026, Windows 11):** TC1 passes. TC2 passes for the totals and days. The backend
keeps usage per session only, so each session counts on the day it was last used, and "Commands run"
and the table by model (AC3) show "Coming soon".
