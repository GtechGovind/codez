# Story 14: Keep the prompt small with skills

**As a** user, **I want** the system prompt to hold only what every task needs, and the rest to be read when a task
needs it, **so that** each request costs less and I can teach the agent my own ways of working.

**Today (before):** `backend/prompt.md` carried app help, team rules and how-tos in every request, and it said
false things about the app (#48).

A **skill** is a folder `<name>/skill.md` with front matter `description: Use when…`. Built-in skills are
`codez-app`, `design-sample`, `git-commit`, `planning`, `project-search` and `transcript-editing`.

## Acceptance criteria

- **AC1** The system prompt is `backend/prompts/system_prompt.md`, about 720 tokens, and a test keeps it under 800.
- **AC2** The built-in skills are written to `~/.codez/catalog` without overwriting the user's own skills there.
  A project can add skills in `<project>/.codez/catalog/`.
- **AC3** The prompt lists one line per skill (name and description), sorted, so the prompt cache stays valid.
  At most 40 skills and 300 letters per description, so a full catalog cannot fill the prompt.
- **AC4** The agent reads a skill with `cat` when its task matches the description.
- **AC5** The rules for leading subchats are in the description of the `agent` tool, which only a parent has.
- **AC6** The `design-sample` skill tells the agent to show a design first and ask before building. The prompt says
  that the user only sees a picture when it is shown with `![](path)`.
- **AC7** The prompt and every built-in skill start with their aim, and a rule says why it is there, so that the agent
  can use its judgement. No text contradicts another.
- **AC8** The prompt says nothing false about the app: attachments exist, and a message sent while the agent works
  is read at its next step.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Count the tokens of the prompt | Under 800 | `the_system_prompt_stays_small` |
| 2 | 3 | A skill with a description | One line in the list | `a_skill_is_listed_by_its_description` |
| 3 | 2 | Install over a catalog with a user skill | The user skill stays | `install_keeps_the_skills_of_the_user` |
| 4 | 3 | Every built-in skill | Has a description | `every_built_in_skill_has_a_description` |
| 5 | 3 | Front matter over several lines | One line is used | `a_description_is_one_line_of_the_front_matter` |
| 6 | 2, 3 | A project skill and a user skill | Both listed, sorted | to write |
| 7 | 4 | Real model: "commit this" | It reads `git-commit/skill.md` first | manual |
| 8 | 8 | Ask "can I attach a file?" | It says yes, and how | manual ([#48](https://github.com/GtechGovind/codez/issues/48)) |

**Code:** `backend/src/catalog.rs`, `backend/src/agent.rs`, `backend/prompts/system_prompt.md`,
`backend/prompts/catalog/`, `backend/src/tools/team.rs`

**Issue:** [#67](https://github.com/GtechGovind/codez/issues/67) (related: [#48](https://github.com/GtechGovind/codez/issues/48), [#34](https://github.com/GtechGovind/codez/issues/34))

**Status:** Done, in PR #83; manual TCs left
