# Story F7: Know my context and cost

**As a** user, **I want** to see how full the context is and what this session costs, **so that** I can trim or start fresh before the AI runs out of room.

**Design:** [running](../design/running.png)

**GPUI:** `canvas()` arc for the ring; segmented `div`s for the bar in the details; GPUI Kit `Popover` for the details.

**Backend:** Usage events give the total. The split by kind is an estimate from the length of the texts, and the details
say so.

**Later:** Trimming command output and summarizing old turns. Not shown until they work.

## Acceptance criteria

- **AC1** A ring by the composer is a full circle with the used part filled, beside the % and, if the provider reports it, the cost of the session.
  It turns amber past 80%. In a narrow session only the ring shows.
- **AC2** The details show the tokens used and the window, with a bar split by kind: system, my messages, replies, command output.
- **AC3** Clicking the ring opens the details: tokens per kind, tokens in, out and cached, and the cost if the provider reports it.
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

**Code:** `frontend/src/features/session/context/`, `frontend/src/ui/context_ring.rs`

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass. TC4 is left for Govind.
