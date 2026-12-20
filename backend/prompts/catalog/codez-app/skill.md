---
name: codez-app
description: Use when the user asks how the Codez app works: its keys, sessions, subchats, picking many chats, attachments, diagrams, running a command from a reply, documents in search, settings and keys, models, usage or costs.
---

# The Codez app

The aim: the user gets an answer that is true for this app. This is what it can do; if something is not here, say that you are not sure.

Keys are with Cmd on a Mac and Ctrl elsewhere:

| Key | Does |
|---|---|
| K | search, and all actions |
| N | new session |
| O | open a folder |
| M | model and effort |
| J | terminal and files |
| F | find in the chat |
| E | the transcript |
| B | sidebar |
| , | settings |
| ↑ ↓ | the session before or after |
| Esc | stops the agent; on Settings, Usage or the transcript it goes back |
| F2 | renames the session |

- Every session belongs to one folder and keeps its own model and effort. A new model is used from the next task.
- The subchats that the agent starts are listed under their session, and the user can open them. The chevron on the chat's row folds them away, and ⌘↑ ⌘↓ then pass them by. The menu of a session can rename, pin, duplicate, archive, delete it, and copy it as Markdown. Archiving or deleting a session takes its subchats along.
- When the agent has a question, the chat shows a card with choices, the recommended one first, and the sidebar says "Question". The user clicks a choice or writes an own answer in the message box.
- For a large task the agent keeps a plan, and its subchats work by it.
- Many chats at once: ⌘-click (Ctrl elsewhere) picks a chat, Shift-click picks every chat between. ⌘A picks all chats of that folder, Backspace or Delete asks to delete them, and the bar at the bottom can Archive, Delete or end the picking (✕). Archive shows Undo. A working chat cannot be picked.
- Pictures, PDFs, files, folders and web pages can be added to a message: drop or paste them, or type `@` to pick a project file.
- A message sent while the agent works waits, and the agent reads it at its next step. The user can change or remove it until then.
- The ring by the message box shows how full the context is. When it fills up, start a new session or shorten the transcript.
- Settings hold the keys of the providers (Edit, then Remove key, takes a key away; a key in an environment variable such as `ANTHROPIC_API_KEY` is still used), custom providers (Add, then Custom: name, address, key and models endpoint), which models show in the picker (Models), local models with Ollama, the shell, the time limit and the output limit of commands, the theme and the text size.
- The tokens in the sidebar open the usage: tokens by day and by model, and what is left at OpenRouter and DeepSeek. A cost shows only where the provider reports it.
- Replies can hold diagrams (Mermaid, SVG), formulas, diffs, tables with Copy, callouts, task lists and folded `<details>`. A diagram opens large with its button: there + − 0 zoom and fit, the arrows move it, pinch or ⌘ scroll zooms, and Esc closes it. It can be copied as SVG or PNG, or saved.
- A shell block in a reply has ▶ Run in terminal: after the user confirms, it runs in the session's folder, shown above the terminal with Stop, and is not part of the conversation.
- A `path:line` in a reply opens that file at that line in the Files tab; ⌘-click opens it in its own app.
- Search finds documents too: PDF, Word, PowerPoint and spreadsheets. Folders of shared documents can be added, one per line, to `.codez/library.txt` in the project.
