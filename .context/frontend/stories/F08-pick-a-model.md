# Story F8: Pick a model

**As a** user, **I want** to switch model from the composer in two clicks, **so that** I can use the right model for each task.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Model picker"

![Model picker](../design/13-NewSession.png)

**GPUI:** GPUI Kit `Popover` with an `Input` filter and a list; Ctrl M opens it.

**Later:** Each folder remembers its last model. Not shown until it works.

## Acceptance criteria

- **AC1** The model pill opens a picker with search, grouped by provider, with a short note per model.
- **AC2** Typing filters the list. If nothing fits, a typed model name is offered with its provider and "not in the list", but only if the provider is known from the name (`groq::some-model`). An Ollama model is offered only if it is installed, or typed as `ollama::name`.
- **AC3** A provider with a broken key shows its models greyed out with "Fix", which opens Settings.
- **AC4** In a session the choice is for that session, from the next message on. On Home it is the default for new sessions. The picker says which.
- **AC5** "Manage providers and keys" opens Settings.
- **AC6** The effort button and the model menu have a slider for how much the AI thinks, with only the levels the
  model has. The menu stays open while it is moved. "Default" means that the provider decides. Models without
  levels, and those we do not list, show no effort.
- **AC7** The list opens downwards on Home and upwards in a session, and stays inside the window.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Click the pill | Picker shows, current model checked | `picker_shows_models` |
| 2 | 2 | Type "qwen" | Only matching models | `typing_filters_models` |
| 3 | 3 | OpenAI key is rejected | gpt models greyed, Fix shows | `broken_provider_is_greyed` |
| 4 | 4 | Pick Opus, send | Request uses Opus | manual |
| 5 | 2 | Type "sonnet", "mistral-large", "groq::any-model" | Sonnet 5.5; nothing; the offer with Groq | `typing_filters_models`, `a_name_that_is_not_in_the_list_is_offered_with_its_provider` |
| 6 | 6 | Set each level of each model | Label, price and list stay the same | `every_effort_level_fits_the_backend`, `the_effort_does_not_change_the_list` |
| 7 | 4, 6 | Pick a level on Home | It is in the settings | `on_home_the_model_and_effort_are_for_new_sessions` |

**Code:** `frontend/src/features/model_picker/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 to TC3 pass. TC4 is manual and left for Govind. The
backend has one model for all sessions, so a switch counts for the next message anywhere.

**Result (17 Dec 2026, macOS):** TC1 to TC3 and TC5 to TC7 pass. The effort is the end of the model name
(`claude-opus-5-5-high`). Anthropic has Low to Max, OpenAI Low to Extra high, Gemini Low to High. In a low
window the levels are only in the pill. The highlighted row is grey, not blue as in the design: the blue
was too bright in dark.
