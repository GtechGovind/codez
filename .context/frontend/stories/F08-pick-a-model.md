# Story F8: Pick a model

**As a** user, **I want** to switch model from the composer in two clicks, **so that** I can use the right model for each task.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Model picker"

![Model picker](../design/13-NewSession.png)

**GPUI:** GPUI Kit `Popover` with an `Input` filter and a list; Ctrl M opens it.

**Later:** Effort (Low, Medium, High, Max) and "each folder remembers its last model" are shown with a LATER badge.

## Acceptance criteria

- **AC1** The model pill opens a picker with search, grouped by provider, with a short note per model.
- **AC2** Typing filters the list; any model name can be typed and used.
- **AC3** A provider with a broken key shows its models greyed out with "Fix", which opens Settings.
- **AC4** The choice applies to the next message of this session.
- **AC5** "Manage providers and keys" opens Settings.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Click the pill | Picker shows, current model checked | `picker_shows_models` |
| 2 | 2 | Type "qwen" | Only matching models | `typing_filters_models` |
| 3 | 3 | OpenAI key is rejected | gpt models greyed, Fix shows | `broken_provider_is_greyed` |
| 4 | 4 | Pick Opus, send | Request uses Opus | manual |

**Code:** `frontend/src/features/model_picker/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 to TC3 pass. TC4 is manual and left for Govind. The
backend has one model for all sessions, so a switch counts for the next message anywhere. Effort
shows "Coming soon".
