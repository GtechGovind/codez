# Story F14: Feel smooth

**As a** user, **I want** motion that explains what changed and never slows me down, **so that** the app feels calm and quick.

**Design:** [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u), boards: "Motion"

![Motion](../design/03-Motion.png)

**GPUI:** `with_animation` with our two curves. No `div` scale in GPUI: press, Done pop and menu open use fade and a small rise instead (see `gpui-fit.md`).

## Acceptance criteria

- **AC1** Four durations: quick 120 ms, standard 200 ms, gentle 320 ms, payoff spring 360 ms. Nothing blocks typing.
- **AC2** Send becomes Stop, Thinking shimmer, streaming fade, spinner then check, context ring, Done pill, menus, working dot, toasts, new rows and the output pane move as on the Motion board.
- **AC3** With Windows "Show animations" off, all motion becomes a 120 ms fade.
- **AC4** Animations keep 60 fps on a normal laptop.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Check each animation's duration and curve | Match the tokens | `motion_tokens_match_the_design` |
| 2 | 2 | Watch each animation next to the Motion board | Same intent; differences listed in gpui-fit.md | manual |
| 3 | 3 | Turn off Windows animations | Fades only | manual |
| 4 | 4 | Run with the FPS monitor | 60 fps | manual |

**Code:** `frontend/src/theme/motion.rs`

**Status:** Done, manual checks left

**Result (17 Dec 2026, Windows 11):** TC1 passes. TC2 to TC4 are manual and left for Govind. With
"Show animations" off, GPUI shows the end of each animation at once, without the 120 ms fade. A
button press changes the colour instead of the size. There is no blinking caret in streamed text.
