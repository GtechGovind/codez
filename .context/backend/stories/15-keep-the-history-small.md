# Story 15: Keep the history small

**As a** user, **I want** old command outputs and subchat reports to take little room in what is sent to the AI,
**so that** long sessions stay cheap and the context does not fill up.

**Today:** every output and every subchat report stays in the transcript at full size and is sent again with
every request. This costs 10 to 30 times more than the system prompt (story 14).

## Acceptance criteria

- **AC1** Outputs of tool calls older than the last few steps are sent shortened: the first and last lines and a
  note "[codez] shortened, full output: <ref>". The full output stays on disk.
- **AC2** The agent can read a shortened output whole again (with `process` or `cat` of the outputs folder).
- **AC3** A subchat's final report is kept whole until the parent's task ends, then shortened the same way.
- **AC4** The transcript on disk and the chat in the app keep everything; only what is sent is shortened.
- **AC5** Shortening is stable: the same history gives the same request, so the prompt cache keeps working.
  What was shortened once is never sent whole again unless the agent asks.
- **AC6** Settings or the transcript editor (story 5) can turn it off for a session.
- **AC7** The context meter (F7) shows the size that is really sent.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | A task with 20 commands of 50 KB each | Old outputs sent shortened, the last ones whole | to write |
| 2 | 2 | The agent reads a shortened output | It gets all of it | to write |
| 3 | 4 | Open the transcript after the task | Every output whole | to write |
| 4 | 5 | Build the request twice | Same bytes | to write |
| 5 | 3 | A parent waits for 3 subchats | Reports whole until its task ends | to write |
| 6 | 1–7 | Real model, long session | Fewer input tokens per request, task still done | manual |

**Code (planned):** `backend/src/agent.rs`, `backend/src/llm/client.rs`, `backend/src/tools/output.rs`,
`backend/src/session/transcript.rs`

**Issue:** [#69](https://github.com/GtechGovind/codez/issues/69)

**Status:** Not started
