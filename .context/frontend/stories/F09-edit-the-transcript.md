# Story F9: Edit the transcript

**As a** user, **I want** to fix, trim or remove what the AI sees, even in very long sessions, **so that** the AI works from the right context.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Edit transcript"

![Edit transcript](../design/14-Transcript.png)

**GPUI:** Variable-height virtual `list()`: only rows on screen are drawn, so 3,000 messages stay smooth.

**Backend:** get and save the transcript (story 5).

**Later:** "Summarize into one note" is shown with a LATER badge.

## Acceptance criteria

- **AC1** Ctrl E opens edit mode. The model sees exactly this on its next turn.
- **AC2** I can edit or revert a message, trim or delete a command's output, and remove everything after a point.
- **AC3** Search and filters (All, Edited, Big output) find messages in long sessions. Old turns fold into one row with "Trim all output".
- **AC4** Save applies the changes, Discard drops them, Ctrl Z undoes the last change.
- **AC5** A session with 3,000 messages opens in under 300 ms and scrolls smoothly.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 4 | Edit a message, Save, send | AI sees the edit | manual |
| 2 | 2 | Trim one output, Save | Transcript holds the trimmed output | `trim_output_is_saved` |
| 3 | 3 | Search "retry" | Only matching messages | `search_filters_the_transcript` |
| 4 | 4 | Edit, then Ctrl Z, then Discard | Nothing changed | `discard_keeps_the_transcript` |
| 5 | 5 | Open 3,000 messages | Under 300 ms, smooth scroll | manual (timed) |

**Code:** `frontend/src/features/transcript/`

**Status:** Partly done: waits for the backend

**Result (17 Dec 2026, Windows 11):** Read-only for now. TC3 passes. TC1, TC2 and TC4 are blocked:
the backend cannot save a transcript, so Edit, Trim, Delete, Discard and Save show "Coming soon".
TC5 is manual and left for Govind.
