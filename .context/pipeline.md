# The team pipeline

How Codez works on a request: it plans, the user approves, and agents build with no surprises. The full rules
are "Pipeline v16" below, kept as approved. What is built so far is in "Phase 1".

## Phase 1: what is built

| Piece | Where | What it does |
|---|---|---|
| Types | `backend/src/domain/plan.rs` | `Plan`, `PlanTask`, `TaskStatus` (the state machine), `Decision`, `Question`, `OpenQuestion`, `PlanInput` |
| Events | `domain/event.rs` | `PlanUpdated`, `QuestionAsked`, `QuestionAnswered` (a subchat's come inside `Subchat`) |
| `plan` tool | `backend/src/tools/plan.rs` | `submit` waits for the user's Approve or change request; `tiny`, `task`, `decide`, `finish`, `show`. Kept in `<session>/plan.json`. Top-level sessions only. |
| `ask` tool | `backend/src/tools/ask.rs` | Waits for the answer. Top level: the user answers on the question card. Subchat: the lead answers with `agent answer`, or asks the user itself. A safe question with a suggested answer takes it after 30 minutes; a risky one waits. |
| Questions hub | `backend/src/questions.rs` | The open questions of all sessions; `wait` of the lead wakes on a subchat's question. |
| Plan first | `tools/mod.rs` | With `Settings::plan_first` (default on), a command that writes is refused until the plan allows changes. Subchats follow their parent's plan. |
| Backend API | `backend.rs` | `plan`, `approve_plan`, `answer_question`, `open_questions` |
| Cards | `frontend/src/features/session/` | Question card and plan card in the chat, drawn from the `ask` and `plan` calls |
| Progress tab | `frontend/src/features/output/progress.rs` | Plan tasks, open questions, subchats |
| Settings | `frontend/src/features/settings/agent.rs` | "Plan before changing files" switch for `plan_first` |
| Plan fix marks | `session/pipeline.rs`, `plan_card.rs` | A fix lists each task `+` new, `~` changed, `=` the same, `−` removed, against the approved plan |
| Question numbers | `session/pipeline.rs` | `Question N of M` per turn and asker; the newest of several shows `Question N`, as the asker does not say how many follow |
| Composer | `session/composer.rs` | Placeholder "Reply, or pick an answer above…" while a question waits |
| Prompts | `backend/prompts/` | `system_prompt.md`, `subchat_note.md`, `plan_tool.md`, `ask_tool.md`, `agent_tool.md`, skill `team-lead` |

Tool inputs (the app parses the same calls to draw the cards):

- `ask`: `{question, context?, options: [{label, detail?}], multi?, suggested?, risky?, from?}`. Returns `Answer: …`.
- `plan`: `{action: submit, size: normal|big, sees: [..], risks?, not_included?, baseline?, tasks: [{id, title, files, needs, check: new_test|stays_green|you_check}]}`,
  `{action: tiny, reason, files}`, `{action: task, id, status, note?, owner?}`, `{action: decide, text, source: user|plan|code, evidence}`,
  `{action: finish}`, `{action: show}`.
- `agent` gains `{action: answer, id, text}` for a subchat's question.

Phase 2 (not built yet): run branch and worktrees, baseline and checks run by the app, limits, resume, pause and
report cards, accept and undo all.

## Pipeline v16 (approved)

### 0. Key idea: agents never touch your folder
- A run works on its own branch `codez/run-N` in its own git worktree; each task in its own worktree from the
  wave's base. Your folder, your branch, your edits and commits are never changed by a run.
- Before any report or accept: full build + all tests on the final run branch, always (also after rollbacks).
- Accept (one click, every size): target = the branch you started on, shown, you can change it.
  1. If the target moved: merge it into the run branch first (conflicts -> you), then full build + tests again;
     if they fail, the lead makes a fix task and a new report.
  2. Your uncommitted edits are never touched: if they touch the same files, you commit or set them aside
     yourself first; the app waits (same rule for undo all).
  3. Merge with --no-ff: always one merge commit. Never rebase, never force. If the target is not checked out in
     your folder, merge in a temporary worktree.
- Undo all = delete the run branch (before accept), or revert that merge commit (after accept); conflicts -> you.
- Roll back a task = drop its worktree/commit; done tasks that need it and the lead's join edits for it are
  reverted newest first; every task that needs it, directly or through others (any state except dropped), is reverted too and goes to blocked (§7) and its worktree is dropped.

### 1. Start
- Folder must be git for any change (else offer git init; without it: Questions only).
- Run branch starts from your current commit. Uncommitted work: ask to commit it on your branch first (with your OK; the run starts after it) or leave it out.

- Baseline: build + all tests on the start commit (failures run twice: fail twice = broken, else flaky).
  Only NEW failures count anywhere; broken and flaky tests are shown on the plan card and in the report.
  When the target moves (accept step 1), its baseline is taken again the same way.
- If the start commit does not build: you choose: a build-fix run, or cancel. A build-fix run is the only run that
  may start on a broken build (Normal size, plan + your OK); it is done when the build succeeds and no test that
  ran before now fails. After it is accepted, your original run starts from the new commit.
- If a moved target does not build at accept (§0 step 1): the lead makes a fix task on the run branch (done when
  the build succeeds and no test that ran before now fails), then a new report.
- An old test that fails anywhere (task check, join, before report or accept) runs once more; if it passes, it is
  marked flaky, shown in the report, and does not count. New tests follow §5 only; no rerun rule for them.

### 2. Size (app checks the real diff; if it grows, it stops and asks to move up; the edits so far stay on the run branch as a draft shown in the plan, no new
edits until OK; if you say no: drop the draft, or accept it as it is if its checks pass)
| Size | Rule | Done when |
| Question | answer with path:line | - |
| Tiny | 1 file, <10 lines; in a run worktree, then accept; if checks fail, lead tries 2 more times, then asks: drop or move up | builds + old tests pass |
| Normal | plan + your OK; lead builds; 1 reviewer at the end | see 5 |
| Big | plan + your OK; team in waves; 1 reviewer per wave (+ per risky task) | see 5 |

