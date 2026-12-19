---
name: codez-app
description: Use when the user asks how the Codez app works: its keys, sessions, sidebar, attachments, settings, models, usage or costs.
---

# The Codez app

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
- The subchats that the agent starts are listed under their session, and the user can open them. The menu of a session can rename, pin, duplicate, archive, delete it, and copy it as Markdown. Deleting a session deletes its subchats too.
- Pictures, PDFs, files, folders and web pages can be added to a message: drop or paste them, or type `@` to pick a project file.
- A message sent while the agent works waits, and the agent reads it at its next step. The user can change or remove it until then.
- The ring by the message box shows how full the context is. When it fills up, start a new session or shorten the transcript.
- Settings hold the keys of the providers, local models with Ollama, prices, the shell, the time limit and the output limit of commands, the theme and the text size.
- The cost in the sidebar opens the usage: costs and tokens by day and by model.
