# Story F17: See subchats under their chat

**As a** user, **I want** the helpers a chat started to sit under that chat, **so that** I see at once which
work belongs together and which chat is open.

**Design:** `.build/sidebar-sample.svg`

**GPUI:** the elbow is a rounded border corner drawn next to the row; the ring is a border in the dot's colour.

**Backend:** a subchat is a session with a `parent` (story 9). Deleting a chat deletes its subchats.

## Acceptance criteria

- **AC1** A subchat branches off its parent's line with a rounded elbow, indented, with a smaller dot.
- **AC2** The open chat has a ring in its own dot's colour (green ring for a green dot), never a blue ring
  around another colour.
- **AC3** Folding a folder hides all its chats, the open one too. The ring then moves to the folder tile.
  Opening a chat of a folded folder unfolds it.
- **AC4** The folder count and "Show all N" count chats only, not subchats.
- **AC5** Deleting a chat takes its subchats out of the list at once. Archiving a chat takes its subchats along,
  so none shows as a top-level chat.
- **AC6** Renaming a subchat (F2) keeps its dot and title where they are.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | A chat with 2 subchats | The subchats follow their parent, indented | `subchats_follow_their_parent` |
| 2 | 4 | 6 chats and 4 subchats, 5 shown | "Show all 6" | to write |
| 3 | 3 | Fold the folder of the open chat | No chat shows, the folder tile has the ring | to write |
| 4 | 3 | Open a chat of a folded folder from ⌘K | The folder unfolds | to write |
| 5 | 5 | Delete a chat with 2 subchats | All three rows go | to write |
| 6 | 5 | Archive a chat with 2 subchats | No subchat shows as a chat | to write ([#52](https://github.com/GtechGovind/codez/issues/52)) |
| 7 | 6 | F2 on a subchat | Nothing jumps | manual ([#61](https://github.com/GtechGovind/codez/issues/61)) |
| 8 | 1, 2 | Compare with `.build/sidebar-sample.svg` in light and dark | Same elbows, dots and rings | manual |

**Code:** `frontend/src/features/sidebar/session_row.rs`, `frontend/src/features/sidebar/folders.rs`,
`frontend/src/features/sidebar/mod.rs`, `frontend/src/app/session_actions.rs`

**Issue:** [#65](https://github.com/GtechGovind/codez/issues/65) (related: [#35](https://github.com/GtechGovind/codez/issues/35), [#52](https://github.com/GtechGovind/codez/issues/52))

**Status:** In progress, in PR #83: archive and delete take subchats along; TC2–6 to write, rename (AC6) to check by hand
