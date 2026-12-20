# Story 4: Complete a task

**As a** user, **I want** to give a task and get the finished result, **so that** I do not have to run
the steps myself.

## Acceptance criteria

- **AC1** The agent keeps working, command after command, until the AI gives a final answer.
- **AC2** I see the text, each command, its output and the usage as they happen.
- **AC3** A failing command does not end the task. The AI sees the error and decides.
- **AC4** After each turn the AI sees its context size, tokens and time, and the cost if the provider reports it.
- **AC5** If the AI cannot be reached, I get a clear error, and I can send a message again.
- **AC6** The AI knows that it is Codez, how it should work, what the app shows, and how the app is used.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2 | AI creates a file, then answers | File exists, events arrive in order | `works_until_the_final_answer` |
| 2 | 3 | AI runs a command that fails | Next request holds the exit code, task completes | `a_failing_command_does_not_end_the_task` |
| 3 | 3 | AI asks for a tool that does not exist | AI is told, task completes | `an_unknown_tool_is_reported_to_the_ai` |
| 4 | 4 | Run one turn | Output ends with the status line | `the_ai_sees_the_status_line` |
| 5 | 5 | Server refuses, then works | Error, then the next message completes | `the_session_works_again_after_an_error` |
| 6 | 1 | A reply is cut off by the length limit | The AI is asked to continue | `a_cut_off_reply_is_continued` |
| 7 | all | `cargo run --example chat` with a real coding task | The task is done | manual |
| 8 | 2 | A command prints and goes on running | Its output so far is reported | `a_running_command_reports_its_output` |
| 9 | 6 | Ask "who are you?" and "how do I rename a session?" | Codez; F2 or the menu | manual |

**Code:** `backend/src/agent.rs`, `backend/prompts/system_prompt.md`

**Status:** Done, TC9 left

**Checked (17 Dec 2026):** all automatic test cases pass on macOS and Windows 11. Govind did TC7. TC9 needs a real AI.
