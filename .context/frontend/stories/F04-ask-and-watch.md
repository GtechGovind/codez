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
- **AC3** The chat does not show commands, files or changes, only a short line: "Running a command · tests",
  "Created a file · retry.rs", "Ran 3 commands". A click shows them in the side panel (F5).
- **AC4** Send turns into Stop in the same place. Stop or Esc ends the task within a second and says so.
- **AC5** The view keeps 60 fps while text streams, and follows the bottom unless I scroll up.
- **AC6** A text I have not sent stays with its session, and Home has its own.
- **AC7** While a task runs, the message box is blank. Enter keeps my text and says when I can send it. The line
  below says that AI can make mistakes, and that Esc stops.
- **AC8** In the empty composer, the up arrow brings back my last messages, and the down arrow goes back.
- **AC9** In a narrow session, whole parts of the bar are left out (effort text, then meter text), never half a word.
- **AC10** On Home the folders are tabs: the last 3, and a menu with a search for the rest. The current one is
  always a tab.
- **AC11** While the task runs and nothing else moves, a row says so: "Writing a command, 2.1k characters",
  or a small moving star with "Thinking". Every 4 seconds its letters scramble into another such word.
- **AC12** When I read further up, a round button goes to the latest message. It says "New text" or "Answer ready" if something came.
- **AC13** Each session keeps my place. A session I open for the first time starts at the bottom.
- **AC14** Code has colours, its language and a copy button. Diffs have red and green lines.
- **AC15** A selection can go over several messages, mine included.
- **AC16** ⌘ F or Ctrl F finds text in my messages and the replies.
- **AC17** A Mermaid block is drawn as a diagram in the colours of the theme, with a button that copies its code.
  It stays code while it is being written, and if it has a mistake. A wide one scrolls sideways.
- **AC18** A picture in a reply shows: a file of the project (path from the project folder, or a full one), a picture
  from the web, or a `data:` address. PNG, JPEG, GIF, WebP and SVG. It is never wider than the chat. A file that
  comes later, or changes, shows too. One that cannot be loaded shows a broken picture and its name.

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
| 11 | 10 | Pick a folder that is not among the first 3 | It becomes the first tab | `home_shows_the_current_folder_among_its_tabs` |
| 12 | 11 | The AI writes a long command, or is quiet after a text | The row shows | `progress_shows_while_a_command_is_written`, `a_quiet_reply_shows_that_we_wait` |
| 13 | 12 | Scroll up, new text comes, the task ends | "New text", then "Answer ready" | `the_button_says_what_is_new` |
| 14 | 13 | Scroll up, switch the session and back | The same place | `each_session_keeps_its_place` |
| 15 | 14 | Code in 17 languages, and a patch | Colours in light and dark | `common_languages_have_colours`, `a_diff_has_red_and_green_lines` |
| 16 | 14 | Click the copy button of a code block | The code is copied | manual |
| 17 | 15 | Drag from my message into the reply and back | Both are selected, in order | manual |
| 18 | 16 | Find text, then Enter, Shift+Enter, Esc | Goes to each match, then closes | `finding_goes_to_messages` |
| 19 | 3 | Common commands, running, done and failed | The right line, never the command | `the_chat_names_the_deed_and_not_the_command`, `a_running_command`, `a_group_counts_files_once` |
| 20 | 17 | A finished block, an open one, one with a mistake | A diagram, code, code | `only_a_finished_mermaid_block_is_a_diagram`, `a_block_that_is_still_written_is_not_closed`, `a_mistake_leaves_the_code` |
| 21 | 17 | Flow, sequence, class, entity, state, git, Gantt, pie and mind map diagrams | Readable in light and dark | `text_on_an_own_fill_can_be_read`, checked in pictures |
| 22 | 11 | Watch the words of Thinking | They scramble from one into the next | `a_word_scrambles_into_the_next_one` |
| 23 | 18 | A path with spaces, a full path, `file://` | The right file | `a_picture_is_found_in_the_folder_of_the_session` |
| 24 | 18 | Show a picture before the file is there | Its name, then the picture with its room | `a_picture_gets_its_room_once_it_is_loaded` |
| 25 | 18 | A picture from the web | It is loaded | `a_picture_comes_from_the_web` |

**Code:** `frontend/src/features/session/` (`state.rs`, `view.rs`, `chat.rs`, `message.rs`, `diagram.rs`, `hints.rs`, `thinking.rs`, `home.rs`, `find/`, `composer.rs`), `frontend/src/theme/code.rs`, `frontend/src/theme/mermaid.rs`, `frontend/src/bridge.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 to TC3 pass on the state, with a list of events. TC4 and
TC5 are manual and left for Govind. Queuing a follow-up is not possible yet, so Enter does nothing
while a task runs.

**Result (17 Dec 2026, macOS):** TC7 and TC9 to TC11 pass. TC8 was seen in a picture of the window.
Attaching files is hidden. Effort is in [F8](F08-pick-a-model.md).

**Result (17 Dec 2026, macOS):** TC6 and TC12 to TC15 and TC18 pass. TC16 and TC17 were checked off screen in the real
workspace. In nested lists, the first item is 4 px closer to its parent than the others are to each
other: GPUI Kit has no setting for this.
