# Story F5: See command output

**As a** user, **I want** a side panel like a terminal, with every command and its live output, and the files that Codez wrote, **so that** I can follow long builds without leaving the chat.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Command running, output pane"

![Command running, output pane](../design/09-Agent.png)

**GPUI:** Read-only, soft-wrapped `Textarea` in JetBrains Mono: it draws only the lines on screen, and its text can be selected.

**Backend:** Sends output as it arrives, and gives the whole of a cut output with `full_output`. It can stop a task, not one command.

## Acceptance criteria

- **AC1** Ctrl J (Cmd J on macOS) or the pane button shows and hides the output pane. The choice is remembered.
- **AC2** The "Terminal" tab shows all commands of the session with their output, as a terminal does, and the
  time of each. It is dark in both themes and only for reading. It follows the end unless the user scrolled up.
  While a command runs, only about the last 200 KB is kept.
- **AC3** "Stop" shows only while the command runs. It stops the task. The command keeps the output it printed and says "stopped".
- **AC4** A click on a line of the chat opens the panel there and marks that command.
- **AC5** Output of 100,000 lines scrolls smoothly.
- **AC6** The "Files" tab shows the file that Codez wrote last, with line numbers. Below it are the others.
- **AC7** The text can be selected and copied, and one button copies all of it. Long lines wrap; a button turns that off.
- **AC8** Where a long output was cut, the terminal says so. A click on that command in the chat loads all of it.
- **AC9** The pane is resized from the whole gap beside it.
- **AC10** The line in the chat says what a command did only when that is certain. The text of a written file is
  in the Files tab, not in the terminal.
- **AC11** A click on a command in the terminal folds it to one line with its time, and another click opens it
  again. One button folds or opens all. A click in the chat opens its command. "Copy all" copies what is folded too.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Press Ctrl J twice | Pane shows, then hides | `main_key_j_toggles_the_pane` |
| 2 | 2 | Command prints in steps, then another runs | The terminal grows, and is the same as when opened again | `the_terminal_shows_every_command_with_its_output` |
| 3 | 2 | Output arrives at the end, then after scrolling up | Follows, then stays | `live_output_follows_the_end_unless_the_user_scrolled_up` |
| 4 | 2 | Command prints far more than 200 KB | Only the end is kept | `a_command_that_prints_for_hours_keeps_only_the_end` |
| 5 | 3 | A command ends as stopped | Output stays, marked "stopped" | `a_stopped_command_keeps_its_output` |
| 6 | 3 | Press Stop in the pane mid-run | The task stops | manual |
| 7 | 4 | Click a command | The panel opens there, the command is marked | checked in pictures |
| 8 | 5 | Scroll 100,000 lines | Every frame is fast | `a_hundred_thousand_lines_stay_fast` |
| 9 | 6, 10 | Write, change and fail to write files | The right files, the last change last | `the_text_of_a_written_file_is_in_the_files_tab` |
| 10 | 7 | Select all, copy, type | Text is copied, nothing changes | `the_output_can_be_selected_and_copied` |
| 11 | 8 | Open a cut output | The gap is named, the raw marker hidden | `rows_left_out_are_not_hidden` |
| 12 | 8 | Click a cut command in the chat | Every line shows | manual |
| 13 | 9 | Drag past the limits | Width stays within them | `the_output_pane_keeps_to_its_limits` |
| 14 | 10 | Common and unclear commands | Plain words, or the command itself | `tests/plain_words.rs` |
| 15 | 11 | Fold commands, finished and running | One line each, the others stay, a copy has everything | `a_folded_command_is_one_line` |
| 16 | 11 | Click a command twice, then its output | Folds, opens, nothing | `a_click_on_a_command_folds_it` |

**Code:** `frontend/src/features/output/`, `frontend/src/features/session/` (`command_rows.rs`, `plain_words.rs`, `shell.rs`)

**Status:** Built; TC6 and TC12 wait for a try with the real backend

**Result (17 Dec 2026, macOS):** The automatic tests pass. The pane was checked in pictures, light and dark.

**Change (17 Dec 2026, new design):** the panel was one command at a time, with a list of all commands. Now it is one terminal.
The chat no longer opens commands or files in place.
