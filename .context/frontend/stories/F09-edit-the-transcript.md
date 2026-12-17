# Story F9: Read and edit the transcript

**As a** user, **I want** to fix, trim or remove what the AI sees, even in very long sessions, **so that** the AI works from the right context.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Edit transcript"

![Edit transcript](../design/14-Transcript.png)

**GPUI:** Variable-height virtual `list()`: only rows on screen are drawn, so 3,000 messages stay smooth.

**Backend:** reads the transcript, and takes in the changes of its file before each turn (story 5).

**Not in the window:** editing. The design draws Edit, Trim, Delete, Save and "Summarize into one note".
The page is for reading, and "Edit file" opens the transcript file in your editor instead.

## Acceptance criteria

- **AC1** Ctrl E opens the transcript. It shows exactly what the model sees on its next turn.
- **AC2** "Edit file" opens the transcript file in the editor. It waits while Codez works in the session.
- **AC3** Search and filters (All, Big output) find messages in long sessions. Old turns fold into one row.
- **AC4** What I save in the editor shows when I come back to the window, and the list keeps its place.
- **AC5** A session with 3,000 messages opens in under 300 ms and scrolls smoothly.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2, 4 | Press Edit file, change a message, save, come back, send | The page shows the edit, and the AI sees it | manual |
| 2 | 3 | Search "retry" | Only matching messages | `search_filters_the_transcript` |
| 3 | 3 | Choose Big output | Only long outputs | `big_output_filter_shows_only_long_outputs` |
| 4 | 3 | Open a long session | The old turns are one row | `old_turns_fold_into_one_row` |
| 5 | 4 | Come back without a change | The list is not built again | `the_same_messages_are_not_news` |
| 6 | 5 | Open 3,000 messages | Under 300 ms, smooth scroll | manual (timed) |

**Code:** `frontend/src/features/transcript/`

**Status:** Done, manual checks left

**Result (17 Dec 2026, macOS):** TC2 to TC5 pass. TC1 and TC6 are manual and left for Govind.
