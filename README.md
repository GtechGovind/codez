<div align="center">

<img src="frontend/assets/icons/Codez.png" width="96" alt="">

# Codez

### The open source AI coding agent, as a fast native desktop app.

Native Rust · Any model · No account · Free with OpenRouter or Ollama

[![Release](https://img.shields.io/github/v/release/GtechGovind/codez)](https://github.com/GtechGovind/codez/releases/latest)
[![macOS](https://github.com/GtechGovind/codez/actions/workflows/macos.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/macos.yml)
[![Windows](https://github.com/GtechGovind/codez/actions/workflows/windows.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/windows.yml)
[![Linux](https://github.com/GtechGovind/codez/actions/workflows/linux.yml/badge.svg)](https://github.com/GtechGovind/codez/actions/workflows/linux.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Website](https://gtechgovind.github.io/codez/) · [Download](https://github.com/GtechGovind/codez/releases/latest) · [Wiki](https://github.com/GtechGovind/codez/wiki) · [Discussions](https://github.com/GtechGovind/codez/discussions) · [Changelog](CHANGELOG.md)

</div>

[![Watch: install Codez and set it up for free in 90 seconds](docs/media/codez-setup.jpg)](https://gtechgovind.github.io/codez/media/codez-setup.mp4)

<p align="center"><sub>▶ Install and set up Codez for free, in 90 seconds</sub></p>

## Install

Mac or Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/GtechGovind/codez/main/scripts/install.sh | bash
```

Windows, or an installer for any system: the [latest release](https://github.com/GtechGovind/codez/releases/latest).

Then pick a provider and paste its key (OpenRouter has free models), or choose Ollama to stay on your computer.
Choose a folder, and give Codez its first task.

<details>
<summary>Files, requirements and the first start</summary>

| System | File | Needs |
|---|---|---|
| macOS | `Codez-…-macos-arm64.dmg` | macOS 12 or newer, Apple silicon |
| Windows | `Codez-…-windows-x86_64-Setup.exe` | [Git for Windows](https://git-scm.com/download/win) |
| Debian, Ubuntu | `Codez-…-linux-x86_64.deb` | Ubuntu 24.04, Debian 13 or newer, Vulkan |
| Other Linux | `Codez-…-linux-x86_64.tar.gz` | glibc 2.35 or newer, a current Vulkan driver |

The installers are not signed yet ([#15](https://github.com/GtechGovind/codez/issues/15)). The one-line installer opens
straight away. A downloaded one takes one extra click the first time:

- **macOS:** open Codez once, then **Open Anyway** in System Settings › Privacy & Security, or run
  `xattr -dr com.apple.quarantine /Applications/Codez.app`.
- **Windows:** **More info**, then **Run anyway**.

`SHA256SUMS.txt` in each release has the checksums.

</details>

## What it does

Describe the task. Codez reads your code, makes the change, runs your build and tests, and fixes what fails, while
every command streams into a terminal beside the chat.

![Codez fixes failing tests with two subagents working at the same time, then runs all the tests again](docs/images/demo.gif)

- **Any model.** Anthropic, OpenAI, Gemini, Groq, xAI, DeepSeek, OpenRouter, Ollama, or any server that speaks
  OpenAI's format. Switch in the middle of a task.
- **Plans big tasks, asks only what matters.** A large task gets a plan you approve once. Questions come as a card
  with choices, the recommended one first, and the sidebar marks the chat until you answer.
- **Parallel work.** Up to 6 subchats split a big task, reads run 4 at a time, and dev servers keep running in the
  background.
- **Talk while it works.** A message sent during a task waits, and the agent reads it at its next step.
- **Knows your project, with no AI.** A local index of code and documents (PDF, Word, PowerPoint, spreadsheets) finds
  the right place in one step.
- **Small and cheap.** About 2,600 tokens before your message, and prompt caching on every turn: a 30-turn task with
  Claude Opus costs $0.81 instead of $5.38.
- **Local first.** No account and no server in between. Keys stay in your system's credential store, sessions are
  plain files on your disk.

![Codez in its dark theme: the chat on the left, the terminal on the right](docs/images/session-dark.png)

## The numbers

Measured on a Mac with an M5 and 32 GB. `cargo run --release -p codez-backend --example numbers` measures them again,
with a fake AI, so it needs no key.

| | |
|---|---|
| Sent before your message: prompt and all tools | **10.2 KB**, about 2,600 tokens |
| Time Codez adds to a turn | **2.7 ms** |
| A command that prints 100 MB | **16 KB** reach the model, the rest stays in a file |
| Download | **28 MB** macOS, **20 MB** Windows, **24 MB** Linux |
| Automatic tests | **590**, none needs a key |

| A task of 30 turns | With the cache | Without |
|---|---:|---:|
| Claude Opus 5.5 | **$0.81** | $5.38 |
| Claude Sonnet 5.5 | **$0.40** | $2.69 |
| GPT-6.2 Sol | **$0.40** | $2.69 |
| DeepSeek V4.1 Flash | **$0.02** | $0.20 |
| Free models on OpenRouter, or Ollama | **free** | free |

This task is made up: it starts at 10,000 tokens, and each turn reads 2,000 new ones and writes 300. Real tasks cost
more. A model that thinks writes 600 to 3,000 tokens a turn and reads them again on every later turn, a research
subchat takes 30 to 110 turns, and each subchat pays for its own. On providers other than Anthropic, older outputs
are sent shortened, which sent 38% less on 609 real requests. To measure your own sessions:
`cargo run --release -p codez-backend --example replay`.

How Codez differs from Claude Code, Codex, Cursor, Aider and opencode: [the comparison](https://gtechgovind.github.io/codez/compare.html).

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/architecture-dark.svg">
  <img src="docs/images/architecture-light.svg" alt="The architecture of Codez: the GPUI window calls the codez-backend library and shows its events. The backend runs the agent loop, schedules the tools, keeps the project index and the sessions, and talks to AI providers, Ollama, your machine and your disk.">
</picture>

Two Rust crates in one process. [`codez-backend`](backend) is the whole agent as a library: the loop, providers,
tools, sessions and project index. [`codez-app`](frontend) is the window, drawn on the GPU with GPUI, and only shows
what the backend reports. The model has six tools: `bash`, `search`, `remember`, `process`, `agent` for subchats, and
`ask` for questions. Know-how for one kind of work, such as planning or a commit, lives in skills that it reads only
when needed.

Commands run on your machine with your own permissions. Work in a folder under version control, so every change is
easy to review and undo. More in the [wiki](https://github.com/GtechGovind/codez/wiki/How-It-Works) and the
[task flow](.context/flow.md).

**Your data** is in `~/.codez`: settings, the sessions (`sessions/<id>/` with the transcript, command outputs,
attachments and the plan), and the skills in `catalog/`. A project's index is in `.codez/` inside the project, kept
out of git. API keys are in the system's credential store.

## Build it yourself

You need [Rust](https://rustup.rs) 1.100.1 or newer, and on Windows also Git for Windows.

```bash
cargo run --release -p codez-app     # the app
cargo test --workspace               # needs no key and costs nothing
```

Installers: `DMG=1 scripts/mac-app.sh` on a Mac, `scripts/linux-app.sh` for Linux (with Docker), and
[`windows.yml`](.github/workflows/windows.yml) for Windows. GitHub builds all three for every pull request.

| Folder | Content |
|---|---|
| [`backend/`](backend) | The agent as a library, with no user interface |
| [`frontend/`](frontend) | The window, built with [GPUI](https://gpui.rs) |
| [`.context/`](.context/README.md) | The domain, the architecture, and a story with its tests for every feature |
| [`wiki/`](wiki) | The source of the wiki |

## Community

Questions and ideas in [Discussions](https://github.com/GtechGovind/codez/discussions), bugs in
[Issues](https://github.com/GtechGovind/codez/issues/new/choose). Pull requests are welcome, small ones too:
[CONTRIBUTING.md](CONTRIBUTING.md) shows how to start.

[MIT](LICENSE). The fonts in `frontend/assets/fonts/` are under the SIL Open Font License.
