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

**Code:** `backend/src/llm/`

**Result (17 Dec 2026, Windows 11):** all test cases pass. TC7 was checked by Govind.
