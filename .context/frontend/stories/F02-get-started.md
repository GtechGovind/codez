# Story F2: Get started in three steps

**As a** new user, **I want** to connect a model and pick a folder in three simple steps, **so that** I see a real result in my first minute.

**Design:** [start 1 welcome](../design/start-1-welcome.png), [start 2 model](../design/start-2-model.png), [start 3 folder](../design/start-3-folder.png)

**GPUI:** Three views in one window. GPUI Kit `Input` for the key, the folder dialog of the system via `cx.prompt_for_paths`.

**Backend:** keys and settings of story 6. It cannot test a key, so a wrong one is found by the first task.

## Acceptance criteria

- **AC1** First run shows Welcome. Later runs open straight to Home.
- **AC2** I can paste a key for every provider that Codez knows, choose local Ollama, or add my own server with the same
  sheet as in Settings (F11).
- **AC3** Without a key Continue does not go on: an inline error says so, and nothing is saved. A key that the provider refuses
  shows as rejected after the first task.
- **AC4** The key is saved in the credential store of the system, never in a file, and the page names that store.
- **AC5** I pick a folder and can start with a suggested first task.
- **AC6** "Skip for now" leaves out the model, the folder, or both. Nothing is saved then, and Settings has it all.
- **AC7** If Codez knows no models of the provider, such as OpenRouter, Continue loads its list first. A problem, such
  as a refused key, shows there.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Start with no settings | Welcome shows | `first_run_shows_welcome` |
| 2 | 2, 4 | Paste a valid key, continue | Key is in the credential store, step 3 shows | manual |
| 3 | 3 | Go on with an empty key | Inline error, nothing saved | `a_wrong_key_is_not_saved` |
| 4 | 5 | Pick a folder and the suggested task | A session starts in that folder | manual |
| 6 | 6 | Skip the model, then the folder | Home shows, no key saved | `the_model_and_the_folder_can_be_skipped` |
| 7 | 2 | Open the sheet for my own server and cancel | Step 2 stays | `a_cancelled_custom_provider_stays_at_the_step` |
| 8 | 7 | First model with and without a loaded list | One of the list; at OpenRouter its Auto Router | `a_provider_with_unknown_models_starts_with_one_of_its_list` |
| 5 | 1 | Start again | Home shows, not Welcome | `later_runs_skip_welcome` |

**Code:** `frontend/src/features/onboarding/`

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass. TC2 and TC4 are left for Govind.
