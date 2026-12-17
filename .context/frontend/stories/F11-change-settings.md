# Story F11: Change settings

**As a** user, **I want** simple, grouped settings with a clear sidebar, **so that** I can set up keys, the agent and the look without reading docs.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Settings", "Settings, more"

![Settings](../design/16-Settings.png)
![Settings, more](../design/17-SettingsMore.png)

**GPUI:** GPUI Kit `Switch`, toggle group, `Select`, `Input`, `Table`; settings sidebar with flat icon tiles.

**Backend:** `get_settings`, `save_settings` and keys (story 6).

**Not shown:** what the design draws but Codez cannot do yet: notifications, max steps, system prompt,
export, auto-delete, logs and updates. Effort is chosen beside the model in a session, not here.

## Acceptance criteria

- **AC1** Settings has a sidebar with a way back, a search and the pages. A red dot on a page means that a key was rejected.
- **AC2** Providers and keys: add, replace and test keys; a rejected key shows an inline fix. Ollama URL.
- **AC3** Agent and commands: shell, command time limit and output limit, each number with its unit and with
  separators. The output limit is in KB (the file holds bytes) and says what it means for the AI and the
  cost. That commands run without asking is a statement, not a switch.
- **AC4** Models and prices: default model and the price table used for cost.
- **AC5** Appearance: theme and text size. Every change is saved at once; a wrong value is refused with a reason.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2 | Replace a key with a wrong one | Inline error, old key kept | `a_rejected_key_keeps_the_old_one` |
| 2 | 3 | Set the time limit to 0 | Refused with a reason | `wrong_settings_are_refused_in_the_ui` |
| 3 | 3 | Type an output limit of "1,200" KB | Saved as 1,200,000 bytes, shown as "1,200" | `numbers_have_units_and_separators` |
| 4 | 5 | Change text size | Whole app updates at once | manual |
| 5 | 1 | Search "shell" | Agent page, Shell row highlighted | `settings_search_finds_rows` |

**Code:** `frontend/src/features/settings/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, macOS):** TC1 to TC3 and TC5 pass. TC1 is for an empty key only, because the
backend cannot test a key: a key that the provider refuses shows as "Key rejected" after the first task.
TC4 is manual and left for Govind. The prices are for reading; they come with the app.
