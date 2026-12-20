# Story 2: Talk to any AI

**As a** user, **I want** to choose any AI provider by its model name, **so that** I am not tied to one
company.

## Acceptance criteria

- **AC1** The model name selects the provider, for example `claude-opus-5-5` or `gpt-6-sol`.
- **AC2** I can add my own providers, such as a gateway or a local server, if they speak OpenAI's chat format. Their
  models are named `custom.<name>::<model>`.
- **AC3** The reply appears while it is being written.
- **AC4** Commands the AI asks for are understood, whichever provider it is.
- **AC5** Short problems (network, rate limit, server error) are retried. A wrong key is not, and neither is a
  provider that gives no more requests today.
- **AC13** If the AI gives no sign for 30 seconds, I hear it. After 2 minutes for a free model, or 10 for others, the
  request is sent again. Others get more time, because they can think silently and a second request costs money.
- **AC12** If my credit is too small for the longest reply, Codez asks for one that fits. If nothing useful fits, it
  says that the credit is too small.
- **AC6** I see tokens. I see a cost only if the provider reports it with its reply, never an estimate.
- **AC7** A model that does not exist gives a clear message. Another 404, such as a wrong endpoint, does not.
- **AC8** An ending such as `-high` sets how much the AI thinks, and is not part of the model's name.
- **AC10** Codez loads the models of a provider from the provider, without those that cannot use tools where it
  says so, and keeps the list for the next start.
- **AC11** Codez asks OpenRouter and DeepSeek what is left to use.
- **AC9** I hear that the AI is writing a command, and how long it is so far.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 2, 3, 4 | Anthropic format: reply with text and a command | Text streams, command and tokens are read | `reads_an_anthropic_reply` |
| 2 | 1, 2, 3, 4 | OpenAI format: the same | The same result | `reads_an_openai_reply` |
| 3 | 4 | Send a transcript that has a command and its output | Anthropic gets them, and its own reasoning, back | `sends_the_whole_transcript_back` |
| 4 | 5 | Server answers 529, then works | One retry, then the reply | `retries_when_the_server_is_busy` |
| 14 | 12 | Server says what the credit pays for | The next request asks for a little less; with almost no credit, an error | `asks_for_a_reply_that_the_credit_pays_for`, `a_credit_that_is_too_small_is_an_error` |
| 5 | 5 | Server answers 401 | Error at once, one request only | `does_not_retry_a_wrong_key` |
| 15 | 5 | No more requests today | Error at once, one request only | `does_not_retry_when_the_requests_of_the_day_are_used_up` |
| 16 | 13 | The AI stays silent, or is only slow | Asked again, or the slow answer is used | `asks_again_when_the_ai_stays_silent`, `a_slow_answer_is_used` |
| 6 | 6 | A reply with and without a reported cost | That cost, or none | see `tests/llm.rs` |
| 13 | 2, 10, 11 | Lists, custom providers and balances | Right models, names and amounts | see `tests/backend.rs`, `src/llm/models.rs` |
| 7 | all | `cargo run --example chat` with a real key | A real answer | manual |
| 8 | 7 | Each provider's answer for an unknown model | One clear message | `an_unknown_model_is_explained` |
| 9 | 7 | A 404 that names no model | The provider's own message | `another_404_keeps_its_own_message` |
| 10 | 8 | Each listed model with each ending | Plain name and the level are sent | `the_ending_of_a_model_name_sets_the_effort` |
| 11 | 8 | Change only the level | The AI keeps its earlier reasoning | `reasoning_is_kept_when_only_the_effort_changes` |
| 12 | 9 | Reply with a command | Its length is reported | `reads_an_anthropic_reply` |

## Levels of thinking

| Provider | Endings that work |
|---|---|
| Anthropic | `-low`, `-medium`, `-high`, `-xhigh`, `-max` |
| OpenAI (GPT-6 and later) | `-low`, `-medium`, `-high`, `-xhigh`, `-max` |
| Gemini 4 | `-low`, `-medium`, `-high`. genai 0.7.7 sends `-xhigh` and `-max` as high |
| Ollama | none: the ending would be sent as part of the name |

**Code:** `backend/src/llm/`

**Status:** Done

**Checked (17 Dec 2026):** all automatic test cases pass on macOS and Windows 11. Govind did TC7.
