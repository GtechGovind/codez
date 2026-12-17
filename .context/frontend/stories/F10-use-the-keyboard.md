# Story F10: Do anything from the keyboard

**As a** user, **I want** Ctrl K to reach every session and action, **so that** I never have to hunt for a button.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Ctrl K", "Keyboard shortcuts"

![Ctrl K](../design/12-Palette.png)
![Keyboard shortcuts](../design/17-SettingsMore.png)

**GPUI:** GPUI actions and `KeyBinding`s; the palette is a modal layer with an input and a list.

## Acceptance criteria

- **AC1** Ctrl K opens the palette; Esc closes it; arrows move; Enter runs.
- **AC2** It lists actions with their shortcuts: New session, Switch model, Open folder, Output pane, Edit transcript, Settings.
- **AC3** Typing a folder path offers to start a session there.
- **AC4** All shortcuts in the shortcuts list work from anywhere in the app.
- **AC5** From two letters on it also finds sessions: first by title, then by their messages with the words around the match. Enter opens the session.
- **AC6** Page Up, Page Down, Home and End scroll the chat, also from the message box, unless its text has several lines.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Ctrl K, Down, Enter | Second item runs | `palette_runs_the_selected_action` |
| 2 | 2 | Open the palette | Six actions with shortcuts | `palette_lists_actions` |
| 3 | 3 | Type F:\Work\api | Offer to start there | manual |
| 4 | 4 | Press each shortcut | Each action runs | manual |
| 5 | 5 | Type "retr" | Sessions with it in the title, then in a message, each once | `palette_finds_sessions` |
| 6 | 6 | Press the keys in an empty box, then with two lines | The chat scrolls, then it does not | `the_keys_scroll_from_the_composer` |

**Code:** `frontend/src/features/palette/`, `frontend/src/actions.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 and TC2 pass on the state. TC3 and TC4 are manual and left
for Govind.

**Result (17 Dec 2026, macOS):** ⌘ takes the place of Ctrl. TC1 and TC2 pass on the state. Checked in the
window for TC4: ⌘ with K, N, M, J, B, comma and Down. The other shortcuts and TC3 are left. TC5 passes on
the state. If the search fails, only the titles are used.
