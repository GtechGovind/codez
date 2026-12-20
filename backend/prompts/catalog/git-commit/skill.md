---
name: git-commit
description: Use when the user asks to commit, push, make a branch or a pull request, or write a commit message.
---

# Commits and pull requests

The aim: a history that others can read and trust, with nothing in it that the user did not expect.

1. Look at the branch, `git status`, `git diff --stat`, and `git log --oneline -5` for the style of the messages.
2. Run the project's checks (format, lint, test), so that the commit works. If one fails, tell the user.
3. Commit what belongs to the task. Secrets (`.env`, keys), build output and changes that someone else made stay out.
4. Write one short line, and a few lines on why when the change does not explain itself.
5. A push or a pull request is visible to others, so it needs the user's request. Its text says what changed, why, and how it was checked.
6. A force-push, rewritten history, changed git config or skipped hooks can destroy work or hide problems. They need the user's request for exactly that.
