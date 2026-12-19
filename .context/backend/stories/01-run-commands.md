# Story 1: Run commands

**As a** user, **I want** the agent to run bash commands in my project folder, **so that** it can do real
work.

## Acceptance criteria

- **AC1** A command runs in the project folder, and I get its output and exit code.
- **AC2** A command that takes too long is stopped, with everything it started.
- **AC3** A job started in the background keeps running and does not block the agent. See story 10 for background processes that Codez follows.
- **AC4** Very long output is shortened in the middle. The full output stays in a file.
- **AC5** On Windows it uses Git's bash, not WSL.
- **AC6** New output is reported a few times a second while the command runs. Letters are never cut in half,
  and a command that prints gigabytes costs no more than 8 KB each time and 1 MB in all.
- **AC7** A command I stop is killed with everything it started, and what it printed is kept.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Print to stdout and stderr, exit with 3 | Both texts and `[exit 3, …]` | `returns_stdout_stderr_and_exit_code` |
| 2 | 1 | Write a file with a relative path | The file is in the project folder | `runs_in_the_project_folder` |
| 3 | 2 | Start a child process, then pass the time limit | Command and child are both gone | `timeout_kills_the_command_and_its_children` |
| 4 | 3 | Start a background job with `nohup … &` | Returns at once, and the job finishes later | `background_job_keeps_running_without_blocking` |
| 5 | 4 | Print 5000 lines with a small limit | Start and end shown, all lines in the file | `long_output_is_cut_in_the_middle_but_kept_in_the_file` |
| 6 | 5 | From PowerShell: `cargo run --example bash -- "uname -s"` | `MINGW64_NT…` | manual |
| 7 | 6 | Print, wait, print | Each piece is reported once, while it runs | `output_is_reported_while_the_command_runs` |
| 8 | 6 | Write a letter byte by byte, print too fast, print for long | Whole letters, newest 8 KB, end at 1 MB | tests in `output.rs` |
| 9 | 7 | Stop a command that has a child | Both gone, output and `[stopped by the user, …]` | `a_stop_kills_the_command_and_its_children_but_keeps_the_output` |

**Code:** `backend/src/tools/bash.rs`, `backend/src/tools/output.rs`

**Status:** Done

**Checked (17 Dec 2026):** all automatic test cases pass on macOS and Windows 11, TC6 on Windows 11.
