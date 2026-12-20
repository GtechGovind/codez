The plan of this task: what will change, the tasks, their status and the decisions. The app draws it as a card, and a command that writes is refused until the plan allows changes.

- `submit` `{size: normal|big, sees, risks?, not_included?, baseline?, tasks}` proposes the plan, or a fix of it, and waits for the user: Approve, or a change request. On a change request, fix the plan and `submit` again; files may change only once the latest version is approved.
  - `sees` comes first on the card: what the user will see change, in plain words, not code. At least one line.
  - `risks` and `not_included`: what could go wrong, and what you will not do.
  - `baseline`: what build and tests did before any change, such as "builds · 537 tests pass · 1 flaky".
  - Each task is `{id, title, files, needs, check}`: `id` is T1, T2…; `files` are the only files it may change; `needs` are ids of tasks that must be done first; `check` is how it proves it is done: `new_test` (a new test that fails before and passes after), `stays_green` (old tests pass before and after: a refactor, docs, config) or `you_check` (the user looks: a screenshot, an output, a `path:line`).
- `tiny` `{reason, files}`: one file, under 10 lines, no new behaviour. It counts as approved at once, with no card.
- `task` `{id, status, note?, owner?}` moves a task. `note` says why, such as a reviewer's finding; `owner` is the subchat that works on it. Allowed moves:
  - todo → building → review → done.
  - building, review or done → redo, when a check or the review fails or the task changes. redo → todo, to wait for a wave again. After 2 redos, ask the user: more tries, drop, or a plan fix.
  - any → blocked when a task it needs is not done; blocked → todo only when every task it needs is done.
  - A task goes to building only when every task in its `needs` is done.
  - any → dropped. Dropped is final: nothing brings it back.
- `decide` `{text, source: user|plan|code, evidence}` records a decision, so every agent reads the same one. `evidence` is the user's answer, the plan's words, or a `path:line`.
- `finish` after your report: files may no longer change.
- `show` returns the plan as it is now.
