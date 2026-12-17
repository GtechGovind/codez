# Story 5: Edit the context

**As a** user, **I want** the AI to clean up its own transcript, **so that** long tasks stay focused and
cheap.

## Acceptance criteria

- **AC1** The AI is told where its transcript file is and that it may edit it.
- **AC2** An edit is used from the next request, and work done in the same turn is kept.
- **AC3** I can also edit the file myself while the app is closed.
- **AC4** An edit that is not valid JSON is ignored, and the AI is told.
- **AC5** If the provider refuses an edited transcript, the last good one comes back and the AI is told.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2 | AI shortens an old message with a command | Next request has the short version and the new output | `an_edit_by_the_ai_is_used_next` |
| 2 | 3 | Edit the file, then open the session | The edit is there | `an_edit_made_while_closed_is_used` |
| 3 | 4 | Write broken JSON into the file | Old transcript kept, with a note | `a_broken_edit_is_ignored` |
| 4 | 5 | Server refuses the edited transcript | Good transcript restored, task completes | `a_refused_edit_is_rolled_back` |
| 5 | 5 | Edit while closed, send a message, server refuses | Good transcript restored, my new message is kept | `a_refused_edit_keeps_my_new_message` |
| 6 | 2 | Edit a transcript that has AI reasoning | Reasoning removed, as it no longer fits | `an_edit_drops_old_reasoning` |

**Code:** `backend/src/session/transcript.rs`

**Status:** Done

**Checked (17 Dec 2026):** all automatic test cases pass on macOS and Windows 11.
