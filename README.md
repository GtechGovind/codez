<div align="center">

<img src="frontend/assets/icons/Codez.png" width="96" alt="">

# Codez

### The coding agent that respects your context, your wallet and your machine.

Native Rust. GPU-rendered. One tool. Any model. **908 tokens of overhead.**

[![Release](https://img.shields.io/github/v/release/GtechGovind/codez)](https://github.com/GtechGovind/codez/releases/latest)
[![macOS](https://github.com/GtechGovind/codez/actions/workflows/macos.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/macos.yml)
[![Windows](https://github.com/GtechGovind/codez/actions/workflows/windows.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/windows.yml)
[![Linux](https://github.com/GtechGovind/codez/actions/workflows/linux.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/linux.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```bash
curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
```

**macOS and Linux in one line, or [download the installer](https://github.com/GtechGovind/codez/releases/latest) for macOS, Windows or Linux**

[Website](https://gtechgovind.github.io/codez/) · [Wiki](https://github.com/GtechGovind/codez/wiki) · [Discussions](https://github.com/GtechGovind/codez/discussions) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

</div>

![Codez gets the task to run the tests, runs them in its terminal, and explains the result](docs/images/demo.gif)

**Describe the task. Watch it ship.** Codez explores your code, writes the change, runs your build and your tests, reads
the errors and fixes them, in one autonomous loop. Every command streams live into a terminal beside the chat, so you
always see exactly what happens.

## Why Codez

| | |
|---|---|
| **🪶 A featherweight context** | The whole system prompt and tool schema are 908 tokens. More than 99.9% of a 1M window is left for your code. |
| **💸 Engineered for low cost** | Prompt caching on every turn cuts a 30-turn task from $5.38 to $0.81 at list prices. Live cost for every session, day and model. |
| **⚡ Native speed** | Pure Rust, rendered on the GPU. No Electron, no browser engine. The agent loop adds 2.7 ms to a turn. |
| **🔓 Zero lock-in** | Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, Ollama or your own endpoint. Switch models in the middle of a session. |
| **🔐 Local first** | No account, no middleman. Requests go straight to your provider, keys stay in your system's credential store, and sessions are plain JSON on your disk. |
| **🧠 A context that edits itself** | The transcript is a file. The agent can prune its own memory during a long task, and a refused edit rolls back by itself. |
| **🛡️ Output that never floods** | A command can print 100 MB. The model sees the 40 KB that matter, and the full log is one click away. |

**And it can be free.** Point Codez at a local model with Ollama, and your code never leaves your computer.

![Codez in its dark theme: the chat on the left, the terminal on the right](docs/images/session-dark.png)

## The numbers

Measured on 17 December 2026 with version 0.0.1 on a Mac with an M5 processor and 32 GB.

| What | Result |
|---|---|
| Sent to the model before your message: prompt and tool | **908 tokens** (3.7 KB), 0.09% of a window of 1 million |
| Time Codez adds to a turn, starting `bash` included | **2.7 ms**, average of 200 turns |
| A command that prints 100 MB | **40 KB** reach the model. All of it stays in a file |
| Memory with the app open | **288 MB** |
| Download | **28 MB** on a Mac, **20 MB** on Windows, **24 MB** on Linux |
| Automatic tests | **231**, none needs a key or costs money |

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

- **Live terminal.** Follow builds and tests as they run. Each command is a card with its time and output. Fold it, copy it, or read the files it wrote.
- **Rich answers.** Markdown, code in colours, diffs, Mermaid diagrams, and pictures from the project or the web.
- **Sessions by folder.** Rename, pin, duplicate, archive, search, and copy as Markdown. Several can work at once.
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

The first start of a downloaded installer takes one extra click:

- **macOS:** open Codez once, then choose **Open Anyway** in System Settings, under Privacy & Security.
- **Windows:** choose **More info**, then **Run anyway**.

`SHA256SUMS.txt` in the release has the checksum of each file.

Then add the key of a provider or choose Ollama, pick a folder, and give Codez its first task. That is the whole setup.

## How it works

```mermaid
flowchart LR
    You -->|task| Loop
    Loop -->|transcript| AI
    AI -->|commands| Bash
    Bash -->|output| Loop
    AI -->|answer| You
```

Radically simple by design. One loop and one tool, in a backend of about 2,600 lines that you can read in an evening:

1. The transcript goes to the model, and the reply streams in.
2. If the reply asks for commands, Codez runs them in your folder and adds the output to the transcript.
3. A reply without commands is the answer, and the task ends.

Commands run directly on your machine with your own permissions, so Codez can use every tool you can. Work in a
folder under version control, and every change is easy to review and undo.

The model can edit its own transcript to drop what it no longer needs. If a provider refuses an edit, Codez goes
back to the last good version.

### Where your data is

Everything is in `.codez` in your home folder, except the API keys.

The index of a project is the exception: it is kept in a `.codez` folder inside that project, with a `.gitignore` that keeps it out of git. You can delete it at any time, and Codez builds it again.

| File | Content |
|---|---|
| `settings.json` | Model, endpoint and limits |
| `window.json` | Theme, text size and panes |
| `sessions/<id>/session.json` | Title, folder, dates and usage |
| `sessions/<id>/transcript.json` | The messages |
| `sessions/<id>/outputs/` | The full output of every command |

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
| [`backend/`](backend) | The agent as a library with no user interface: loop, sessions, providers, the `bash` tool |
| [`frontend/`](frontend) | The window, built with [GPUI](https://gpui.rs). It only shows what the backend does |
| [`.context/`](.context/README.md) | The domain model, the architecture, and a story with its tests for every feature |
| [`scripts/`](scripts) | The installers |
| [`.github/workflows/`](.github/workflows) | Tests and builds for macOS, Linux and Windows |

Pull requests are welcome, small ones too. [CONTRIBUTING.md](CONTRIBUTING.md) shows how to start, and the
[architecture](.context/frontend/architecture.md) how the parts fit together.

## License

[MIT](LICENSE). The fonts in `frontend/assets/fonts/` are under the SIL Open Font License, with their license files
next to them.

---

<div align="center">

**Give it a task you have been putting off.** [Download Codez](https://github.com/GtechGovind/codez/releases/latest), and if it helps you, leave a ⭐.

</div>
