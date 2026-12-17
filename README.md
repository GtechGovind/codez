<div align="center">

<img src="frontend/assets/icons/Codez.png" width="96" alt="">

# Codez

**A fast desktop coding agent, written in Rust. Your keys, your models, your machine.**

[![Release](https://img.shields.io/github/v/release/GtechGovind/codez)](https://github.com/GtechGovind/codez/releases/latest)
[![Windows](https://github.com/GtechGovind/codez/actions/workflows/windows.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/windows.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Download](#install) · [Numbers](#the-numbers) · [How it works](#how-it-works) · [Build it](#build-it-yourself)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/session-dark.png">
  <img src="docs/images/session-light.png" alt="A session in Codez: the chat on the left, the terminal with its commands on the right">
</picture>

Give Codez a folder and a task. It reads, writes, builds and tests with `bash` until the task is done, and you
watch every command as it runs. There is no account and no server of ours in between: Codez talks straight to the
AI provider you choose, or to a model on your own computer.

## Why Codez

- **You are in control.** Your own API keys, kept in the credential store of your system. Every session is plain
  JSON in your home folder, and you or the AI can edit what the model sees.
- **Little context.** One tool and a short prompt: 908 tokens before your message. The rest of the window is yours.
- **Low cost.** The conversation is cached at the provider, long output is cut before it reaches the model, and the
  cost of each session is always on screen.
- **Fast.** A native window in Rust, drawn on the GPU. No browser inside.
- **Any model.** Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, local models with Ollama, or your own
  endpoint. Switch in the middle of a session, and choose how much the model thinks.

## The numbers

Measured on 17 December 2026 with version 0.0.1 on a Mac with an M5 processor and 32 GB.

| What | Result |
|---|---|
| Sent to the model before your message: prompt and tool | **908 tokens** (3.7 KB), 0.09% of a window of 1 million |
| Time Codez adds to a turn, starting `bash` included | **2.7 ms**, average of 200 turns |
| A command that prints 100 MB | **40 KB** reach the model. All of it stays in a file |
| Memory with the app open | **288 MB** |
| Download | **@MAC@** on a Mac, **@WIN@** on Windows, **@LINUX@** on Linux |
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

## What it can do

- **Live terminal.** Each command is a card with its time and output. Fold it, copy it, or read the files it wrote.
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

Get the installer from the [latest release](https://github.com/GtechGovind/codez/releases/latest).

| System | File | Needs |
|---|---|---|
| macOS | `Codez-…-macos-arm64.dmg` | macOS 12 or newer, Apple silicon |
| Windows | `Codez-…-windows-x86_64-Setup.exe` | [Git for Windows](https://git-scm.com/download/win) |
| Debian, Ubuntu | `Codez-…-linux-x86_64.deb` | Ubuntu 22.04, Debian 12 or newer, Vulkan |
| Other Linux | `Codez-…-linux-x86_64.tar.gz` | glibc 2.35 or newer, Vulkan |

The first start takes one extra click:

- **macOS:** open Codez once, then choose **Open Anyway** in System Settings, under Privacy & Security.
- **Windows:** choose **More info**, then **Run anyway**.

`SHA256SUMS.txt` in the release has the checksum of each file.

Then start Codez, add the key of a provider or choose Ollama, and pick a folder.

## How it works

```mermaid
flowchart LR
    You -->|task| Loop
    Loop -->|transcript| AI
    AI -->|commands| Bash
    Bash -->|output| Loop
    AI -->|answer| You
```

One loop and one tool:

1. The transcript goes to the model, and the reply streams in.
2. If the reply asks for commands, Codez runs them in your folder and adds the output to the transcript.
3. A reply without commands is the answer, and the task ends.

Commands run directly on your machine with your own permissions, so Codez can use every tool you can. Work in a
folder under version control, and every change is easy to review and undo.

The model can edit its own transcript to drop what it no longer needs. If a provider refuses an edit, Codez goes
back to the last good version.

### Where your data is

Everything is in `.codez` in your home folder, except the API keys.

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

Start with the [architecture](.context/frontend/architecture.md). Before a pull request, run
`cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.

## License

[MIT](LICENSE). The fonts in `frontend/assets/fonts/` are under the SIL Open Font License, with their license files
next to them.
