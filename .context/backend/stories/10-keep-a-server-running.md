# Story 10: Keep a server running

**As a** user, **I want** the agent to start a server or a watcher and keep working beside it, **so that**
it can try what it built, and I can see and stop what runs.

## Acceptance criteria

- **AC1** `bash` with `background: true` starts the command and returns after a second, with its id, how it
  is and what it printed so far. A command that fails at once says so with its exit code.
- **AC2** A background process has no time limit. It belongs to the session, so it is still there in the
  next task.
- **AC3** The `process` tool lists them, reads the output of one (cut in the middle if long), and stops one.
- **AC4** At most 8 run at once in a session. One more is refused with a clear message.
- **AC5** They all stop when I press Stop, delete the session or quit the app. Each is killed with
  everything it started.
- **AC6** The side panel shows them above the terminal: the command, running or how it ended, the end of
  its output on a click, and a Stop button for each running one.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2 | Start `echo ready; sleep 30` in the background | Returns after a second with `ready`, still running | `a_background_process_keeps_running_and_tells_how_it_started` |
| 2 | 1 | Start `echo broken; exit 3` in the background | `ended with exit 3` and `[exit 3, …]` | `a_process_that_fails_at_once_says_so` |
| 3 | 3 | List, read one, stop one, read a missing one | Right text each time, the stopped one no longer writes | `the_process_tool_reads_lists_and_stops` |
| 4 | 5 | Stop all, and drop them as the app does when it quits | Neither one runs | `stop_all_and_dropping_end_every_process` |
| 5 | 4 | Start 9 | The 9th is refused | `at_most_eight_run_at_once` |
| 6 | 6 | In the app, ask for a dev server, open the side panel, press its Stop | It shows as running, its output opens on a click, then it shows stopped | manual |

**Code:** `backend/src/tools/background.rs`, `backend/src/tools/bash.rs`, `backend/src/backend.rs`,
`frontend/src/features/output/background.rs`

**Status:** Done, TC6 left
