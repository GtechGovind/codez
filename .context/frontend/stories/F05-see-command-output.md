# Story F5: See command output

**As a** user, **I want** a side pane with the live output of the running command, **so that** I can follow long builds without leaving the chat.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Command running, output pane"

![Command running, output pane](../design/09-Agent.png)

**GPUI:** Read-only, soft-wrapped `Textarea` in JetBrains Mono: it draws only the lines on screen, and its text can be selected.

**Backend:** Sends output as it arrives, and gives the whole of a cut output with `full_output`. It can stop a task, not one command.

## Acceptance criteria

- **AC1** Ctrl J (Cmd J on macOS) or the pane button shows and hides the output pane. The choice is remembered.
- **AC2** The pane shows the running command and its output as it arrives, then the exit code and time. It follows the end unless the user scrolled up. While a command runs, only about the last 200 KB is kept, and the pane says so.
- **AC3** "Stop" shows only while the command runs. It stops the task. The command keeps the output it printed and says "stopped".
- **AC4** "All commands" lists every command of the session; clicking one shows its output.
- **AC5** Output of 100,000 lines scrolls smoothly.
- **AC6** A new command is shown at once. If the user picked another one during the same task, the pane stays there and offers "Newest command".
- **AC7** The text can be selected and copied. One button copies the command, one copies the shown output. Long lines wrap; a button turns that off.
- **AC8** A cut output says "Rows in the middle are left out". "Show all" loads every line.
- **AC9** The pane is resized from the whole gap beside it.
- **AC10** A row in the chat says in plain words what the command did, or shows the command when that is not certain. Opened, it shows the full command or the written file.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Press Ctrl J twice | Pane shows, then hides | `main_key_j_toggles_the_pane` |
| 2 | 2 | Fake command prints 3 chunks | Chunks appear live, then exit code | `output_streams_into_the_pane` |
| 3 | 2 | Output arrives at the end, then after scrolling up | Follows, then stays | `live_output_follows_the_end_unless_the_user_scrolled_up` |
| 4 | 2 | Command prints far more than 200 KB | Only the end is kept, and it says so | `a_command_that_prints_for_hours_keeps_only_the_end` |
| 5 | 3 | A command ends as stopped | Output stays, marked "stopped" | `a_stopped_command_keeps_its_output` |
| 6 | 3 | Press Stop in the pane mid-run | The task stops | manual |
| 7 | 4 | Click a command | Its output shows | `a_click_shows_that_command` |
| 8 | 5 | Scroll 100,000 lines | Every frame is fast | `a_hundred_thousand_lines_stay_fast` |
| 9 | 6 | New command, with and without a pick | Shown, or offered | `a_new_command_is_shown_unless_the_user_reads` |
| 10 | 7 | Select all, copy, type | Text is copied, nothing changes | `the_output_can_be_selected_and_copied` |
| 11 | 8 | Open a cut output | The gap is named, the raw marker hidden | `rows_left_out_are_not_hidden` |
| 12 | 8 | Press "Show all" | Every line shows | manual |
| 13 | 9 | Drag past the limits | Width stays within them | `the_output_pane_keeps_to_its_limits` |
| 14 | 10 | Common and unclear commands | Plain words, or the command itself | `tests/plain_words.rs` |

**Code:** `frontend/src/features/output/`, `frontend/src/features/session/` (`command_rows.rs`, `plain_words.rs`, `shell.rs`)

**Status:** Built; TC6 and TC12 wait for a try with the real backend

**Result (17 Dec 2026, macOS):** The automatic tests pass. The pane was checked in pictures, light and dark.
