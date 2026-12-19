# Story F19: Remove an API key

**As a** user, **I want** to remove a key I saved, **so that** I can stop using a provider or get rid of a key that
leaked, without opening the system's key store.

**Today:** Settings has Add key, Replace and Cancel only. `Backend::delete_api_key` exists but nothing calls it,
while `wiki/Settings.md` says the key can be removed.

**Design:** the provider row of Settings › Providers (F11), with a Remove button next to Replace.

**Backend:** `delete_api_key` (story 2).

## Acceptance criteria

- **AC1** A provider with a saved key shows Remove next to Replace.
- **AC2** Remove asks first, names the provider, and starts at Cancel.
- **AC3** After removing, the key is gone from the key store, the row shows Add key, and the model picker marks
  the provider as not connected, unless an environment variable still gives a key; then the row says so.
- **AC4** A failure of the key store (for example a denied prompt) shows its own reason, not "no key".
- **AC5** Removing a key while a task of that provider runs does not stop the task; the next task uses the new state.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Save a key | Remove shows | to write |
| 2 | 2 | Press Remove | The question names the provider, starts at Cancel | to write |
| 3 | 3 | Remove the Anthropic key, no variable | Add key; picker says not connected | to write |
| 4 | 3 | Remove it with `ANTHROPIC_API_KEY` set | The row says the variable is used | to write |
| 5 | 4 | Deny the macOS Keychain prompt | The reason is the key store | manual |

**Code:** `frontend/src/features/settings/providers.rs`, `frontend/src/app.rs`, `backend/src/keys.rs`,
`backend/src/backend.rs`

**Issue:** [#50](https://github.com/GtechGovind/codez/issues/50) (related: [#46](https://github.com/GtechGovind/codez/issues/46))

**Status:** In progress, in PR #83 (round 2 of the audit fixes, #50): Remove is built; TC1–4 to write, TC5 manual
