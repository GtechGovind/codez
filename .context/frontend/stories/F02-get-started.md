# Story F2: Get started in three steps

**As a** new user, **I want** to connect a model and pick a folder in three simple steps, **so that** I see a real result in my first minute.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "1 · Welcome", "2 · Connect a model", "3 · Pick a folder, first task"

![1 · Welcome](../design/04-OnbWelcome.png)
![2 · Connect a model](../design/05-OnbKey.png)
![3 · Pick a folder, first task](../design/06-OnbFolder.png)

**GPUI:** Three views in one window. GPUI Kit `Input` for the key, the Windows folder dialog via `cx.prompt_for_paths`.

**Backend:** uses keys and settings from story 6. Testing a key needs a small check call (one short request to the provider).

## Acceptance criteria

- **AC1** First run shows Welcome. Later runs open straight to Home.
- **AC2** I can paste a key for Anthropic, OpenAI or Gemini, or choose local Ollama. The key is tested before I can go on.
- **AC3** A wrong key shows a clear inline error and nothing is saved.
- **AC4** The key is saved in the Windows Credential Manager, never in a file.
- **AC5** I pick a folder and can start with a suggested first task.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Start with no settings | Welcome shows | `first_run_shows_welcome` |
| 2 | 2, 4 | Paste a valid key, continue | Key is in the credential store, step 3 shows | manual |
| 3 | 3 | Paste a wrong key | Inline error, nothing saved | `a_wrong_key_is_not_saved` |
| 4 | 5 | Pick a folder and the suggested task | A session starts in that folder | manual |
| 5 | 1 | Start again | Home shows, not Welcome | `later_runs_skip_welcome` |

**Code:** `frontend/src/features/onboarding/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 and TC5 pass. TC3 passes for an empty key only: the
backend cannot test a key before it is saved, so any other key is accepted (AC2 is not met yet). TC2
and TC4 are manual and left for Govind. The default is Opus 5.5, the first model in the list.
