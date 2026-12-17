# Story F11: Change settings

**As a** user, **I want** simple, grouped settings with a clear sidebar, **so that** I can set up keys, the agent and the look without reading docs.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Settings", "Settings, more"

![Settings](../design/16-Settings.png)
![Settings, more](../design/17-SettingsMore.png)

**GPUI:** GPUI Kit `Switch`, toggle group, `Select`, `Input`, `Table`; settings sidebar with gradient icon tiles.

**Backend:** `get_settings`, `save_settings` and keys (story 6).

**Later:** Notifications, default effort, export, auto-delete and the update check are shown with a LATER badge.

## Acceptance criteria

- **AC1** Settings has a sidebar with search, the Codez card, and pages grouped as Models, Workspace and Codez.
- **AC2** Providers and keys: add, replace and test keys; a rejected key shows an inline fix. Ollama URL.
- **AC3** Agent and commands: run without asking, shell, command time limit, output limit, max steps, system prompt.
- **AC4** Models and prices: default model and the price table used for cost.
- **AC5** Appearance: theme and text size. Every change is saved at once; a wrong value is refused with a reason.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2 | Replace a key with a wrong one | Inline error, old key kept | `a_rejected_key_keeps_the_old_one` |
| 2 | 3 | Set max steps to 0 | Refused with a reason | `wrong_settings_are_refused_in_the_ui` |
| 3 | 4 | Edit a price | Cost on the next task uses it | manual |
| 4 | 5 | Change text size | Whole app updates at once | manual |
| 5 | 1 | Search "shell" | Agent page, Shell row highlighted | `settings_search_finds_rows` |

**Code:** `frontend/src/features/settings/`

**Status:** Partly done: waits for the backend

**Result (17 Dec 2026, Windows 11):** TC2 and TC5 pass (TC2 with the limits that exist; there is no
max steps yet). TC1 passes for an empty key only, because the backend cannot test a key. TC3 is
blocked: prices cannot be edited. TC4 is manual and left for Govind. "Coming soon": max steps,
system prompt, asking before commands, effort, prices, the Ollama address, notifications, export,
updates and logs.
