# Story 13: Send while it works

**As a** user, **I want** to send another message while the agent is still working, **so that** I can add
something I forgot or correct its course without stopping it and losing the work in progress.

**Today:** while a task runs, Enter keeps my text in the box and says "You can send this when the task is done.
Esc stops it." `Backend::send` refuses with "this session is already working on a task". So I must wait, or stop
the task and start again.

## Acceptance criteria

- **AC1** While a task runs, Enter sends my message: it shows in the chat at once, marked "Waiting", and the box
  is empty again. I can send several; they keep their order.
- **AC2** At the next step of the task, the waiting messages are added to the transcript in order and the AI
  reads them before it goes on. A step is never cut: a running command or a reply being written ends first.
  Then the mark goes away.
- **AC3** If the task ends with Done before that step, the waiting messages start the next task at once.
- **AC4** If I stop the task, or it fails, waiting messages are not sent. They go back into the box, so I decide.
- **AC5** Until it is read, a waiting message has × to take it back, and a click puts it back into the box to
  change it.
- **AC6** Pictures and chips (stories 11, 12) can wait too.
- **AC7** The line below the box says "Enter adds it to the task. Esc stops." while a task runs.
- **AC8** Only the session I write in is changed. A subchat (story 9) does not get my message; the parent can
  pass it on.
- **AC9** The backend takes a message for a working session instead of refusing it, and sends an event when the
  AI has read it, so the app can take away the mark.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Send two messages while a fake task runs | Both show as Waiting, in order, the box is empty | `messages_wait_while_a_task_runs` |
| 2 | 2 | Send while a command runs | The command ends, then the AI's next request has my message | `a_waiting_message_is_read_at_the_next_step` |
| 3 | 2, 9 | The same, and watch the events | The read event comes once, the mark goes away | `the_app_learns_when_a_message_was_read` |
| 4 | 3 | Send just as the task ends with Done | A new task starts with my message | `a_message_after_the_last_step_starts_a_task` |
| 5 | 4 | Send, then press Esc | My text is back in the box, nothing was sent | `stopping_gives_waiting_messages_back` |
| 6 | 5 | Send, then click × | It is gone and never reaches the AI | `a_waiting_message_can_be_taken_back` |
| 7 | 8 | Send to the parent while a subchat runs | Only the parent's transcript has it | `a_subchat_does_not_get_my_message` |
| 8 | 1–4 | Real model: ask for a change, then "also add a test" while it runs | It does both without stopping | manual |

**Code:** `backend/src/backend.rs`, `backend/src/agent.rs`, `backend/src/domain/event.rs`,
`frontend/src/features/session/composer.rs`, `frontend/src/features/session/state.rs`

**Issue:** [#20](https://github.com/GtechGovind/codez/issues/20)

**Status:** To do
