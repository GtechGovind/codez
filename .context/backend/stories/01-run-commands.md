# Story 1: Run commands

**As a** user, **I want** the agent to run bash commands in my project folder, **so that** it can do real
work.

## Acceptance criteria

- **AC1** A command runs in the project folder, and I get its output and exit code.
- **AC2** A command that takes too long is stopped, with everything it started.
- **AC3** A job started in the background keeps running and does not block the agent.
- **AC4** Very long output is shortened in the middle. The full output stays in a file.
- **AC5** On Windows it uses Git's bash, not WSL.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Print to stdout and stderr, exit with 3 | Both texts and `[exit 3, …]` | `returns_stdout_stderr_and_exit_code` |
| 2 | 1 | Write a file with a relative path | The file is in the project folder | `runs_in_the_project_folder` |
| 3 | 2 | Start a child process, then pass the time limit | Command and child are both gone | `timeout_kills_the_command_and_its_children` |
| 4 | 3 | Start a background job with `nohup … &` | Returns at once, and the job finishes later | `background_job_keeps_running_without_blocking` |
| 5 | 4 | Print 5000 lines with a small limit | Start and end shown, all lines in the file | `long_output_is_cut_in_the_middle_but_kept_in_the_file` |
| 6 | 5 | From PowerShell: `cargo run --example bash -- "uname -s"` | `MINGW64_NT…` | manual |

**Code:** `backend/src/tools/bash.rs`

**Result (17 Dec 2026, Windows 11):** all test cases pass.
