# Story F5: See command output

**As a** user, **I want** a side panel like a terminal, with every command and its live output, and the files that Codez wrote, **so that** I can follow long builds without leaving the chat.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Command running, output pane"

![Command running, output pane](../design/09-Agent.png)

**GPUI:** A `list` of rows, with text that can be selected but has no cursor. It draws only the rows on screen. The Files tab is made of the same text.

**Backend:** Sends output as it arrives, and gives the whole of a cut output with `full_output`. It can stop a task, not one command.

## Acceptance criteria

- **AC1** Ctrl J (Cmd J on macOS) or the pane button shows and hides the output pane. The choice is remembered.
- **AC2** The "Terminal" tab shows each command of the session as a small card: the command, its time and its
  output. It is dark in both themes. Nothing in it looks like a field to type in. It follows the end unless the user scrolled up.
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
- **AC11** A click on a command folds its card to the command and its time, and another click opens it again.
  One button folds or opens all. A click in the chat opens its card. "Copy all" copies what is folded too.
- **AC12** A card shows the last 12 lines of a long output. "Show all lines" opens it, with the number of lines.
- **AC13** A button on a card copies its command and output. It shows when the mouse is on the card.
- **AC14** A command that ends within 400 ms shows no loading state, in the card and in the chat. Nothing jumps
  when a command ends.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Press Ctrl J twice | Pane shows, then hides | `main_key_j_toggles_the_pane` |
| 2 | 2 | Command prints in steps, then another runs | The terminal grows, and is the same as when opened again | `every_command_is_a_card_with_its_output` |
| 3 | 2 | Output arrives at the end, then after scrolling up | Follows, then stays | `live_output_follows_the_end_unless_the_user_scrolled_up` |
| 4 | 2 | Command prints far more than 200 KB | Only the end is kept | `a_command_that_prints_for_hours_keeps_only_the_end` |
| 5 | 3 | A command ends as stopped | Output stays, marked "stopped" | `a_stopped_command_keeps_its_output` |
| 6 | 3 | Press Stop in the pane mid-run | The task stops | manual |
| 7 | 4 | Click a command | The panel opens there, the command is marked | checked in pictures |
| 8 | 5 | Scroll 100,000 lines | Every frame is fast | `a_hundred_thousand_lines_stay_fast` |
| 9 | 6, 10 | Write, change and fail to write files | The right files, the last change last | `the_text_of_a_written_file_is_in_the_files_tab` |
| 10 | 7 | Select with the mouse and copy; copy all | Text is copied, no cursor shows | manual |
| 11 | 8 | Open a cut output | The gap is named, the raw marker hidden | `rows_left_out_are_not_hidden` |
| 12 | 8 | Click a cut command in the chat | Every line shows | manual |
| 13 | 9 | Drag past the limits | Width stays within them | `the_output_pane_keeps_to_its_limits` |
| 14 | 10 | Common and unclear commands | Plain words, or the command itself | `tests/plain_words.rs` |
| 15 | 11 | Fold commands, finished and running | Only the command stays, a copy has everything | `a_folded_card_shows_only_its_command` |
| 16 | 11 | Click a command twice, then its output | Folds, opens, nothing | `a_click_on_a_command_folds_its_card` |
| 17 | 12 | A command prints more than 12 lines | The last 12, then all after a click | `a_card_shows_the_end_of_a_long_output` |
| 18 | 13, 14 | Copy one card; run a command of 0.1 s | Its text is copied; no flash | checked in pictures |

**Code:** `frontend/src/features/output/`, `frontend/src/features/session/` (`command_rows.rs`, `plain_words.rs`, `shell.rs`)

**Status:** Built; TC6 and TC12 wait for a try with the real backend

**Result (17 Dec 2026, macOS):** The automatic tests pass. The pane was checked in pictures, light and dark.

**Change (17 Dec 2026, new design):** the panel was one command at a time, with a list of all commands. Now it is one terminal.
The chat no longer opens commands or files in place.

**Change (17 Dec 2026, cards):** the terminal was one long text field with a text cursor, which looked as if one could type
in it. Now every command is a card.
