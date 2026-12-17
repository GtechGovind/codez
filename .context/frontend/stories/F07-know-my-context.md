# Story F7: Know my context and cost

**As a** user, **I want** to see how full the context is and what this session costs, **so that** I can trim or start fresh before the AI runs out of room.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Command running (context popover open)", "Context nearly full"

![Command running (context popover open)](../design/09-Agent.png)
![Context nearly full](../design/18-Menus.png)

**GPUI:** `canvas()` arc for the ring; segmented `div`s for the bar in the details; GPUI Kit `Popover` for the details.

**Backend:** Usage events give the total. The split by kind needs either token counts per message from the backend, or an estimate from text length (say which on screen).

**Later:** Trimming command output and summarizing old turns. Not shown until they work.

## Acceptance criteria

- **AC1** A ring by the composer shows the context used in % and the session cost. It turns amber past 80%.
- **AC2** The details show the tokens used and the window, with a bar split by kind: system, my messages, replies, command output.
- **AC3** Clicking the ring opens the details: tokens per kind, tokens in, out and cached, and cost.
- **AC4** Details offer "Edit transcript".
- **AC5** Past 85% a calm warning above the composer offers a new session.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Usage event at 24% | Ring 24%, cost shown | `ring_shows_usage` |
| 2 | 1 | Usage event at 82% | Ring turns amber | `ring_turns_amber_past_80` |
| 3 | 2, 3 | Open details | Kinds add up to the total | `context_details_add_up` |
| 4 | 4 | Click Edit transcript | The transcript opens | manual |
| 5 | 5 | Usage at 86% | Warning shows once | `warning_near_full` |

**Code:** `frontend/src/features/session/context.rs`, `frontend/src/ui/context_ring.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 to TC3 and TC5 pass. TC4 is blocked: the backend cannot
save a trimmed transcript, so "Trim" is hidden. The split by kind is an estimate, and the
details say so. The code is in the folder `context/`.

**Change (17 Dec 2026):** Govind removed the context meter from the header, because it repeated the one
by the composer. The older design images still show it.

**Change (17 Dec 2026):** What does not work yet is hidden: "Trim", "Trim command output" and
"Auto-summarize". In a narrow session only the ring shows, and the details have the numbers.

**Change (17 Dec 2026, new design):** the ring is a full circle with the used part filled. The details use icons instead of text.
