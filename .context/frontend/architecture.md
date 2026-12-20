# Frontend architecture

The goal is that a new reader can find any screen in under a minute, and can
add a feature without touching the others.

## Three rules

1. **The frontend only shows things.** All agent logic stays in `codez-backend`. The window calls
   `Backend` and shows its `Event`s.
2. **One folder per feature, named after the user story.** Each feature has a *state* (plain Rust,
   no GPUI, unit tested) and a *view* (GPUI, draws the state).
3. **Dependencies point one way:** `features` → `ui` → `theme`. Features never import each other.
   They talk through `app` state and `actions`.

```
           ┌──────────── codez-app (frontend crate) ────────────┐
  Start ─► │ main ─► app (routes, global state) ─► features/*   │
           │                │                      │   │        │
           │             bridge ◄──── Events ──────┘   ▼        │
           │                │                        ui ─► theme │
           └────────────────┼────────────────────────────────────┘
                            ▼
                     codez-backend (Backend, domain)
```

## Folder structure

```
Codez/
├─ Cargo.toml                 workspace: members = ["backend", "frontend"]
├─ backend/                   codez-backend (stories 1 to 15)
└─ frontend/                  codez-app, the app for macOS, Windows and Linux
   ├─ Cargo.toml              gpui (the version GPUI Kit pins), gpui-kit, tokio, codez-backend
   ├─ assets/
   │  ├─ fonts/               Schibsted Grotesk, JetBrains Mono
   │  └─ icons/               the icon of the app; the other icons are drawn in ui/icon.rs
   ├─ src/
   │  ├─ main.rs              start tokio, start GPUI, load fonts and theme, open the window
   │  ├─ lib.rs               list of modules, so that the tests can use them
   │  ├─ assets.rs            the fonts and icons inside the program
   │  ├─ preferences.rs       what only the window remembers (theme, panes, size): window.json
   │  ├─ models.rs            the providers and models the window knows by name
   │  ├─ ollama.rs            asks a local Ollama which models it has
   │  ├─ app.rs               AppState: Backend, settings, session list, current route
   │  ├─ app/session_actions.rs   what the menu of a session does: rename, pin, archive, delete; many at once F15, F16
   │  ├─ app/background.rs  the background processes of a session, and Stop                 F5
   │  ├─ numbers.rs           1234567 -> 1,234,567
   │  ├─ paths.rs             short paths, with ~
   │  ├─ bridge.rs            runs Backend calls on tokio; feeds Events into GPUI with cx.spawn
   │  ├─ web.rs               loads pictures from the web for GPUI
   │  ├─ actions.rs           every action and its shortcut, in one list                  F10
   │  ├─ theme/
   │  │  ├─ mod.rs            Theme global, light, dark, follow system                     F1
   │  │  ├─ code.rs           colours in code blocks and diffs                            F4
   │  │  ├─ mermaid.rs        the same colours under the names of Mermaid                 F4
   │  │  ├─ tokens.rs         colours, type sizes, radii, spacing from the design system
   │  │  └─ motion.rs         4 durations, 2 curves, reduced-motion switch                 F14
   │  ├─ ui/                  our look, no app logic, reused everywhere
   │  │  ├─ button.rs         primary, secondary, pill, icon, round Send/Stop
   │  │  ├─ badge.rs          status dot, count
   │  │  ├─ context_ring.rs   ring and bar
   │  │  ├─ grouped_list.rs   Apple-style grouped rows for settings
   │  │  ├─ icon.rs           every icon of the design
   │  │  ├─ letter_tile.rs    the coloured letter of a folder
   │  │  ├─ menu_button.rs    the … button, which says where its menu goes
   │  │  ├─ segmented.rs
   │  │  ├─ skeleton.rs
   │  │  ├─ slider.rs         the effort slider
   │  │  ├─ table.rs          rows with columns, for usage and prices
   │  │  ├─ thread.rs         the line of a folder, and the ring around the open session
   │  │  ├─ title.rs          large titles, whose letters stand closer
   │  │  ├─ toast.rs
   │  │  └─ tooltip.rs
   │  ├─ workspace.rs         the window layout: sidebar | sheet | output pane; compact     F1
   │  ├─ title_bar.rs         the top of the window on a Mac: room for its buttons, dragging F1
   │  ├─ features/
   │  │  ├─ onboarding/       state.rs, welcome.rs, connect_model.rs, pick_folder.rs       F2
   │  │  ├─ sidebar/          folders.rs, session_row.rs, rename.rs, cost_card.rs, clock.rs   F3, F15
   │  │  │                    subchats.rs (fold subchats), selection.rs (picked chats),       F17, F20
   │  │  │                    selecting.rs (checks, bar, ⌘A, Backspace)                      F16
   │  │  ├─ session_menu/     the menu of a session, and the question before deleting it   F15
   │  │  ├─ session/          the heart of the app                                         F4, F6, F7
   │  │  │  ├─ state.rs       SessionState::apply(&Event): text, commands, ending, usage
   │  │  │  ├─ home.rs        Home: the heading, the folder tabs, the three cards
   │  │  │  ├─ view.rs        header and message list (virtual)
   │  │  │  ├─ chat.rs        what is kept of each session: its rows, parsed texts and place
   │  │  │  ├─ message.rs     your messages and the replies
   │  │  │  ├─ message/       reply extras: callouts.rs, tasks.rs, details.rs, tables.rs (Copy)
   │  │  │  ├─ code_block.rs  code blocks: lines, fold, Wrap, Copy, ▶ Run for shell code
   │  │  │  ├─ diff.rs        a ```diff patch, by file and changed part
   │  │  │  ├─ math.rs        TeX: $…$, $$…$$ and ```math
   │  │  │  ├─ links.rs       path:line in a reply opens the file in the Files tab
   │  │  │  ├─ diagram.rs     Mermaid and SVG diagrams in the replies
   │  │  │  ├─ diagram/       block, drawing, viewer (large view, zoom keys), zoom, export (SVG, PNG)
   │  │  │  ├─ pictures.rs    pictures in the replies: files, the web, data addresses
   │  │  │  ├─ find/          the find bar
   │  │  │  ├─ command_rows.rs, endings.rs, check.rs   the rows of that list
   │  │  │  ├─ thinking.rs    the star and the words while the AI thinks
   │  │  │  ├─ words.rs       texts and times
   │  │  │  ├─ composer.rs    the text, its drafts, follow-up chips
   │  │  │  ├─ attach_box.rs, attachments.rs, tiles.rs   pictures, files, @ and waiting messages
   │  │  │  ├─ controls.rs    the bar: model, effort, meter, Send/Stop
   │  │  │  ├─ follow_ups.rs, recall.rs   what to send next, earlier messages
   │  │  │  ├─ hints.rs       the short line about a command
   │  │  │  ├─ plain_words.rs, shell.rs   what a command did, read from the command
   │  │  │  └─ context/       ring, details popover, warning
   │  │  ├─ output/           the side panel: state.rs, cards.rs (the terminal), text.rs, files.rs   F5
   │  │  │                    runs.rs (commands run with ▶ from a reply), background.rs
   │  │  ├─ model_picker/                                                                  F8
   │  │  ├─ transcript/       for reading: list, search, filters. The file is edited in an editor   F9
   │  │  ├─ palette/          Ctrl K                                                       F10
   │  │  ├─ settings/         nav.rs, and one file per page                             F11
   │  │  ├─ usage/                                                                         F12
   │  │  └─ states/           empty, offline, Ollama down, folder moved, dialogs           F13
   │  └─ platform/
   │     ├─ mod.rs            names that differ: Ctrl or ⌘, Explorer or Finder
   │     ├─ login_path.rs     macOS: the PATH of the user's login shell
   │     ├─ mac_menu.rs       macOS: the menus at the top of the screen
   │     └─ windows.rs, unix.rs   the time zone
   └─ tests/                  one file per feature: events in, state out, no window needed
```

