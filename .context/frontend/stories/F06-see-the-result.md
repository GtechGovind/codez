# Story F6: See the result

**As a** user, **I want** a short, clear ending to every task, **so that** I know at a glance whether it worked and what it cost.

**Design:** [done](../design/done.png), [error](../design/error.png), [stopped](../design/stopped.png)

**GPUI:** One quiet line with a check drawn by `PathBuilder`; the follow-ups are text buttons that fill the composer.

## Acceptance criteria

- **AC1** A finished task ends with one quiet line: a green check, time, commands and, if the provider reports it, cost.
- **AC2** An error ends with a red card that says what happened and offers Try again, Switch model or Open settings.
- **AC3** A stopped task says when it was stopped and offers Continue.
- **AC4** Up to three follow-ups, as quiet text above the composer, fit what the task did, such as "Run the tests" after a change or "Fix the failing test". They are chosen from what the commands did, without the AI, so they cost nothing. If nothing fits, there are none.
- **AC5** A session I open again shows how its last task ended, unless a message after it was never answered.
- **AC6** If the model does not exist, the card offers Change model first.
- **AC7** A model that is busy or down (429, 503, 529) is called busy. An error of a company behind OpenRouter shows that company's own words, not only "Provider returned error".

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Fake task finishes | The line shows time, count and cost | `done_line_shows_the_summary` |
| 2 | 2 | Fake 401 error | Red card with three actions | `an_error_offers_a_way_out` |
| 3 | 3 | Stop, then Continue | Task resumes | manual |
| 4 | 4 | Click a follow-up | Composer holds the text, not sent | `chips_fit_what_happened`, `chips_come_after_a_finished_task`; the click: manual |
| 5 | 5 | Open finished, failed and unanswered sessions | The right ending, or none | `a_reopened_session_shows_how_it_ended` |
| 6 | 6 | The model does not exist | The card says so | `a_missing_model_is_told_apart` |
| 7 | 7 | Errors 429, 503 and 529; an error of Nvidia through OpenRouter | Busy; "Nvidia says: …" | `a_busy_model_is_named`, `the_reason_of_the_company_behind_openrouter_is_kept` |

**Code:** `frontend/src/features/session/` (`state.rs`, `view.rs`)

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass. TC3 and the click of TC4 are left for Govind.
