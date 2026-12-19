<div align="center">

<img src="frontend/assets/icons/Codez.png" width="96" alt="">

# Codez

### The open source AI coding agent, as a fast native desktop app.

Native Rust. GPU-rendered. Any model. No account. **About 2,100 tokens of overhead.**

[![Release](https://img.shields.io/github/v/release/GtechGovind/codez)](https://github.com/GtechGovind/codez/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/GtechGovind/codez/total)](https://github.com/GtechGovind/codez/releases)
[![Stars](https://img.shields.io/github/stars/GtechGovind/codez?style=flat)](https://github.com/GtechGovind/codez/stargazers)
[![macOS](https://github.com/GtechGovind/codez/actions/workflows/macos.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/macos.yml)
[![Windows](https://github.com/GtechGovind/codez/actions/workflows/windows.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/windows.yml)
[![Linux](https://github.com/GtechGovind/codez/actions/workflows/linux.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/linux.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```bash
curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
```

**macOS and Linux in one line, or [download the installer](https://github.com/GtechGovind/codez/releases/latest) for macOS, Windows or Linux**

[Website](https://gtechgovind.github.io/codez/) · [Compare](https://gtechgovind.github.io/codez/compare.html) · [Wiki](https://github.com/GtechGovind/codez/wiki) · [Discussions](https://github.com/GtechGovind/codez/discussions) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

</div>

![Codez fixes failing tests with two subagents working at the same time, then runs all the tests again](docs/images/demo.gif)

**Describe the task. Watch it ship.** Codez explores your code, writes the change, runs your build and your tests, reads
the errors and fixes them, in one autonomous loop. Every command streams live into a terminal beside the chat, so you
always see exactly what happens.

## What makes Codez different

Many tools do one of these things well. Codez brings them all together, in one native app built only for agent work.

| | |
|---|---|
| **⚡ Native, end to end** | Pure Rust from the pixels to the processes, drawn on the GPU with GPUI. No Electron, no browser engine, no server. The agent loop adds 2.7 ms to a turn. |
| **🔓 Every model, no lock-in** | Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, Ollama or your own endpoint. Switch models in the middle of a session. MIT licensed. |
| **💬 Talk while it works** | Send another message during a task. It waits above the box, and the agent reads it at its next step, without stopping. |
| **👥 Real parallel work** | Reads run up to 4 at a time, dev servers keep running in the background, and a big task can split over up to 6 subchats, each with its own loop. |
| **🧭 Knows your project, with no AI** | A SQLite index of symbols, imports and documents, ranked with BM25 and followed along the code graph. Every session starts with a map, so the agent finds code in one step. |
| **🪶 A featherweight context** | The whole system prompt and all tool schemas are 2,102 tokens. More than 99.7% of a 1M window is left for your code. |
| **💸 Engineered for low cost** | Prompt caching on every turn cuts a 30-turn task from $5.38 to $0.81 at list prices. Live cost for every session, day and model. |
| **🧠 A context that edits itself** | The transcript is a file. The agent can prune its own memory during a long task, and a refused edit rolls back by itself. |
| **🛡️ Output that never floods** | A command can print 100 MB. The model sees the 16 KB that matter, and the full log is one click away. |
| **🧹 Leaves nothing behind** | Every command runs in its own process group (a Job Object on Windows). Stop it, and everything it started stops too. |
| **🔐 Local first** | No account, no middleman. Requests go straight to your provider, keys stay in your system's credential store, and sessions are plain JSON on your disk. |

**And it can be free.** Point Codez at a local model with Ollama, and your code never leaves your computer.

![Codez in its dark theme: the chat on the left, the terminal on the right](docs/images/session-dark.png)

## Get more from every frontier model

The model does the thinking. Codez makes sure every token it reads is worth reading, whichever model you choose.

- **More room for your code.** The fixed part of every request is 2,102 tokens. The rest of the window holds your
  files, your errors and your history, so the model keeps the whole task in view.
- **A map before the first step.** The project index tells the model where things are, so it searches once instead
  of spending turns on `ls` and `cat`.
- **No floods of output.** A long log reaches the model as its start and its end, where the summary and the errors
  are. The full log stays in a file the model can read when it needs more.
- **Long tasks stay sharp.** The model can drop what it no longer needs from its own transcript, so a long task keeps
  its focus.
- **The cache does the heavy lifting.** Every turn reuses what the provider already has, which makes the same task
  about 85% cheaper and faster to start.
- **The right model for each step.** Plan with the strongest model, then switch to a fast one to finish, in the same
  session.

## How Codez compares

There are great coding agents, and many people use more than one. This is where Codez stands out.

| | **Codez** | Claude Code | Codex | Cursor | Aider | opencode |
|---|---|---|---|---|---|---|
| **What it is** | Native desktop app, in Rust | Terminal, IDE, desktop and web | Terminal, IDE, desktop and web | Code editor | Terminal | Terminal |
| **Models** | Any provider, local with Ollama, switch mid-session | Claude models | OpenAI models | Several, through Cursor | Any provider | Any provider |
| **Sign-up** | None, only a key, or none with Ollama | Anthropic account or API key | ChatGPT account or API key | Cursor account | None | None |
| **License** | MIT | Proprietary | Apache-2.0 | Proprietary | Apache-2.0 | MIT |

<sub>From each project's own website and license on 19 December 2026. These tools change fast: if something is out of
date, [open an issue](https://github.com/GtechGovind/codez/issues/new/choose). The
[comparison page](https://gtechgovind.github.io/codez/compare.html) has more detail.</sub>

**What you get with Codez:**

- A native app drawn on the GPU, with a live terminal beside the chat that shows every command as it runs.
- Every model you have a key for, in one place, and the freedom to switch in the middle of a task.
- A fixed context of 2,102 tokens that you can measure yourself with one command.
- The cost of every session, day and model, always in view.
- Your sessions as plain files on your own disk, with no account and no server in between.

## The numbers

Measured with version 0.0.1 on a Mac with an M5 processor and 32 GB. The context and the tests were counted again
on 20 December 2026, with the project index, documents, skills and subchats in place.

| What | Result |
|---|---|
| Sent to the model before your message: prompt and all tools | **2,102 tokens** (8.2 KB), 0.21% of a window of 1 million |
| Time Codez adds to a turn, starting `bash` included | **2.7 ms**, average of 200 turns |
| A command that prints 100 MB | **16 KB** reach the model. All of it stays in a file |
| Memory with the app open | **288 MB** |
| Download | **28 MB** on a Mac, **20 MB** on Windows, **24 MB** on Linux |
| Automatic tests | **487**, none needs a key or costs money |

### What a task costs

Calculated from the list prices of the providers, for a task of 30 turns. It starts with 10,000
tokens, and each turn reads 2,000 new tokens and writes 300.

| Model | With the cache, as Codez sends it | Without a cache | Saved |
|---|---:|---:|---:|
| Claude Opus 5.5 | **$0.81** | $5.38 | 85% |
| Claude Sonnet 5.5 | **$0.40** | $2.69 | 85% |
| GPT-6.2 Sol | **$0.40** | $2.69 | 85% |
| Claude Haiku 5.5 | **$0.03** | $0.14 | 81% |
| DeepSeek V4.1 Flash | **$0.02** | $0.20 | 90% |
| A local model with Ollama | **free** | free | |

<details>
<summary>How it was measured</summary>

`cargo run --release -p codez-backend --example numbers` prints the context, the time per turn, the long output and
the costs. It uses a fake AI on your computer, so it needs no key. The tokens are counted with the open
`o200k_base` tokenizer; each provider counts a little differently. The memory is the "physical footprint" that
macOS reports for the running app.

</details>

## Made for flow

- **Show it, don't describe it.** Paste a screenshot, drop pictures, files, folders or PDFs, type `@` to pick a project file, or paste a link to add the page.
- **Talk while it works.** Send another message during a task. It waits above the box and the agent reads it at its next step, without stopping.
- **Live terminal.** Follow builds and tests as they run. Each command is a card with its time and output. Fold it, copy it, or read the files it wrote.
- **Background servers.** The agent can start a dev server or a watcher and keep working beside it. The side panel lists them, each with a Stop button.
- **Subchats.** A big task can split over helper agents that work at the same time. They sit under their chat, fold away, and open to watch them work.
- **Your documents too.** PDF, Word, PowerPoint and spreadsheets in the project, or in library folders you list, are searched as text, and the agent quotes the page.
- **Skills.** Know-how for one kind of work, such as a commit, that the agent reads only when a task needs it. Add your own.
- **Rich answers.** Markdown, code in colours with ▶ to run it, diffs, formulas, Mermaid diagrams you can zoom, tables, callouts, and pictures from the project or the web. A file path opens the file.
- **Sessions by folder.** Rename, pin, duplicate, archive, search, and copy as Markdown. Select many to archive or delete them. Several can work at once.
- **Context you can see.** A ring shows how full it is. The transcript page shows exactly what the model gets.
- **Usage.** Cost, tokens, cache share and commands, by day and by model.
- **Keyboard first.** <kbd>Ctrl</kbd> <kbd>K</kbd> reaches everything (<kbd>⌘</kbd> <kbd>K</kbd> on a Mac). Light and dark themes.

| Start | Usage |
|---|---|
| ![The start page, with folders as tabs and a box for the task](docs/images/home.png) | ![The usage page, with cost per day and per model](docs/images/usage.png) |

<sub>The pictures show example data.</sub>

## Install

On a Mac or on Linux, one line does it:

```bash
curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
```

Or get the installer from the [latest release](https://github.com/GtechGovind/codez/releases/latest).

| System | File | Needs |
|---|---|---|
| macOS | `Codez-…-macos-arm64.dmg` | macOS 12 or newer, Apple silicon |
| Windows | `Codez-…-windows-x86_64-Setup.exe` | [Git for Windows](https://git-scm.com/download/win) |
| Debian, Ubuntu | `Codez-…-linux-x86_64.deb` | Ubuntu 24.04, Debian 13 or newer, Vulkan |
| Other Linux | `Codez-…-linux-x86_64.tar.gz` | glibc 2.35 or newer, a current Vulkan driver |

**First start.** Signed installers are [on the way](https://github.com/GtechGovind/codez/issues/15). Until then, the
one-line installer opens straight away, and a downloaded installer takes one extra click the first time:

- **macOS:** open Codez once, then choose **Open Anyway** in System Settings, under Privacy & Security. Or run
  `xattr -dr com.apple.quarantine /Applications/Codez.app` once.
- **Windows:** choose **More info**, then **Run anyway**.

`SHA256SUMS.txt` in the release has the checksum of each file.

Then add the key of a provider or choose Ollama, pick a folder, and give Codez its first task. That is the whole setup.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
  <img src="docs/images/architecture-light.svg" alt="The architecture of Codez: the GPUI window calls the codez-backend library and shows its events. The backend runs the agent loop, schedules the tools, keeps the project index and the sessions, and talks to AI providers, Ollama, your machine and your disk.">
</picture>

Codez is two Rust crates in one process. [`codez-app`](frontend) is the window: it only shows things. [`codez-backend`](backend)
is the whole agent as a library with no user interface, about 8,300 lines that you can read in a weekend. The window
calls the backend, and the backend answers with a stream of events. Nothing in the backend knows the window.

### One task, step by step

```mermaid
sequenceDiagram
    autonumber
    actor You
    participant App as Window (GPUI)
    participant Agent as Agent loop
    participant AI as Model provider
    participant Tools as Tools (bash, search, process, agent)
    You->>App: task, pictures, files
    App->>Agent: Backend::send
    loop until a reply has no tool calls
        Agent->>Agent: save, take in transcript edits and waiting messages
        Agent->>AI: prompt + transcript (cached)
        AI-->>App: text streams in
        AI-->>Agent: tool calls
        Agent->>Tools: reads 4 at a time, writes one by one
        opt a big task
            Tools-)Tools: agent starts up to 6 subchats, each with its own loop
        end
        Tools-->>App: live output
        Tools-->>Agent: output, start and end within 16 KB
        You-)Agent: a message sent while it works waits for the next step
    end
    Agent-->>App: Done, with the answer and its cost
```

Next to `bash`, the model has `search` for the project index, `remember` for notes that help the next sessions,
`process` for servers in the background, and `agent` for subchats. The prompt lists skills, files with the
know-how for one kind of work, and the model reads one only when a task needs it.

### Under the hood

- **Output goes to a file, never a pipe.** A command that leaves a process behind cannot hang the agent, and the
  full log is always kept. The model reads the start and the end, where the summary and the errors are.
- **Parallel only when it is safe.** Each `bash` command is checked before it runs. Only known reading programs,
  with nothing redirected and nothing sent to the background, run side by side.
- **A project index with no AI.** Files are cut into chunks by symbol without a parser. Imports, links and the text
  of PDF, Word, PowerPoint and spreadsheets go into one SQLite file that updates only what changed. Search splits a
  question into queries, ranks them with BM25, and follows the code graph two steps when hits are few.
- **A cache that is planned.** The system prompt is cached for an hour and the conversation rolls with each turn,
  so every turn pays full price only for what is new.
- **Resilient by design.** Requests retry from 1 to 16 seconds and honour the provider's `retry-after`. A refused
  transcript edit rolls back to the last good version. Even an internal error ends the task cleanly.
- **Smooth to watch.** Events reach the window in batches, so fast streaming costs one redraw, not one per word.
  Code colours, Mermaid diagrams and formulas are all drawn in Rust.
- **Safe pictures.** A picture in a reply can come from the web, but never from your computer or your local network.

Commands run directly on your machine with your own permissions, so Codez can use every tool you can. Work in a
folder under version control, and every change is easy to review and undo.

### Where your data is

Everything is in `.codez` in your home folder, except the API keys.

The index of a project is the exception: it is kept in a `.codez` folder inside that project, with a `.gitignore` that keeps it out of git. It holds `index.db` (SQLite), the text of the project's documents in `docs/`, and `library.txt` if you list folders outside the project to search too. You can delete `index.db` and `docs/` at any time, and Codez builds them again. The [wiki](https://github.com/GtechGovind/codez/wiki/Project-Index) has the details.

| File | Content |
|---|---|
| `settings.json` | Model, endpoint and limits |
| `window.json` | Theme, text size and panes |
| `sessions/<id>/session.json` | Title, folder, dates and usage |
| `sessions/<id>/transcript.json` | The messages |
| `sessions/<id>/outputs/` | The full output of every command |
| `sessions/<id>/attachments/` | The pictures and PDFs you sent |
| `catalog/<name>/skill.md` | The skills: the built-in ones, and any you add |

## Build it yourself

You need [Rust](https://rustup.rs) 1.100.1 or newer, and on Windows also Git for Windows.

```bash
cargo run --release -p codez-app     # the app; the first build takes a while
cargo test --workspace               # needs no key and costs nothing
```

| Installer | Command |
|---|---|
| macOS | `DMG=1 scripts/mac-app.sh` |
| Linux, on any computer with Docker | `scripts/linux-app.sh` |
| Windows | [`windows.yml`](.github/workflows/windows.yml) shows the steps |

GitHub builds and tests all three for every pull request, and puts the installers on the release of a tag.

There is also a small chat for the terminal. It takes the key from a variable such as `OPENAI_API_KEY`:

```bash
cargo run -p codez-backend --example chat -- gpt-6-sol
```

<details>
<summary>Good to know on a Mac</summary>

- **macOS asks once after every build whether Codez may use your key.** Without a developer certificate, macOS takes
  each build for a new program. It asks when you send the first message. Choose **Always Allow**. If you have a
  certificate, put its name in `CODEZ_SIGN_IDENTITY` when you run `mac-app.sh`.
- **macOS can also ask for folders**, such as Documents, in the name of Codez, because Codez runs the commands.
- **Commands find the same programs as your terminal.** At the start Codez asks your login shell for its `PATH`,
  for at most 3 seconds. It takes over no other variables.

</details>

## The code

| Folder | Content |
|---|---|
| [`backend/`](backend) | The agent as a library with no user interface: loop, sessions, providers, tools, project index |
| [`frontend/`](frontend) | The window, built with [GPUI](https://gpui.rs). It only shows what the backend does |
| [`.context/`](.context/README.md) | The domain model, the architecture, and a story with its tests for every feature |
| [`scripts/`](scripts) | The installers |
| [`.github/workflows/`](.github/workflows) | Tests and builds for macOS, Linux and Windows |

## Community

- **Questions and ideas:** [Discussions](https://github.com/GtechGovind/codez/discussions)
- **Bugs and requests:** [Issues](https://github.com/GtechGovind/codez/issues/new/choose). [Good first issues](https://github.com/GtechGovind/codez/labels/good%20first%20issue) are a nice place to start.
- **Code:** pull requests are welcome, small ones too. [CONTRIBUTING.md](CONTRIBUTING.md) shows how to start, and the
  [architecture](.context/frontend/architecture.md) how the parts fit together.

[![Star history](https://api.star-history.com/svg?repos=GtechGovind/codez&type=Date)](https://star-history.com/#GtechGovind/codez&Date)

## License

[MIT](LICENSE). The fonts in `frontend/assets/fonts/` are under the SIL Open Font License, with their license files
next to them.

---

<div align="center">

**Give it a task you have been putting off.** [Download Codez](https://github.com/GtechGovind/codez/releases/latest), and if it helps you, leave a ⭐.

</div>
