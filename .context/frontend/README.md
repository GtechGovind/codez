# Codez frontend

The window for Codez, built with GPUI. The backend stories live in [../backend](../backend/README.md).

- [gpui-fit.md](gpui-fit.md): can we build the design in GPUI? Yes. It says what matches exactly and
  what changes slightly.
- [architecture.md](architecture.md): folder structure, modules and how data flows
- Design: the [canvas](https://claude.ai/artifact/PqHzCdupEQDD59YEjkWz7u). Govind approved the
  new design there on 17 Dec 2026, and the app follows it in every size and colour.
- [design/](design/): one PNG per artboard of the first design. Where a PNG and the
  canvas differ, the canvas is right.
- `stories/`: one file per story. Each one links its design.

## Stories

Suggested order: F1 to F4 make a usable app. F5 to F15 complete it.

| # | Story | Status |
|---|---|---|
| F1 | [Open the app](stories/F01-open-the-app.md) | Done, manual checks left |
| F2 | [Get started in three steps](stories/F02-get-started.md) | Done, manual checks left |
| F3 | [Find my sessions](stories/F03-find-my-sessions.md) | Done, manual checks left |
| F4 | [Ask and watch it work](stories/F04-ask-and-watch.md) | Done, manual checks left |
| F5 | [See command output](stories/F05-see-command-output.md) | Done, manual checks left |
| F6 | [See the result](stories/F06-see-the-result.md) | Done, manual checks left |
| F7 | [Know my context and cost](stories/F07-know-my-context.md) | Done, manual checks left |
| F8 | [Pick a model](stories/F08-pick-a-model.md) | Done, manual checks left |
| F9 | [Read and edit the transcript](stories/F09-edit-the-transcript.md) | Done, manual checks left |
| F10 | [Do anything from the keyboard](stories/F10-use-the-keyboard.md) | Done, manual checks left |
| F11 | [Change settings](stories/F11-change-settings.md) | Done, manual checks left |
| F12 | [See my usage](stories/F12-see-my-usage.md) | Done |
| F13 | [Handle problems clearly](stories/F13-handle-problems.md) | Done |
| F14 | [Feel smooth](stories/F14-feel-smooth.md) | Done, manual checks left |
| F15 | [Manage my sessions](stories/F15-manage-sessions.md) | Done |

## Rules for every story

- Match the canvas, not the older PNG. Where GPUI cannot, follow [gpui-fit.md](gpui-fit.md).
- What Codez cannot do yet is built or hidden. It is never drawn greyed, with "Coming soon" or with a
  LATER badge, also where an older PNG shows one. The story says what is left out.
- The window only calls `Backend` and shows its events. No agent logic in the frontend.
- Tests check the state of a screen without a window. Manual TCs are run on Windows 11.
