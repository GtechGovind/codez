# Story F14: Feel smooth

**As a** user, **I want** motion that explains what changed and never slows me down, **so that** the app feels calm and quick.

**Design:** the board "Motion" of the design canvas

**GPUI:** `with_animation` with our two curves. No `div` scale in GPUI: press, Done pop and menu open use fade and a small rise instead (see `gpui-fit.md`).

## Acceptance criteria

- **AC1** Four durations: quick 120 ms, standard 200 ms, gentle 320 ms, payoff spring 360 ms. Nothing blocks typing.
- **AC2** Send becomes Stop, Thinking shimmer, streaming fade, spinner then check, context ring, Done line, menus, working dot, toasts, new rows and the output pane move as on the Motion board.
- **AC3** If animations are off in the system, every animation shows its end at once.
- **AC4** Animations keep 60 fps on a normal laptop.
- **AC5** What opens also closes with motion: menus, dialogs, the palette, the side panel, the sidebar, folders of the
  sidebar, toasts. While it closes it takes no clicks, and the keyboard is back at once.
- **AC6** What switches moves: pages fade, tabs and switches slide, chevrons turn. Every button reacts to the mouse
  and to a press. The window never blinks when a page opens.
- **AC7** Nothing plays again when the user scrolls or comes back to a page.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Check each animation's duration and curve | Match the tokens | `motion_tokens_match_the_design` |
| 2 | 2 | Watch each animation next to the Motion board | Same intent; differences listed in gpui-fit.md | manual |
| 3 | 3 | Turn off the animations of the system | Nothing moves | manual |
| 4 | 4 | Run with the FPS monitor | 60 fps | manual |
| 5 | 5 | Click on a menu while it closes; press Ctrl K twice | Nothing is chosen; the composer has the keyboard | `a_menu_that_closes_takes_no_click`, `the_palette_gives_the_keyboard_back_at_once` |
| 6 | 5, 6 | Open, close and switch everything once | It moves both ways | manual, checked in pictures at rest |
| 7 | 7 | Scroll a finished chat, leave and come back | Nothing moves again | `only_what_comes_before_your_eyes_is_new` |

**Code:** `frontend/src/theme/motion.rs`

**Status:** Done, manual checks left

**Checked (17 Dec 2026):** all automatic tests pass. TC2 to TC4, and the motion of TC6, are left for Govind.
