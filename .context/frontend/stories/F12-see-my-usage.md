# Story F12: See my usage

**As a** user, **I want** to see what I used by day and by model, and what I have left, **so that** I can choose smaller models where they do the job.

**Design:** [usage](../design/usage.png)

**GPUI:** Stat tiles, bars as `div`s, GPUI Kit `Table`.

**Backend:** `list_sessions`, with the commands and the usage per model of each session.

## Acceptance criteria

- **AC1** Usage shows tokens in and out, cache share and commands for Today, 7 days, 30 days or All.
- **AC2** A bar per day shows the tokens; today is dark.
- **AC3** A table shows tokens in and out, cache share and cost per model, the most used first. The
  thinking levels of a model count together. Cost shows only where the provider reported it, else a dash.
- **AC4** A note says how many older sessions are not in the table. Without any data there is no table.
- **AC5** "Left to use" shows what the provider itself tells: the limit of the key or the credits at OpenRouter, and
  the balance at DeepSeek. There is nothing for the others. Codez never estimates money.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Switch to 30 days | Tiles and bars update | `usage_range_switches` |
| 2 | 2, 3 | Sessions with known usage | Totals match the sessions | `usage_adds_up` |
| 3 | 3, 4 | Sessions with several models, and an old one | Rows add up per model; the old one is in the note | `usage_by_model` |
| 4 | 5 | A key with a limit, an account in another currency | The amount and what it is of | `what_is_left_is_shown_as_the_provider_tells_it` |

**Code:** `frontend/src/features/usage/`

**Status:** Done

**Checked (17 Dec 2026):** all tests pass.

**Good to know:** usage is kept per session, so each session counts on the day it was last used.
