# Story 16: Work by a plan, and ask only what matters

**As a** user, **I want** Codez to plan a large task, ask me once, and then do it, **so that** I am not asked all the
time, and I see at once when it does need me.

## Acceptance criteria

- **AC1** A small task is done at once. For a large one the agent reads the `planning` skill and writes `plan.md` in
  the folder of its session: goal, decisions, and steps with files and checks.
- **AC2** It shows the plan and asks once. After the yes, or if the user said that they want no plan or no questions, it
  works to the end. "Try again" is not a yes to a plan that the user has not seen.
- **AC3** Subchats get one step each, and read the plan of their parent.
- **AC4** When something is unclear, the agent looks in the plan, then uses `search`, then chooses what fits best for
  a small detail. It always asks before a critical addition or feature change that the user has not asked for or
  approved, and when a wrong guess would be costly. A subchat reports its question to its parent.
- **AC5** `ask` needs a question, 2 to 4 choices and a reason. The first choice is the recommended one, the best fit for
  the task, its plan and the project. A wrong call goes back to the agent with what is missing.
- **AC6** A question ends the task. The user's next message is the answer. Only the first question of a reply is asked,
  and none while subchats still work, because the end of the task would stop them.
- **AC7** The chat shows a card with the choices, the recommended one first with its reason, and "Something else…" for
  an own answer. A click sends the choice. An answered question stays without its choices.
- **AC8** The sidebar marks the chat with a blue dot and "Question", also after a restart. A folded folder has a blue dot.

## Limits

- A weak model may write its question as plain text. Then there is no card.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 6 | The AI asks, the user answers | The task ends with the question, the next one goes on | `a_question_ends_the_task_and_the_answer_goes_on` |
| 2 | 5 | `ask` without choices | The AI reads what is missing | `a_question_without_choices_goes_back_to_the_ai` |
| 3 | 3, 4 | A subchat calls `ask` | It has the path of the plan, and no such tool | `a_subchat_knows_the_plan_and_cannot_ask_the_user` |
| 4 | 1 | Duplicate a session that asks | The copy has the plan and the question | `a_copy_has_the_plan_and_the_question` |
| 5 | 5 | Questions with a part missing | Each is refused | `a_question_needs_choices_and_a_reason` |
| 6 | 7, 8 | The AI asks, then the user answers | Status "asks", then working; the question stays | `a_question_waits_for_the_answer` |
| 7 | 8 | Open the session again | It still asks | `a_reopened_session_still_asks` |
| 8 | 7 | Click a choice; click "Something else…" | It is sent; the message box has the focus | `a_choice_is_sent_with_a_click` |
| 10 | 6 | Two questions in one reply | The second goes back to the AI | `only_the_first_question_of_a_reply_is_asked` |
| 11 | 6 | The AI asks while a subchat works | It waits for the subchat first | `a_question_waits_until_the_subchats_have_ended` |
| 12 | 7 | A command runs after the question, or the user stops it | The choices are there | `a_question_can_be_answered_after_a_later_command_and_a_stop` |
| 9 | 1, 2 | Real model: a large task | A plan, one question, then work to the end | manual |

**Code:** `backend/src/tools/ask.rs`, `backend/src/domain/question.rs`, `backend/prompts/`,
`frontend/src/features/session/question.rs`

**Status:** Done; manual TC left
