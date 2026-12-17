# Story F1: Open the app

**As a** user, **I want** Codez to open in a calm, fast window that follows my light or dark setting, **so that** it feels like a native app from the first second.

**Design:** [home](../design/home.png), [running dark](../design/running-dark.png)

**GPUI:** App shell with `gpui` and GPUI Kit (the GPUI version GPUI Kit pins). One `Theme` global holds the design tokens. Schibsted Grotesk and JetBrains Mono are embedded.

## Acceptance criteria

- **AC1** The window opens in under a second, with the sidebar on the left and the white sheet on the right.
- **AC2** Colours, type, radii and spacing come from one theme, matching the design system board.
- **AC3** Light, dark and system themes work. System follows the operating system and changes live.
- **AC4** Below 900 px wide the sidebar folds away and a menu button brings it back.
- **AC5** The window remembers its size and position.
- **AC6** When it starts, the window is in front of the other apps and takes the keyboard.
- **AC7** On a Mac there is no title bar: the sheet and the output pane go up to the same small gap as at
  the other edges. The window buttons lie above the sidebar, or beside the header of the page, and cover
  nothing. In full screen their room is gone. Windows and Linux keep a title bar.
- **AC8** On a Mac an empty part of the top, header included, moves the window, and a double click there
  zooms it. A button there only does its own work.
- **AC9** On a Mac, `scripts/mac-app.sh` builds `Codez.app` with the Codez icon. Started from the Finder, its
  commands find the same programs as in a terminal.
- **AC10** On a Mac there are the menus Codez (About, Settings, Hide, Quit), Edit and Window.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Start the app | Window shows the shell in under 1 s | manual (timed) |
| 2 | 2 | Render every theme token on a test view | Values equal the design system | `theme_matches_the_design_tokens` |
| 3 | 3 | Switch the system from light to dark while the app is open | The app follows without a restart | manual |
| 4 | 4 | Resize to 880 px | Sidebar folds, menu button shows | `narrow_window_folds_the_sidebar` |
| 5 | 5 | Close and reopen | Same size and position | manual |
| 6 | 6 | Start from a terminal, and from the Finder | The window is in front and typing goes into it | manual |
| 7 | 7 | Compute the top for Windows, a Mac, and a Mac in full screen | Gaps as described | `pages_go_to_the_top_and_leave_room_for_the_window_buttons` |
| 8 | 7 | Fold the sidebar | The header starts after the menu button | `header_makes_room_only_while_the_sidebar_is_folded` |
| 9 | 7 | Enter and leave full screen | The sidebar moves up and back, the buttons stand right | manual |
| 10 | 8 | Drag the empty top | The window moves | `drag_of_the_empty_top_moves_the_window` |
| 11 | 8 | Press a button, or a text field, in the top and move a little | The window stays | `press_on_the_menu_button_does_not_move_the_window`, `press_in_a_text_field_does_not_move_the_window` |
| 12 | 8 | Double-click the empty top, and a button | Only the first one zooms | manual |
| 13 | 9 | Read the `PATH` of a login shell that greets, is slow, or is missing | The `PATH`, or no change | `frontend/tests/login_path.rs` |
| 14 | 9 | Run the script, open the app, ask for `which cargo` | Icon in the Dock, the path of `cargo` | manual |
| 15 | 10 | Choose About | Name and version | `about_in_the_menu_shows_the_version` |
| 16 | 10 | Try every other menu item | It does what it says | manual |

**Code:** `frontend/src/main.rs`, `frontend/src/theme/`, `frontend/src/workspace.rs`, `frontend/src/title_bar.rs`,
`frontend/src/platform/`, `scripts/`

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass on macOS, and TC5 by hand. TC1, TC3, TC6, TC9, TC12, TC14 and
TC16 are left for Govind. ⌘ M switches the model, so Minimise has no shortcut in the Window menu.
