# Changelog

All notable changes to Codez are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.5.0] - 2026-12-21

### Added

- Questions of the agent show as a card with choices. The recommended one is first and says why it fits, and the user
  can always write an own answer. The chat is marked "Question" in the sidebar until it is answered.
- Codez says when a model gives no answer for 30 seconds, and asks a free model again after 2 minutes of silence
  instead of waiting without end.
- A large task is done by a plan: Codez writes it, asks once, then works to the end. Subchats get the same plan.
- Codez loads the models of every provider by itself, such as the 300 and more of OpenRouter. Refresh in the settings
  loads them again, and Models chooses which ones show.
- Custom providers: add any server that speaks OpenAI's chat format with its address, key and models endpoint, then
  tick the models to use. They can be changed later.
- HEIC, TIFF and BMP pictures can be added on a Mac. Codez says when the chosen model cannot see pictures.
- Usage shows what is left to use at OpenRouter and DeepSeek, as they tell it.

### Changed

- The README is shorter and to the point, and the website and the README have a 90-second video on setting Codez up
  for free.
- The system prompt and the skills are rewritten: each says what it is for and why, and none contradicts another.
  Codez searches the project before it reads, and looks in the plan and the project before it asks. It always asks
  before a critical addition or feature change.
- The first start offers every provider, also OpenRouter, Groq, xAI, DeepSeek and your own server. The model and the
  folder can be skipped.
- The model picker has the providers on the left and their models on the right. The search goes through all of them.
  Free models of OpenRouter say Free, and a search for "free" lists them.
- The message box shows the model without its maker, and a Free mark, so that the name is not cut off.
- Usage and the sidebar show tokens. A cost shows only where the provider reports it.

### Removed

- The price table and the costs estimated from it, also for older sessions.
- The Custom address setting. One that is set keeps working until it is cleared; custom providers take its place.

### Fixed

- A small credit at OpenRouter no longer stops every message with error 402: Codez asks for a reply that fits it.
- Pictures that Codez draws were cut halfway: it now shows the SVG itself instead of a square thumbnail of it.
- Scrolling up into a long reply no longer leaves the messages and pictures below it as empty space.
- The Files tab misses no file that a command writes among other steps, such as before running the tests.
- A very tall or wide picture in a message no longer covers the chat, and photos of a phone are the right way up.
- An error of a company behind OpenRouter shows its own words instead of "Provider returned error", and a busy model is
  called busy.
- When the free requests of the day are used up, Codez says so at once instead of calling the model busy and trying
  again.
- An open command in the terminal is one box with its row, shows the command once, and its output is as small as the
  command.
- Reading a test file is no longer called "Ran the tests".
- "Tokens today" no longer drops to 0 while a session of an earlier day works.
- Find (⌘F) marks what it finds in code blocks too, opens a folded block for it and scrolls to its line.
- No light bands above and below the chat with glass in the light theme.

## [0.4.0] - 2026-12-20

### Added

- Right panel: commands are grouped under the message that ran them, with a dot, the same plain title as in the
  chat and the time. Failed commands open by themselves, the running one has Stop, and ▶ runs and background
  jobs are in the same list, tagged. "↩ in chat" jumps back to the message. It follows the light theme.
- Right panel, Files: each written file with New or Changed and its +/− lines, and the change below it.
- Glass: the desktop shows through the sidebar and the right panel, blurred, on macOS, Windows and Wayland.
  Settings → Appearance adjusts it: Glass, Transparency, Blur and Tint. It is off with Reduce transparency.
- Settings → Appearance → Animations: Full, Minimal (short fades only) or Off.
- The sidebar can be resized by dragging its edge, like the right panel. A double click resets it.

### Changed

- A calmer chat: neutral greys, tighter reading text, "Ran 3 commands (1 failed)" opens in place, a grey
  shimmer while working, and the stats of a turn show on hover.
- The sidebar shows a time only for chats at work. The bends to subchats are smooth curves.
- The right panel no longer opens by itself, and the composer's corner matches the chat's.

### Fixed

- Pictures in replies got a box as tall as the image file, which left screen-tall gaps and made scrolling jump.
  Diagrams had the same bug.
- Scrolling the chat no longer redraws the right panel, and pictures are no longer checked on disk every frame.
- Dark squares around the dots of the sidebar's tree.

