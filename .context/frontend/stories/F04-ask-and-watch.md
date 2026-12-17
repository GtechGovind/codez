# Story F4: Ask and watch it work

**As a** user, **I want** to type a task and watch the agent think, write and run commands live, **so that** I always know what it is doing.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Home", "Thinking and streaming", "Command running"

![Home](../design/07-Main.png)
![Thinking and streaming](../design/08-Streaming.png)
![Command running](../design/09-Agent.png)

**GPUI:** GPUI Kit multi-line `Input`; GPUI Kit Markdown for replies; backend events reach the view through `cx.spawn`, never blocking the UI thread.

**Backend:** `send`, `stop` and the event channel (story 6).

**Later:** Queuing a follow-up while a task runs, and attaching files. Not shown until they work.

## Acceptance criteria

- **AC1** Enter sends, Shift+Enter adds a line. My message shows at once.
- **AC2** "Thinking" shows within 100 ms, then the reply streams in with Markdown and code.
- **AC3** Each command shows as a row: running with a spinner and timer, then "Ran …" with its exit status. Several in a row fold into "Ran 3 commands".
- **AC4** Send turns into Stop in the same place. Stop or Esc ends the task within a second and says so.
- **AC5** The view keeps 60 fps while text streams, and follows the bottom unless I scroll up.
- **AC6** A text I have not sent stays with its session, and Home has its own.
- **AC7** While a task runs, the composer says what I can do. Enter keeps my text and says when I can send it.
- **AC8** In the empty composer, the up arrow brings back my last messages, and the down arrow goes back.
- **AC9** In a narrow session, whole parts of the bar are left out (effort text, then meter text), never half a word.
- **AC10** The folder pill always shows the name of the folder. The middle of a long path is left out, and the tooltip has all of it.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Type and press Enter | Message shows, Thinking within 100 ms | `a_message_shows_at_once` |
| 2 | 2 | Fake backend streams text and two commands | Rows appear in order, then fold | `events_render_in_order` |
| 3 | 3 | Press Esc while a command runs | Stopped ending, composer ready | `esc_stops_the_task` |
| 4 | 4 | Scroll up while streaming | View stays where I left it | manual |
| 5 | 5 | Real task with a real key | Smooth, nothing frozen | manual |
| 6 | 5 | Scroll up through a long session | Every step moves the same distance, the scroll bar is right | `a_long_session_scrolls_evenly` |
| 7 | 6 | Write in Home and two sessions, switch | Each has its own text | `each_session_keeps_its_draft` |
| 8 | 7 | Press Enter while a task runs | The text stays, a hint shows | manual |
| 9 | 8 | Up, up, down, down | Last, older, last, empty | `the_up_arrow_brings_back_messages`, `arrows_bring_back_sent_messages` |
| 10 | 9 | Open the output pane in a narrow window | No part is cut | `a_narrow_bar_leaves_out_whole_parts` |
| 11 | 10 | Pick a deep folder | `~/…/acme/api` | `the_middle_gives_way_first` |

**Code:** `frontend/src/features/session/` (`state.rs`, `view.rs`, `composer.rs`), `frontend/src/bridge.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 to TC3 pass on the state, with a list of events. TC4 and
TC5 are manual and left for Govind. Queuing a follow-up is not possible yet, so Enter does nothing
while a task runs.

**Result (17 Dec 2026, macOS):** TC7 and TC9 to TC11 pass. TC8 was seen in a picture of the window.
Attaching files is hidden. Effort is in [F8](F08-pick-a-model.md).
