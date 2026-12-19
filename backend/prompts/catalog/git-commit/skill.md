---
name: git-commit
description: Use when the user asks to commit, push, make a branch or a pull request, or write a commit message.
---

# Commits and pull requests

1. Look first: `git status`, `git diff --stat`, `git log --oneline -5` (for the style of the messages), and the branch.
2. Commit only what the task changed. Do not add files that hold secrets (`.env`, keys) or build output, and do not commit work of others that you did not make.
3. Run the checks of the project first: format, lint, test. Say if one failed instead of committing around it.
4. Message: one short line in the style of the log, then a blank line and a few lines on why, if it is not clear.
5. Never `push --force`, rewrite history, change git config or skip hooks unless the user asked for exactly that.
6. Push or open a pull request only when the user asked for it. With `gh pr create`, give a title and a short body: what changed, why, how it was checked.
