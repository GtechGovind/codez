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
- **AC3** PNG, JPEG, GIF and WebP work, and on a Mac also HEIC, TIFF and BMP, which are sent as JPEG. A photo of a
  phone is sent the right way up. A picture larger than 2000 px on its longest side is made smaller before
  it is sent. Another kind of file, or a broken one, is not added and a short line says why.
- **AC4** Up to 10 pictures fit in one message. The 11th is refused with a short line.
- **AC5** Each picture shows as a small tile above the text, with × to take it out. A click shows it large, and
  Esc closes it (it does not stop the task).
- **AC6** Enter sends the text and the pictures together. A message with only pictures can be sent.
- **AC7** My message in the chat shows its pictures whole, at most 200 points on the long side, with rounded
  corners. A very tall or wide one stays in its frame. A click opens one large. They are still there after a restart.
- **AC8** Pictures are saved as files in the session's folder. The transcript names the file, so
  `transcript.json` stays small and readable, and an old transcript without pictures still loads.
- **AC9** Pictures I have not sent stay with their session, like the text (F4 AC6).
- **AC10** With a model that cannot see pictures, a red line under them says so and to switch the model. If it is not
  known (such as a local model), the line says it may not see them; if it cannot, its answer says so in plain words
  (F13).
- **AC11** Pictures count in the context meter and the cost of the turn (F7).

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1, 6, 7 | Paste a PNG from the clipboard, then plain text, then Enter | One tile, the text in the box, then both in the chat | `pasting_a_picture_adds_a_tile` |
| 2 | 2 | Drop two JPEGs on the chat | Two tiles, the frame shows during the drag | manual |
| 3 | 3 | Add a 4000 × 3000 picture | It is sent at 2000 × 1500 | `a_large_picture_is_made_smaller` |
| 4 | 3 | Drop a `.zip` and a broken `.png` | Not added, a line for each | `only_pictures_are_added` |
| 5 | 4 | Add 11 pictures, in the box and to the backend | The 11th is refused | `at_most_ten_pictures` (both) |
| 6 | 5 | Backspace at the start of the text, and × on a tile | The picture is gone, the text stays | `backspace_at_the_start_takes_out_the_last_one`, manual for × |
| 7, 8 | 6, 7, 8 | Send only a picture to a fake AI, open the session again | One picture part and no text; the transcript names its file, which is there | `a_picture_reaches_the_ai_and_stays` |
| 9 | 8 | Load a transcript from before this story | It loads | `an_old_transcript_still_loads` |
| 10 | 9 | Add a picture in one session, switch away and back | The tile is still there | `each_session_keeps_its_pictures` |
| 11 | 10 | Send a picture to a local model that cannot see | The provider's answer, the message back in the box | manual |
| 11a | 3 | Add a TIFF on a Mac | It is sent as JPEG | `a_picture_that_providers_do_not_take_becomes_a_jpeg` |
| 11b | 10 | Read the models of OpenRouter | Each says if it sees pictures | `openrouter_says_which_models_see_pictures` |
| 11c | 3 | Add a photo taken upright | It is turned the right way up | `a_photo_is_turned_the_right_way_up` |
| 11d | 7 | Send a picture of 100 × 3000 | It does not cover the chat | `a_tall_picture_stays_in_its_frame` |
| 12 | 1–7 | Real model: paste a screenshot of an error and ask what it says | It reads the error | manual |

**Code:** `backend/src/attachments.rs`, `backend/src/domain/message.rs`, `backend/src/llm/client.rs`,
`frontend/src/features/session/attachments.rs`, `frontend/src/features/session/attach_box.rs`,
`frontend/src/features/session/tiles.rs`

**Tests:** `backend/src/attachments.rs`, `backend/tests/attachments.rs`, `frontend/tests/attachments.rs`

**Issue:** [#18](https://github.com/GtechGovind/codez/issues/18)

**Status:** Done, manual TCs left
