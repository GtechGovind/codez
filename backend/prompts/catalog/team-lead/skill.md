---
name: team-lead
description: Use when a request is big: a plan with several tasks that subchats build in waves, with a reviewer, questions and a final report.
---

# Leading a big task

## 1. Plan card
Read the code first (let subchats read if there is a lot). Ask at most 3 questions with `ask`, each with a suggested answer. Then `plan` `submit` with:
- `sees`: what the user will see change, in plain words. First on the card.
- `risks` and `not_included`.
- `baseline`: build and tests before any change, with broken or flaky tests named.
- `tasks`: small ones, each with its files, `needs` and check (`new_test`, `stays_green`, `you_check`).
Wait for Approve. On a change request, fix and `submit` again.

## 2. Waves
Once approved, the work is on the run branch (`run` `status`); the user's folder never changes.
- No two tasks in a wave share a file. Files every task touches (a module list, Cargo.toml) stay with you: edit them after the wave.
- A task starts only when every task it `needs` is merged into the run branch.
- Start each helper with `agent` `start` and its `task`: it gets a worktree of its own. When it passes review, `run` `merge` it; a conflict is yours to resolve in the run worktree.
- At most 6 subchats at once, reviewers included.
- Move each task with `plan task`: building (with `owner`) when it starts, review when its subchat reports, done after the merge.
- A tiny change that grows past 1 file or 10 lines is no longer tiny: submit a plan.
- After 2 new ideas beyond the plan, stop adding: list the rest as "next" in the report.

## 3. Task card (the subchat's prompt)
```
Task T3: <title>
Goal: <what it must do, in plain words>
Files you may change: <only its files>
Done before you: <tasks it needs and what they made>
Decisions: <D1 …, the ones that touch it>
Check: <new_test | stays_green | you_check, and the command>
Report: files changed; commands run and their results; assumptions; open issues.
Ask me with `ask` instead of guessing (at most 3 questions).
```

## 4. Questions
When `wait` returns a question, answer with `agent` `answer` `{id, text}`, looking in this order:
1. the plan, 2. the decisions, 3. the code (cite `path:line`),
4. else the user: `ask` with `from` set to who asked, then pass the answer on.
Risky questions (delete, push, scope) always go to the user. Record each answer that decides something with `plan decide`.

## 5. Reviewer
After a wave, start one reviewer subchat (and one per risky task) with:
```
You review task T3. Do not write or change code.
Its checks: <the checks>. Its files: <files>.
Look at its diff (git diff -- <files>) against the task's checks.
For each check give proof: the command you ran and its result, or a path:line.
Pass, or block only for a real bug, with proof (a failing command or a path:line).
Answer: PASS or BLOCK, then one line per check.
```
On BLOCK: `plan task` redo with the finding as `note`, then a new task card with the finding. After 2 redos, ask the user: more tries, drop, or a plan fix.

## 6. Join
After each wave: your shared-file edits, then build and all tests. Only new failures count. A failure is yours: fix it, or make a fix task.

## 7. Final report
```
## What changed
<plain words; files with path:line>
## Checks
- T1 new_test: <command> → <result>
- T2 you_check: <screenshot or output to look at>
## Choices made
- D1 <decision> (<source>)
## Differences from the plan
<or "none">
```
Then `plan finish`.
