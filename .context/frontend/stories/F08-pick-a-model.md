# Story F8: Pick a model

**As a** user, **I want** to switch model from the composer in two clicks, **so that** I can use the right model for each task.

**Design:** [model picker](../design/model-picker.png)

**GPUI:** A card with an `Input`, the providers on the left and a `uniform_list` of models on the right; Ctrl M opens it.

**Later:** Each folder remembers its last model. Not shown until it works.

## Acceptance criteria

- **AC1** The model pill opens a picker: the providers on the left with how many models each has, the models of
  one provider on the right with their context size, and a search above that goes through all of them.
- **AC2** Typing filters the list. If nothing fits, a typed model name is offered with its provider and "not in the list", but only if the provider is known from the name (`groq::some-model`). An Ollama model is offered only if it is installed, or typed as `ollama::name`.
- **AC3** A provider without a key says so and offers "Add key". With a rejected key it says "Fix key", and its
  models are greyed out. Both open Settings.
- **AC4** In a session the choice is for that session, from the next message on. On Home it is the default for new sessions. The picker says which.
- **AC5** "Manage providers" opens Settings.
- **AC6** The effort button and the model menu have a slider for how much the AI thinks, with only the levels the
  model has. The menu stays open while it is moved. "Default" means that the provider decides. Models without
  levels, and those we do not list, show no effort.
- **AC7** The list opens downwards on Home and upwards in a session, and stays inside the window.
- **AC8** The models come from the provider itself. They are loaded when a key is saved, and again when the picker
  shows a list older than a day. Until then the picker shows the models that Codez knows. It shows only the models
  that the user chose in Settings (F11).
- **AC9** A model that OpenRouter gives for free has a green "Free", and a search for "free" finds them all.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Click the pill | Picker shows, current model checked | `picker_shows_models` |
| 2 | 2 | Type "qwen" | Only matching models | `typing_filters_models` |
| 3 | 3 | OpenAI key is rejected | gpt models greyed, Fix shows | `broken_provider_is_greyed` |
| 4 | 4 | Pick Opus, send | Request uses Opus | manual |
| 5 | 2 | Type "sonnet", "mistral-large", "groq::any-model" | Sonnet 5.5; nothing; the offer with Groq | `typing_filters_models`, `a_name_that_is_not_in_the_list_is_offered_with_its_provider` |
| 6 | 6 | Set each level of each model | Label and list stay the same | `every_effort_level_fits_the_backend`, `the_effort_does_not_change_the_list` |
| 8 | 1 | Some providers with a key, some without | Counts, "No key" and "Off" | `the_left_side_lists_the_providers` |
| 9 | 1, 8 | Search among 400 loaded models | All that fit, from every provider | `a_search_goes_through_every_loaded_model` |
| 11 | 9 | A free and a paid model, search "free" | Only the free one, marked | `free_models_are_marked_and_found` |
| 10 | 8 | Load a list, then choose one model | The list replaces the known models; then only that one shows | `loaded_models_take_the_place_of_the_known_ones` |
| 7 | 4, 6 | Pick a level on Home | It is in the settings | `on_home_the_model_and_effort_are_for_new_sessions` |

**Code:** `frontend/src/features/model_picker/`

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass. TC4 is left for Govind.

**Good to know:** the effort is the end of the model name, such as `claude-opus-5-5-high`. Anthropic has Low to Max,
OpenAI Low to Extra high, Gemini Low to High.