## [0.3.0] - 2026-12-20

### Added

- Demo mode: start Codez with `CODEZ_DEMO=1` to watch a safe tour of the window, step by step with a caption.
  It never deletes, archives, renames or sends anything.
- Documents in search: PDF, Word, PowerPoint and spreadsheets in the project are read as text into
  `.codez/docs/`, with a heading for each page, slide or sheet. Search quotes the matching line, and the agent
  cites the file, the line and the page. Scanned PDFs without text are left out. No AI is called.
- Library folders: folders listed in `.codez/library.txt`, one per line, are searched too, as `@folder/…`.
- Skills: the system prompt only lists them, and the agent reads one when a task needs it. The built-in ones are
  in `catalog/` of the Codez folder, next to your own, and a project can have its own in `.codez/catalog`.
- Sidebar: a chat's subchats sit under it and can be folded with the chevron on its row, which then shows how
  many there are. ⌘↑ and ⌘↓ pass folded subchats by.
- Sidebar: select many chats with ⌘-click, Shift-click or **Select…** in the menu, then archive them, with Undo,
  or delete them in one go. ⌘A selects the whole folder.
- Settings: Remove next to Replace takes a saved API key out of the key store.
- Diagrams zoom with a pinch, ⌘ and the wheel, a double click or the buttons, and open large over the window.
  Copy them as SVG or PNG, or save them. A diagram that cannot be drawn says why and on which line.
- Replies show TeX formulas, GitHub callouts, task lists with how many are done, folding `<details>`, and wide
  tables that scroll and copy as Markdown or CSV.
- Code blocks have line numbers, fold when long, wrap, and shell code has ▶ to run it in the terminal, after a
  question. A patch shows only its changed parts.
- File paths in replies, such as `src/app.rs:385`, open the file at that line in the Files tab. ⌘-click opens
  it in its app.

### Changed

- The project index is a SQLite file, `.codez/index.db`, instead of `index.json`. Only changed files are written
  again. It also keeps which files import or name each other, and search follows those links up to 2 steps when
  it finds little.
- Search ranks code higher when its doc comment has the words, or when the `remember` note of its folder has them.
- The system prompt holds only what every task needs, and how-tos moved into skills. With the list of skills it
  is 2,102 tokens, up from 1,897. It no longer says that attachments and sending while it works do not exist.
- The open chat has a ring in the colour of its own dot. Archiving a chat takes its subchats along.
- A long chat opens and resizes faster: only the rows near the screen are measured at once.

### Fixed

- On Windows, files written by the agent and files of library folders are named with `/`, so bash can read them.
- A task that failed while its tools ran no longer blocks every later request of the session.
- Processes that a command leaves behind are stopped when it ends, and Stop no longer reaches an unrelated
  process group.
- `sed -i` and other commands that write are no longer taken for reads and run at the same time.
- A second transcript edit while the first is on trial no longer loses messages.
- Deleting a chat no longer leaves its subchats as rows in the sidebar, and the question says they go too.
- Paths to other computers, such as `\\server\share` or `/net/…`, are never opened, and pictures in replies
  only load from web addresses that cannot carry data out or reach the local network.
- A click on a file never runs a program. After `cd sub && …`, the Files tab and the chat use the right path.
- One turn without a price no longer hides the cost of the whole session.
- A custom endpoint must start with `http://` or `https://`, instead of being dropped silently.
- A late read of the session list no longer brings back a deleted session or hides a new one.
- ⌘K reaches every action. The × on a waiting message says "Don't send".
- "Continue last session" on Home stays in the chosen folder.
- The `@` file list closes when the cursor leaves its word.
- A file with a time stamp in the future is indexed once, not at every search.
- A picture that is still too large after it was made smaller is made smaller again. A page that is too large
  to add is refused.
- The Linux installer puts the launcher where the menu finds it, with the full path to Codez.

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

[Unreleased]: https://github.com/GtechGovind/codez/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/GtechGovind/codez/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/GtechGovind/codez/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/GtechGovind/codez/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/GtechGovind/codez/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/GtechGovind/codez/compare/v0.0.1...v0.1.0
[0.0.1]: https://github.com/GtechGovind/codez/releases/tag/v0.0.1
