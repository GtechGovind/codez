# Story 11: Show it a picture

**As a** user, **I want** to paste or drop a picture into my message, **so that** the agent can see a screenshot
of a bug, a design to build or an error dialog without me describing it in words.

**Today:** the message box takes text only. Pasting a screenshot does nothing, and a dropped file is ignored.
`Message::User` holds only `text`, and `AiClient` sends only text parts, although `genai` can send pictures
(`ContentPart::Binary`).

## Acceptance criteria

- **AC1** ⌘ V or Ctrl V in the message box adds a picture from the clipboard: a screenshot, a picture copied in
  a browser, or a copied picture file. Text on the clipboard still pastes as text.
- **AC2** Dropping picture files on the chat or on Home adds them. While I drag, the chat shows a frame that says
  "Drop to add".
- **AC3** PNG, JPEG, GIF and WebP work. A picture larger than 2000 px on its longest side is made smaller before
  it is sent. Another kind of file, or a broken one, is not added and a short line says why.
- **AC4** Up to 10 pictures fit in one message. The 11th is refused with a short line.
- **AC5** Each picture shows as a small tile above the text, with × to take it out. A click shows it large, and
  Esc closes it.
- **AC6** Enter sends the text and the pictures together. A message with only pictures can be sent.
- **AC7** My message in the chat shows its pictures, never wider than the chat. They are still there after a
  restart.
- **AC8** Pictures are saved as files in the session's folder. The transcript names the file, so
  `transcript.json` stays small and readable, and an old transcript without pictures still loads.
- **AC9** Pictures I have not sent stay with their session, like the text (F4 AC6).
- **AC10** If the model of the session cannot see pictures, the box says so before I send and Enter is held,
  with a link to pick another model. For a model we cannot know about (Ollama), the provider's answer is shown
  in plain words (F13).
- **AC11** Pictures count in the context meter and the cost of the turn (F7).

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Paste a PNG from the clipboard, then plain text | One tile, then the text in the box | `pasting_a_picture_adds_a_tile` |
| 2 | 2 | Drop two JPEGs on the chat | Two tiles, the frame shows during the drag | manual |
| 3 | 3 | Add a 4000 × 3000 picture | It is sent at 2000 × 1500 | `a_large_picture_is_made_smaller` |
| 4 | 3 | Drop a `.zip` and a broken `.png` | Not added, a line for each | `only_pictures_are_added` |
| 5 | 4 | Add 11 pictures | The 11th is refused | `at_most_ten_pictures` |
| 6 | 5 | Click × on a tile | It is gone, the text stays | `a_tile_can_be_taken_out` |
| 7 | 6 | Send a message with only a picture, fake AI | The AI gets one picture part and no text | `a_picture_reaches_the_ai` |
| 8 | 7, 8 | Send a picture, restart, open the session | The picture shows; the transcript names its file | `a_picture_stays_after_a_restart` |
| 9 | 8 | Load a transcript from before this story | It loads | `an_old_transcript_still_loads` |
| 10 | 9 | Add a picture in one session, switch away and back | The tile is still there | `each_session_keeps_its_pictures` |
| 11 | 10 | Pick a text-only model with a picture in the box | The line shows, Enter does nothing | `a_model_that_cannot_see_holds_the_message` |
| 12 | 1–7 | Real model: paste a screenshot of an error and ask what it says | It reads the error | manual |

**Code:** `backend/src/domain/message.rs`, `backend/src/llm/client.rs`, `backend/src/backend.rs`,
`frontend/src/models.rs`, `frontend/src/features/session/composer.rs`, `frontend/src/features/session/message.rs`

**Issue:** [#18](https://github.com/GtechGovind/codez/issues/18)

**Status:** To do
