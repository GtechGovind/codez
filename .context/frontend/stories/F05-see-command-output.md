# Story F5: See command output

**As a** user, **I want** a side pane with the live output of the running command, **so that** I can follow long builds without leaving the chat.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Command running, output pane"

![Command running, output pane](../design/09-Agent.png)

**GPUI:** Resizable split; output in JetBrains Mono inside a virtual `list()` so long output stays fast.

**Backend:** Needs output as it arrives. If the backend only sends output when a command finishes, add a "command output" event, or stop only the task, not one command.

## Acceptance criteria

- **AC1** Ctrl J or the pane button shows and hides the output pane. The choice is remembered.
- **AC2** The pane shows the running command and its output as it arrives, then the exit code and time.
- **AC3** "Stop command" ends only that command; the agent is told and carries on.
- **AC4** "All commands" lists every command of the session; clicking one shows its output.
- **AC5** Output of 100,000 lines scrolls smoothly.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Press Ctrl J twice | Pane shows, then hides | `main_key_j_toggles_the_pane` |
| 2 | 2 | Fake command prints 3 chunks | Chunks appear live, then exit code | `output_streams_into_the_pane` |
| 3 | 3 | Stop command mid-run | Command ends, task continues | manual |
| 4 | 5 | Load 100,000 lines | Scrolling stays smooth | manual |

**Code:** `frontend/src/features/output/`

**Status:** Partly done: waits for the backend

**Result (17 Dec 2026, Windows 11):** TC1 passes. TC2 passes for the state, but the output shows
only when the command ends: the backend sends no output before that. TC3 is blocked: the backend can
stop a task, not one command, so "Stop command" shows "Coming soon". TC4 is manual and left for
Govind.
