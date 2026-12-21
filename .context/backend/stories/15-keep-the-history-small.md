# Story 15: Keep the history small

**As a** user, **I want** old command outputs and subchat reports to take little room in what is sent to the AI,
**so that** long sessions stay cheap and the context does not fill up.

**Today:** every output and every subchat report stays in the transcript at full size and is sent again with
every request. This costs 10 to 30 times more than the system prompt (story 14).

## Acceptance criteria

- **AC1** Outputs of tool calls older than the last few steps are sent shortened: the first and last lines and a
  note "[codez] shortened, full output: <ref>". The full output stays on disk.
- **AC2** The agent can read a shortened output whole again: the note names the call, and the transcript has it.
- **AC3** A subchat's final report is kept whole until the parent's task ends, then shortened the same way.
- **AC4** The transcript on disk and the chat in the app keep everything; only what is sent is shortened.
- **AC5** Shortening is stable: the same history gives the same request, so the prompt cache keeps working.
  What was shortened once is never sent whole again unless the agent asks. The part sent whole grows to about
  37,000 tokens and then shrinks to about 14,000 in one step, so a step costs one cache miss.
- **AC8** Anthropic's models (also on Bedrock and Vertex) get their history whole. They bind their thinking to
  everything before it, so a changed old message makes the thinking after it invalid, and a task's thinking
  must all be sent back. Their cache makes the old messages cheap: shortening saved 8% there in a replay of real
  sessions, and halved the cost where nothing is cached.
- **AC6** Settings or the transcript editor (story 5) can turn it off for a session.
- **AC7** The context meter (F7) shows the size that is really sent.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | A task with 20 commands of 50 KB each | Old outputs sent shortened, the last ones whole | `old_outputs_are_sent_shortened_and_the_last_ones_whole` |
| 2 | 2 | The agent reads a shortened output | It gets all of it | manual |
| 3 | 4 | Open the transcript after the task | Every output whole | by design: only the request is shortened |
| 4 | 5 | Build the request twice | Same bytes | `the_same_history_gives_the_same_request` |
| 4b | 5 | Add messages one by one | A request starts like the one before, except at a step | `between_two_steps_a_request_starts_like_the_one_before` |
| 4c | 8 | A signed call | Its input is kept | `a_signed_call_keeps_its_input` |
| 5 | 3 | A parent waits for 3 subchats | Reports whole until its task ends | to write |
| 6 | 1–7 | Real model, long session | Fewer input tokens per request, task still done | manual; `--example replay` measures the bytes |

**Code:** `backend/src/llm/history.rs`, `backend/src/llm/client.rs`, `backend/examples/replay.rs`

**Issue:** [#69](https://github.com/GtechGovind/codez/issues/69)

**Status:** Done for providers other than Anthropic; AC6 (turn it off) and AC3 (subchat reports kept whole until the task ends) left