Every `features/x/mod.rs` exports one view. A `state.rs` beside it is plain Rust and has the tests. Every story's **Code** line points into
this tree.

## How one message flows

1. The composer calls `AppState::send(text)`.
2. `AppState` asks `bridge` to call `Backend::send`. The tokio receiver comes back.
3. `bridge` reads each `Event` on tokio and hands it to GPUI (`cx.spawn` + `update`).
4. `SessionState::apply(event)` changes plain data and calls `cx.notify()`.
5. The view redraws from that state. The sidebar dot and cost card read the same state.

`Backend` is a tokio library and GPUI has its own executor, so `bridge.rs` is the only place that
knows about both. Nothing else touches tokio.

The whole flow, with every branch, is drawn in [../flow.md](../flow.md).

## State, the domain way

The frontend adds only screen words to the backend's `domain.md`:

| Word | Meaning |
|---|---|
| **Route** | Which screen is shown: Onboarding, Session, Transcript, Settings or Usage |
| **SessionState** | What one open session shows: entries, running command, ending, usage |
| **Entry** | One row in a session: your message, reply text, command, or ending |
| **Ending** | How a task ended: Done, Stopped or Failed, with its summary |

State types hold `domain` types; they do not copy them. They have no GPUI imports, so the tests run
fast and need no window.

## Testing

- **State tests (most tests):** feed a list of `Event`s, check the state. Same style as the backend.
- **Window tests:** `#[gpui_kit::test]` for keys, clicks and focus, as in `session_menu.rs`.
- **Manual TCs:** the ones the stories mark manual, in the app itself.

No fake backend trait is needed at first: state tests use events directly. Add one only if a UI
test needs it.

## When the app grows

- New screen: a new folder in `features/` and a route in `app.rs`.
- New look: add to `ui/` only once two features need it.
- Split into more crates only if build time hurts. Until then, one `codez-app` crate is simpler.
