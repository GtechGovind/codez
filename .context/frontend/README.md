# Codez frontend

The window for Codez, built with GPUI. The backend stories live in [../backend](../backend/README.md).

- [gpui-fit.md](gpui-fit.md): can we build the design in GPUI? Yes. It says what matches exactly and
  what changes slightly.
- [architecture.md](architecture.md): folder structure, modules and how data flows
- [design/](design): a picture of every current screen, drawn by the app itself at 1440 px, with example data.
  The design canvas has the same screens, and the app follows it in every size and colour.
- `stories/`: one file per story. Each one links to its screens.

## Stories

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
| F16 | [Select many sessions](stories/F16-select-many-sessions.md) | Done, manual checks left |
| F17 | [See subchats under their chat](stories/F17-see-subchats-under-their-chat.md) | In progress: archive and delete take subchats along; TC2–6 to write, manual checks left |
| F18 | [Scroll a long chat smoothly](stories/F18-scroll-a-long-chat.md) | Mostly done: about 1.1 ms a frame at 3000 rows (release); TC3–6 to write |
| F19 | [Remove an API key](stories/F19-remove-an-api-key.md) | In progress: Remove is built, TC1–4 to write, TC5 manual |
| F20 | [Collapse subchats](stories/F20-collapse-subchats.md) | Done, manual checks left |

## Rules for every story

- Match the canvas. Where GPUI cannot, follow [gpui-fit.md](gpui-fit.md).
- What Codez cannot do is hidden. It is never drawn greyed or with "Coming soon".
- The window only calls `Backend` and shows its events. No agent logic in the frontend.
- Tests check the state of a screen without a window. Manual TCs need the app on screen.
