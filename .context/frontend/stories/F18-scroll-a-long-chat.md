# Story F18: Scroll a long chat smoothly

**As a** user, **I want** a chat with thousands of rows to scroll, resize and stream as smoothly as a short one,
**so that** long tasks do not make the app feel stuck.

**Today:** at 3000 rows a window resize, a sidebar toggle or dragging the output pane takes **514 ms per frame**,
because `ListState::measure_all` measures every row again. With find open, scrolling takes **59 ms per frame**,
because the search is O(rows²) and runs again nearly every frame.

**GPUI:** `ListState` with heights kept per width; views cached so that scrolling does not render the whole window.

## Acceptance criteria

- **AC1** At 3000 rows, a frame while scrolling takes under 8 ms (120 Hz) on a 2022 laptop, with and without find
  open.
- **AC2** At 3000 rows, resizing the window, toggling the sidebar or dragging the output pane takes under 16 ms per
  frame: only rows on screen are measured at once, the others when they come into view.
- **AC3** Find (⌘F) searches once per change of the query or of the entries, in O(rows), not each frame.
- **AC4** Rendering does no work that grows with the whole chat: `rows()`, `Progress::of`, `changes` and
  `note_arrivals` run when the session changes, not in `render`. The output pane does not update its log every frame.
- **AC5** While a reply streams, only the last row is laid out again, and the reply is not copied whole per token.
- **AC6** A row on screen is not cloned or scanned for mermaid on each frame.
- **AC7** The vertical wheel always scrolls the chat; a wide mermaid diagram only takes horizontal movement.
- **AC8** Scrolling stays even: the same wheel step moves the same distance everywhere in the chat (F14 AC7 still holds).

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 8 | Scroll a long session from top to bottom | Even steps | `a_long_session_scrolls_evenly` |
| 2 | 8 | A picture loads while scrolled | It gets its room once | `a_picture_gets_its_room_once_it_is_loaded` |
| 3 | 2 | 3000 rows, change the width 10 times | Rows measured per frame ≤ rows on screen | to write |
| 4 | 3 | 3000 rows, find open, 100 frames | One search, not 100 | to write |
| 5 | 4 | 3000 rows, render 100 times without changes | `rows()` built once | to write |
| 6 | 5 | Stream 1000 tokens into the last row | Only the last row is laid out again | to write |
| 7 | 7 | Wheel down over a wide diagram | The chat scrolls | manual |
| 8 | 1, 2 | 3000-row session with the FPS monitor: scroll, resize, toggle sidebar, drag output pane, find open | ≤ 8 ms scroll, ≤ 16 ms resize | manual |
| 9 | 8 | Scroll up into a reply taller than three screens | What follows it stays on the screen | `what_follows_a_very_long_reply_stays_on_the_screen` |

**Code:** `frontend/src/features/session/chat.rs`, `frontend/src/features/session/view.rs`,
`frontend/src/features/session/find/page.rs`, `frontend/src/features/session/message.rs`,
`frontend/src/features/session/diagram.rs`, `frontend/src/features/output/`

**Tests:** `frontend/tests/scrolling.rs`

**Issue:** [#68](https://github.com/GtechGovind/codez/issues/68) (related: [#57](https://github.com/GtechGovind/codez/issues/57))

**Status:** Mostly done, in PR #83 (#68): at 3000 rows a frame takes about 1.1 ms in a release build; TC3–6 to write, manual TCs left
