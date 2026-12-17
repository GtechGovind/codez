# Story F6: See the result

**As a** user, **I want** a short, clear ending to every task, **so that** I know at a glance whether it worked and what it cost.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Task done", "Error and stop endings"

![Task done](../design/10-Done.png)
![Error and stop endings](../design/14-Transcript.png)

**GPUI:** A small pill with an SVG check drawn by `PathBuilder`; follow-up chips are buttons that fill the composer.

## Acceptance criteria

- **AC1** A finished task ends with a small green pill: time, commands and cost, with a copy button.
- **AC2** An error ends with a red card that says what happened and offers Try again, Switch model or Open settings.
- **AC3** A stopped task says when it was stopped and offers Continue.
- **AC4** Up to three follow-up chips above the composer fit what the task did, such as "Run the tests" after a change or "Fix the failing test". They are chosen from what the commands did, without the AI, so they cost nothing. If nothing fits, there are none.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Fake task finishes | Pill shows time, count and cost | `done_pill_shows_the_summary` |
| 2 | 2 | Fake 401 error | Red card with three actions | `an_error_offers_a_way_out` |
| 3 | 3 | Stop, then Continue | Task resumes | manual |
| 4 | 4 | Click a chip | Composer holds the text, not sent | `chips_fit_what_happened`, `chips_come_after_a_finished_task`; the click: manual |

**Code:** `frontend/src/features/session/` (`state.rs`, `view.rs`)

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1, TC2 and TC4 pass on the state. TC3 is manual and left for
Govind.
