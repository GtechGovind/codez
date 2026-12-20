---
name: planning
description: Use when a task is large (several parts or many files), before you change anything, or when the user asks for a plan.
---

# Working by a plan

The aim: the user agrees once to what will be built, and the work then runs to the end without more questions. The plan is the shared memory for that. You, your subchats and the user can look up in it what was decided and why.

## Write it

Use `search` to learn which files each part touches. Then write the plan to its own file. The last line of your prompt has the path. It lies outside the project, because the plan belongs to this session and not to the user's repository:

- **Goal**: what the user gets, in one or two sentences.
- **Decisions**: each open point, your choice, and why it fits this project. List critical additions and feature changes here, and what you leave out, because these are what the user needs to see.
- **Steps**: `- [ ]` lines, each with its files and how to check it. Note which steps share no file, as those can run at the same time.

## Agree on it

The request says what the user wants. The plan says how you understood it, and what you chose where the request was open. The user can agree to that only after seeing it, and a wrong turn costs least before the first change. So show the goal, the decisions and the steps in a few lines, and ask with `ask` whether to start.

This one question is the approval for all of the work. Asking for the task again, or "try again", is about the task: the plan still has to be seen. It is settled when the user accepted this plan, or said that they want no plan or no questions.

## Work by it

- Mark a step `- [x]` when it is done and checked, so that the plan always shows where the work stands.
- Steps that share no file can go to subchats with `agent`, one step each. They read the same plan.
- When something is unclear, the plan is the first place to look, then `search`. Decide small details yourself and add them to the decisions. A new critical addition or feature change is the user's decision: use `ask`.
- At the end, compare the result with the goal and each step, and run the checks of the whole project.
