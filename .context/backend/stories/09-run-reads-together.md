# Story 9: Run reads together

**As a** user, **I want** the agent to run commands that only read at the same time, **so that** a task
that looks around a lot finishes sooner, without any risk to my files.

## Acceptance criteria

- **AC1** When the AI asks for several tools in one reply, the calls that only read and come one after the
  other run at the same time, at most 4 at once.
- **AC2** Only these count as reading: `search`, `process` without stop, and bash commands made only of known
  programs that read (`ls`, `cat`, `sed -n`, `grep`, `find`, `git status`, `diff`, `log` and a few more), with
  no redirect to a file, no background `&`, no `$(…)` and no option that writes (`sed -i`, `find -delete`,
  `sort -o`). Everything else, also a command Codez does not know, counts as writing.
- **AC3** A call that writes runs alone, after every call before it has ended. Writes never overlap.
- **AC4** The AI gets the outputs in the order of its calls, whatever order they ended in.
- **AC5** Stop ends every call that runs, keeps what each printed, and the calls that did not start get a
  note.
- **AC6** I see each call as its own row with its own status, as before.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2 | Check reading and writing commands | Reads pass, writes and unknown commands do not | tests in `read_only.rs` |
| 2 | 1, 3, 4 | AI asks for two reads, a write, then two reads | Reads start together, the write runs alone, the read after it sees the write, outputs in order | `reads_run_together_and_writes_run_alone_in_order` |
| 3 | 1 | AI asks for six reads | Never more than 4 run | `at_most_four_calls_run_at_once` |
| 4 | 5 | Stop while two reads run, a write comes after | Both stopped with output kept, the write did not run | `a_stop_ends_reads_that_run_together` |
| 5 | 6 | In the app, ask for something that reads several files | Several rows run at once, each ends on its own | manual |

**Code:** `backend/src/tools/read_only.rs`, `backend/src/agent.rs`

**Status:** Done, TC5 left
