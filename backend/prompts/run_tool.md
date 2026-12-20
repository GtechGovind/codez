The run: once the user approves the plan, all work happens on its own branch `codez/run-N`, in its own worktree, and the user's folder is never changed. Your commands then run in that worktree.

- `status`: the run branch, its worktree, what changed, and each task's worktree.
- `worktree` {task}: a separate worktree for a task, from the run branch as it is now. A helper started with `agent start` and `task` gets one by itself and works in it.
- `merge` {task, title}: commits the task's work and merges it into the run branch with a merge commit. Your own uncommitted edits in the run worktree are committed first, apart. A task you built yourself in the run worktree is committed there. On a conflict, the files wait in the run worktree for you.

You decide when to give a task its own worktree, and when to merge it. Tasks that share files are easier in turn than at once.
