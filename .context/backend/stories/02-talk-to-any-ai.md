# Story 2: Talk to any AI

**As a** user, **I want** to choose any AI provider by its model name, **so that** I am not tied to one
company.

## Acceptance criteria

- **AC1** The model name selects the provider, for example `claude-opus-5-5` or `gpt-6-sol`.
- **AC2** I can use my own endpoint, such as a gateway or a local server.
- **AC3** The reply appears while it is being written.
- **AC4** Commands the AI asks for are understood, whichever provider it is.
- **AC5** Short problems (network, rate limit, server error) are retried. A wrong key is not.
- **AC6** I see tokens and cost. If the price is not known, I see tokens only, never a wrong cost.
- **AC7** A model that does not exist gives a clear message. Another 404, such as a wrong endpoint, does not.
- **AC8** An ending such as `-high` sets how much the AI thinks, and is not part of the model's name.
- **AC9** I hear that the AI is writing a command, and how long it is so far.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2, 3, 4 | Claude format: reply with text and a command | Text streams, command and tokens are read | `reads_a_claude_reply` |
| 2 | 1, 2, 3, 4 | OpenAI format: the same | The same result | `reads_an_openai_reply` |
| 3 | 4 | Send a transcript that has a command and its output | Claude gets them, and its own reasoning, back | `sends_the_whole_transcript_back` |
| 4 | 5 | Server answers 529, then works | One retry, then the reply | `retries_when_the_server_is_busy` |
| 5 | 5 | Server answers 401 | Error at once, one request only | `does_not_retry_a_wrong_key` |
| 6 | 6 | Price known, unknown and long-context models | Right cost, or none | tests in `pricing.rs` |
| 7 | all | `cargo run --example chat` with a real key | A real answer, with its cost | manual |
| 8 | 7 | Each provider's answer for an unknown model | One clear message | `an_unknown_model_is_explained` |
| 9 | 7 | A 404 that names no model | The provider's own message | `another_404_keeps_its_own_message` |
| 10 | 8 | Each listed model with each ending | Plain name and the level are sent | `the_ending_of_a_model_name_sets_the_effort` |
| 11 | 8 | Change only the level | The AI keeps its earlier reasoning | `reasoning_is_kept_when_only_the_effort_changes` |
| 12 | 9 | Reply with a command | Its length is reported | `reads_a_claude_reply` |

## Levels of thinking

| Provider | Endings that work |
|---|---|
| Anthropic | `-low`, `-medium`, `-high`, `-xhigh`, `-max` |
| OpenAI (GPT-6 and later) | `-low`, `-medium`, `-high`, `-xhigh`, `-max` |
| Gemini 4 | `-low`, `-medium`, `-high`. genai 0.7.7 sends `-xhigh` and `-max` as high |
| Ollama | none: the ending would be sent as part of the name |

**Code:** `backend/src/llm/`

**Result (17 Dec 2026, Windows 11):** all test cases pass. TC7 was checked by Govind.

**Result (17 Dec 2026, macOS):** all automatic test cases pass.