### 3. Plan card (approve in a minute)
1. What you will see change (plain words). 2. Risks / not included. 3. Tasks: files, needs, check type.
Max 3 questions before it, each with a suggested answer. Before OK: no source edits; build/temp folders allowed.
Auto: lead answers questions itself and logs them; never approves the plan; risky steps still ask.

### 4. Build
- Waves: no shared files in a wave. Any todo task (new, redone or unblocked) starts only when every task it needs
  is merged into the run branch, in the first wave where it shares no files with a running task; it starts from
  the current run branch; tiny edits to shared files (mod.rs, Cargo.toml) done by the lead at the join.
- Wave size = 6 helpers minus reviewers. Each task: own worktree; one commit when done, merged into the run branch at the join.
- Before each wave: enough disk? else pause.
- Provider down or disk error: pause, clocks stop, nothing marked failed; retries by itself with growing waits;
  Resume button; you are told.

### 5. Done (per task)
Each check has a type:
- new test: fails before the change, passes after. Fast tests must pass 3 times in a row; a slow test runs once
  and the report marks it "ran once".
- stays green: old tests pass before and after (refactor, docs, config).
- you check: screenshot (UI) or output/path:line; you tick it in the report.
Reviewer must give proof for each check. Checks run in the task's own worktree. One rule for any change to a task (plan fix, redo, drop), in any state: stop it, roll it back if it
was merged (its commit + the lead's join edits), and every task that needs it (chain, any state except dropped) goes to blocked,
then is built and checked again when it unblocks. Tasks the change does not touch stay as they are.

### 6. Questions
SDE asks -> only that task waits -> lead answers from plan, decisions, code (app checks path:line) -> else you.
SDE can dispute an answer -> you. Max 3 per task, then it assumes (lead sees it before review). Risky ones always go to you.
Each question has its own timeout (paused during an outage): safe ones then take the suggested answer (logged) unless it clashes
with another answer or a decision; risky ones wait.

### 7. States
todo -> building -> review -> done. Also: redo, blocked, dropped.
- redo -> todo by itself (a review fail or a change), then it waits for a wave like any todo task (§4).
  After 2 redos: you decide (more tries / drop / plan fix).
- blocked = waits for tasks it needs. -> todo by itself only when every task it needs is done and merged into
  the run branch. If that task is dropped:
  you decide (drop this too / plan fix).
- dropped: final, never brought back by any rule; its code is rolled back; tasks that need it go to blocked.
- A question to you that is still open stays open through any state change.

### 8. Changes and limits
- Plan fix (mistake) never counts toward the freeze, but needs your OK if it changes files or checks.
- New ideas: freeze after 2, then go to "next".
- Limits per task and for the whole run (lead too). A task may raise its limit once inside the run budget;
  at its second limit, and at the run limit, you choose: more / hand over / roll back (timeout: pause, not rollback).
- Lead's join: final reviewer + full build and tests. The lead keeps each task's join edits in their own commit. Join fails or a merge conflicts at the join -> the lead owns it: resolves or makes a fix task, then
  full checks again.
- Format only changed files.

### 9. Resume and end
- Every step (incl. rollbacks) is logged before it runs and again with its commit id when it ends; on reopen a
  half-done git step is aborted and redone from the log, never twice (except a step waiting for you, such as a
  conflict you are fixing: it is left as it is); a revert conflict pauses and goes to you; on reopen unfinished steps finish, building/review tasks
  restart from a fresh worktree, open questions are asked again.
- Report: what changed, each check with proof, choices made, differences from the plan.
  You: accept / fix these points (a plan fix, never frozen; for Tiny it becomes Normal with the draft) / undo all.
