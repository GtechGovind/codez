# Can we build the design in GPUI?

**Yes.** Every screen can be built in GPUI. Most of it matches the design exactly. Four animation
details need a small change, and three Windows features need a small crate beside GPUI.

- Design canvas: https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u (PNGs in [design/](design/))
- GPUI: https://gpui.rs (Zed's UI framework, Apache-2.0, on crates.io, stable on Windows)
- Components: GPUI Kit, formerly `gpui-component` from Longbridge: https://gpui-kit.com/docs/
  It covers inputs, popovers, dialogs, tables, virtual lists, markdown, Lucide icons and themes.

## Stack

| Part | Choice |
|---|---|
| Window, layout, input, actions, key bindings | `gpui` (use the exact version GPUI Kit pins) |
| Controls (input, select, switch, popover, dialog, table, tooltip, markdown) | GPUI Kit |
| Icons | The SVG paths of the canvas |
| Fonts | Inter and JetBrains Mono, embedded in the binary |
| Backend | the `backend` crate: `Backend` and its event channel |
| Windows extras | `windows` crate (taskbar progress, reduced-motion setting); toasts via GPUI Kit's SystemNotification page or a WinRT toast crate |

## Screen by screen

**Exact** = same as the canvas. **Close** = same intent, small visual change. **Extra** = needs code
beside GPUI.

| Design element | How in GPUI | Fit |
|---|---|---|
| Warm shell, white rounded sheet, hairline borders, shadows | `div()` with `bg`, `rounded`, `border`, `shadow` (box shadows are built in) | Exact |
| Colour tokens, light and dark, follow system | One `Theme` global with our tokens; window appearance tells us light or dark | Exact |
| Inter and JetBrains Mono | Embed the fonts with the text system | Exact |
| Coral logo, settings icons | `svg()` on flat tiles | Exact |
| Sidebar: folders, sessions, status dots, cost card with bars | Flex rows, plain `div` bars | Exact |
| Title bar on Windows | GPUI Kit `TitleBar` in the colour of the shell | **Close**: a strip above the sheet |
| No title bar on a Mac | A transparent title bar, `traffic_light_position`, and our own drag area behind the page (`start_window_move`, `titlebar_double_click`) | Exact, plus the room for the window buttons |
| Menus of a Mac app | `cx.set_menus`. GPUI has no standard About panel | **Close**: About is a system alert |
| Composer: multi-line input, pills, round Send | GPUI Kit `Input` (multi-line), buttons | Exact |
| Streaming text with Markdown and code | GPUI Kit Markdown, updated on each text event | Exact |
| "Ran …" command rows, collapsed groups | Flex rows that expand on click | Exact |
| Mermaid diagrams | `merman` makes an SVG, GPUI draws it; without `layout-elk` because of its licence | Exact |
| Pictures in replies | `TextView::image_source` finds them, `set_http_client` loads those from the web. A row is measured again once its picture is there | Exact |
| Output pane, resizable | Flex split or GPUI Kit resizable panel | Exact |
| Terminal of cards, with text to select and no cursor | `list()` of slices of cards; `SelectableText` of GPUI Kit, not an input | Exact |
| Context ring and bar | `canvas()` with `PathBuilder` arc, or segmented `div`s | Exact |
| Context popover, model picker, menus | GPUI Kit `Popover` and `PopupMenu`, anchored to the trigger | Exact |
| Model picker's frosted background | No per-element backdrop blur in upstream GPUI | **Close**: solid white at 98% |
| Ctrl K palette | A modal layer with an input and a list; `KeyBinding` for Ctrl K | Exact |
| Transcript with thousands of messages | `list()` (variable-height virtual list): only visible rows are drawn | Exact |
| Settings: grouped rows, switches, segmented controls, selects, price table | GPUI Kit `Switch`, toggle group, `Select`, `Table` | Exact |
| Usage: stat tiles, bar chart, table | `div` bars (or GPUI Kit chart), `Table` | Exact |
| Dialogs, add-key sheet, toasts | GPUI Kit `Dialog` and notifications | Exact |
| Empty, error, loading skeleton, compact window | Normal views; window width decides the layout | Exact |
| Windows toast when a task finishes in the background | Outside the window | **Extra** (and needs a backend event that already exists: done or error) |
| Taskbar badge or progress while working | `ITaskbarList3` via the `windows` crate | **Extra** |
| Accessibility labels | GPUI sends roles and labels to the OS through AccessKit | Exact |

