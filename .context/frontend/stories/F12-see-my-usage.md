# Story F12: See my usage

**As a** user, **I want** to see what I spent by day and by model, **so that** I can choose cheaper models where they do the job.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Usage"

![Usage](../design/15-Usage.png)

**GPUI:** Stat tiles, bars as `div`s, GPUI Kit `Table`.

**Backend:** `list_sessions`, with the commands and the usage per model of each session.

## Acceptance criteria

- **AC1** Usage shows cost, tokens in and out, cache share and commands for Today, 7 days, 30 days or All.
- **AC2** A bar per day shows the cost; today is dark.
- **AC3** A table shows tokens in and out, cache share and cost per model, the most expensive first. The
  thinking levels of a model count together. Local models say Free.
- **AC4** A note says how many older sessions are not in the table. Without any data there is no table.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Switch to 30 days | Tiles and bars update | `usage_range_switches` |
| 2 | 2, 3 | Sessions with known usage | Totals match the sessions | `usage_adds_up` |
| 3 | 3, 4 | Sessions with several models, and an old one | Rows add up per model; the old one is in the note | `usage_by_model` |

**Code:** `frontend/src/features/usage/`

**Status:** Done

**Result (17 Dec 2026, macOS):** All pass. The backend keeps usage per session, so each session counts
on the day it was last used. It does not count turns per model, so the table has no such column.
