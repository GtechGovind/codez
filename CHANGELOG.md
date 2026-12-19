# Changelog

All notable changes to Codez are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- Documents in search: PDF, Word, PowerPoint and spreadsheets in the project are read as text, so the agent
  finds and quotes them with the page. Folders listed in `.codez/library.txt` are searched too.
- Sidebar: a chat's subchats can be folded with the chevron on its row.

### Changed

- The project index is a SQLite file, `.codez/index.db`, instead of `index.json`. It also keeps which files import
  or name each other, and search follows those links when it finds little.

## [0.2.0] - 2026-12-19

### Added

- Commands that only read, such as `ls`, `cat`, `grep`, `git status` and `search`, run at the same time when the
  agent asks for several at once, at most 4. Anything that writes still runs alone and in order.
- The agent can start a server or a watcher in the background and keep working beside it. It reads the
  output or stops it with the new `process` tool. The side panel lists them with their output and a Stop
  button, and they all stop when you press Stop, delete the session or quit.
- Subchats: the agent can split a task over up to 6 helper agents that work at the same time in the same
  folder, each with its own prompt. It starts, messages, waits for, lists and stops them with the new `agent`
  tool, and gives each file to one agent only. Subchats are listed under their session, and you can open any of
  them to watch it work.
- Pictures in a message: paste a screenshot, drop picture files or pick them with the paperclip. They show as
  tiles you can open large or take out, and in the chat after sending. Large ones are made smaller first.
- Files and context in a message: type `@` to pick a project file or folder, drop or pick files, PDFs for models
  that read them, a long paste becomes a "Pasted text" chip, and a pasted link can be added as a page. A file is
  read when you send, names that look like secrets ask first, and a lot of context shows a warning.
- Send while it works: Enter during a task adds your message. It waits above the box and the agent reads it at
  its next step, without stopping. You can change or take it back until then, and Stop gives it back to you.

### Changed

- The index of a project is kept in a `.codez` folder inside the project, not in `.codez` in the home folder. It ignores itself in git.
- Many small UI fixes: tooltips no longer cover open menus, sidebar dots show a chat's last result from the
  start, toasts are centred and read as plain sentences, icons grow with the text size, and the message box,
  transcript and Settings line up with the rest of the app.
- Try again goes on from where the task failed, without a new message. Files can be dropped anywhere in the
  window. Errors show the reason the provider gave, and free local models show no cost.
- In a narrow window the sidebar and the side panel lie over the page, and Esc or a click beside them closes
  them. Everything keeps its shape at the largest text size.
- Every release has the same notes: what is new from this changelog, the install steps and the files, and
  `SHA256SUMS.txt` with the checksum of every installer. No more lists of pull requests.

### Fixed

- The project index no longer reads files that look like secrets, such as `.env`.
- Esc with no task running no longer stops background servers.

## [0.1.0] - 2026-12-19

### Added

- The agent knows your project: each folder gets a small index on disk, built with no AI and updated only for the
  files that change. Every session starts with a map of the project, and the agent finds code with the new
  `search` tool instead of exploring with `ls` and `cat`. What it learns about a folder it keeps with
  `remember`, for the next sessions.

### Fixed

- Pictures in replies no longer load from addresses that could carry data out (a query, a fragment, a login)
  or that reach this computer or its network.
- Editing the transcript after a refused edit no longer stops the task, and an edit made from an older
  version is kept aside instead of dropping the newer turns. A byte order mark no longer breaks a file.
- A task that hits an internal error now ends as failed instead of looking busy forever.
- A tool call cut off by the length limit no longer runs half written, and a reply cut off while thinking
  is continued.
- Retries wait as long as the provider asks. Stopping a command that has just ended works on macOS.
- Saved files survive a power loss. A newly saved key is no longer replaced by the old one.
- The chat no longer calls `sed -i 'e …'` an edit, sees errors hidden with `>/dev/null 2>&1`, and does not
  take a search for `pytest` as running the tests. Calls with the same id keep their own output.
- The window no longer opens off screen after a display was unplugged, and its preferences are saved safely.
- Opening a script or a program from the Files tab shows it in its folder instead of running it.
- Typing a path in the palette and finishing a task no longer read the disk on the window's thread.
- The output limit refuses `inf` and sizes over 10 MB. Out-of-range numbers in `window.json` are brought back.
- A key saved while the providers were checked stays saved. Usage counts a session from "the future" as today.
- The Ollama check also asks the endpoint of an Ollama model, and `OLLAMA_HOST`.

## [0.0.1] - 2026-12-18

The first release.

### Added

- The agent: one loop and one `bash` tool that reads, writes, builds and tests in your folder until the task is done.
- Any model: Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, local models with Ollama, or your own
  endpoint. Switch in the middle of a session, and choose how much the model thinks.
- API keys in the credential store of your system.
- A live terminal: each command is a card with its time and output, to fold, copy, or open the files it wrote.
- Rich answers: Markdown, code in colours, diffs, Mermaid diagrams, and pictures.
- Sessions by folder: rename, pin, duplicate, archive, search, and copy as Markdown. Several can work at once.
- A context ring, and a transcript page that shows exactly what the model gets. You and the AI can edit it.
- A usage page with cost, tokens, cache share and commands, by day and by model.
- A command palette on <kbd>⌘</kbd> <kbd>K</kbd> or <kbd>Ctrl</kbd> <kbd>K</kbd>, and light and dark themes.
- Installers for macOS, Windows, and Linux (`.deb` and `.tar.gz`), and one line that installs on macOS and Linux.

[Unreleased]: https://github.com/GtechGovind/codez/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/GtechGovind/codez/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/GtechGovind/codez/compare/v0.0.1...v0.1.0
[0.0.1]: https://github.com/GtechGovind/codez/releases/tag/v0.0.1
