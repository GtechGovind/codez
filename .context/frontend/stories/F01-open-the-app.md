# Story F1: Open the app

**As a** user, **I want** Codez to open in a calm, fast window that follows my light or dark setting, **so that** it feels like a native Windows app from the first second.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Design system", "Home", "Dark mode"

![Design system](../design/02-DesignSystem.png)
![Home](../design/07-Main.png)
![Dark mode](../design/11-AgentDark.png)

**GPUI:** App shell with `gpui` and GPUI Kit (the GPUI version GPUI Kit pins). One `Theme` global holds the design tokens. Inter and JetBrains Mono are embedded.

## Acceptance criteria

- **AC1** The window opens in under a second, with the sidebar on the left and the white sheet on the right.
- **AC2** Colours, type, radii and spacing come from one theme, matching the design system board.
- **AC3** Light, dark and system themes work. System follows Windows and changes live.
- **AC4** Below 900 px wide the sidebar folds away and a menu button brings it back.
- **AC5** The window remembers its size and position.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Start the app | Window shows the shell in under 1 s | manual (timed) |
| 2 | 2 | Render every theme token on a test view | Values equal the design system | `theme_matches_the_design_tokens` |
| 3 | 3 | Switch Windows from light to dark while the app is open | The app follows without a restart | manual |
| 4 | 4 | Resize to 880 px | Sidebar folds, menu button shows | `narrow_window_folds_the_sidebar` |
| 5 | 5 | Close and reopen | Same size and position | manual |

**Code:** `frontend/src/main.rs`, `frontend/src/theme/`, `frontend/src/workspace.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC2 and TC4 pass. TC1, TC3 and TC5 are manual and left for
Govind. The shell runs: GPUI Kit's title bar (27 px) sits above the sheet, because Windows needs its
three buttons.

**Result (17 Dec 2026, macOS):** TC2, TC4 and TC5 pass. TC1 is not timed and TC3 is not checked. The
app also quits with ⌘ Q, from its menu.