## Motion

GPUI animates with `with_animation(id, Animation::new(duration).with_easing(f), |el, t| …)`. The
closure gets an eased 0 to 1 value and can change any style: opacity, size, offsets, colours,
shadows. `.repeat()` loops it. Built-in easings are `linear`, `ease_in_out`, `ease_out_quint`,
`bounce` and `pulsating_between`. A custom closure gives our two curves. Upstream GPUI has **no
scale or rotate on a `div`**. SVGs can be rotated and scaled with `with_transformation`.

| Animation on the Motion board | How | Fit |
|---|---|---|
| Send becomes Stop (arrow out, square in) | Cross-fade two SVGs; rotate the arrow with `with_transformation` | Exact |
| Button press dips to 92% | No `div` scale | **Close**: darken the button for 120 ms |
| Thinking: shimmer, a star that breathes, words that scramble | No gradient-filled text: a sweep of the text colour across the characters with `StyledText`. The star is an SVG with `with_transformation`. The word is worked out from the time of the task | Exact |
| Streaming words fade in, caret blinks | Opacity per new chunk; caret on a repeating animation | Exact |
| Spinner, then a check draws itself | Rotate the SVG; draw the check with `PathBuilder` up to t | Exact |
| Context ring fills and turns amber past 80% | Animate the arc's end angle and colour | Exact |
| Done pill pops in with a spring | No `div` scale | **Close**: rise 6 px and fade in with the spring curve; the check draws as above |
| Menus grow from 96% to 100% | No `div` scale | **Close**: fade and rise 4 px |
| Working dot breathes | Animate the shadow spread and alpha | Exact |
| Toast slides up, new row slides in, output pane slides in | Animate offsets, height and opacity | Exact. The chat takes its last width at once, because a list measures all rows again when its width changes |
| Menus, dialogs and panels close | `with_animation` cannot play an end. `motion::presence` (GPUI Kit's `Presence`) keeps the element until it has faded | Exact |
| A value changes: knob, ring, bar, chevron, colour | `motion::glide` and `motion::glide_color` | Exact |
| Loading skeleton shimmer | Animate a gradient's stop positions | Exact |
| Reduced motion | Read the Windows "Show animations" setting; use 120 ms fades | **Extra** (`windows` crate) |

## Coming to the front on a Mac

`cx.open_window` makes the window later, in a task. GPUI then calls `makeKeyAndOrderFront`, which makes it
the key window only within Codez. An app started from a terminal is not the active app, so its window
stayed behind. `workspace::come_to_front` waits for the window, then calls `cx.activate(true)`
(`activateIgnoringOtherApps`) and `window.activate_window()` (`makeKeyAndOrderFront` again). By then GPUI
has made it a regular app with a Dock icon, which it does before it calls our code. From the Finder, macOS
activates the app by itself.

## Risks to check in the first story

1. GPUI Kit pins its own GPUI version. Use that version, not the newest `gpui` on crates.io.
2. GPUI moves fast and has few docs. Copy patterns from GPUI Kit's examples and from Zed's code.
3. An element gets a press also if a button in front of it took the press. So what can be clicked near the
   top of the window must call `ui::take_press`, else a drag on it moves the window on a Mac.
4. The backend's events arrive on a channel. They must reach the window through GPUI's executor
   (`cx.spawn`), never by blocking the UI thread.
