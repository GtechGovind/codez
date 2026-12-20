# Story 9: Run agents in parallel

**As a** user, **I want** the agent to split a big task over a few helper agents that work at the same time,
**so that** the task is done sooner, and I can watch each helper in the same project.

A helper is a **subchat**: a normal session of the same folder, with a parent. The parent agent manages its
subchats with one tool, `agent`. There are no locks: the prompt asks the agents to keep apart.

## Acceptance criteria

- **AC1** `agent` with `start` makes a subchat in the parent's folder, with the parent's model and the given
  name as its title, sends it the given prompt, and returns its id at once.
- **AC2** At most 6 subchats of a session work at the same time. One more is refused with a message that says
  to wait for one first.
- **AC3** `wait` returns when the named subchats (all of them if none is named) have ended, or after its time
  limit, with the final answer of each, or how it ended.
- **AC4** `message` sends a follow-up to a subchat that is not working. `list` shows each subchat of the
  session with its status and cost. `stop` stops one.
- **AC5** A subchat has bash, search, remember and process, but not `agent` or `ask`. Only the parent manages subchats
  and asks the user. A subchat reads the plan of its parent ([story 16](16-work-by-a-plan.md)).
- **AC6** The parent's prompt says to give each file to one agent only, so that no two agents write the same
  file or make changes that conflict. A subchat's prompt says to change only the files its task names, and to
  report to the parent agent.
- **AC7** Stopping the parent stops its subchats. When the parent's task ends, subchats still working stop.
- **AC8** The app gets the events of each subchat, and shows the subchats under their parent. Deleting the
  parent deletes its subchats.
- **AC9** A subchat is still a session: the user can open it, read it, stop it and write to it.

## Limits

- Two agents can still change the same file if the parent ignores the prompt. Nothing checks it.
- Each subchat pays for its own context. Its cost is its own, so the usage page counts it once.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 3, 8 | Parent starts a subchat, waits, then answers | Subchat in the same folder with the parent set; its answer is in `wait`; its events reach the app | `a_subchat_works_and_reports_back` |
| 2 | 2 | Start 7 subchats that run a slow command | The 7th is refused | `at_most_six_subchats_work_at_once` |
| 3 | 5, 6 | Look at the requests of the parent and of a subchat | Parent has `agent` and the file rule; subchat has no `agent` and the helper rule | `only_the_parent_manages` |
| 4 | 7 | Stop the parent while its subchat runs a slow command | Both end as stopped | `stopping_the_parent_stops_its_subchats` |
| 5 | 4 | `message` a finished subchat, `list`, a wrong id | It works again; list shows it; the wrong id is refused | `the_parent_can_message_and_list_subchats` |
| 6 | 8 | Delete the parent | Its subchats are gone too | `deleting_the_parent_deletes_its_subchats` |
| 7 | 8 | Sessions with subchats | Each subchat follows its parent in the sidebar | `subchats_follow_their_parent` (frontend) |

**Code:** `backend/src/tools/team.rs`, `backend/src/backend.rs`, `backend/prompts/system_prompt.md`

**Status:** Done
