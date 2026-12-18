# Changelog

All notable changes to Codez are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- The agent knows your project: each folder gets a small index on disk, built with no AI and updated only for the
  files that change. Every session starts with a map of the project, and the agent finds code with the new
  `search` tool instead of exploring with `ls` and `cat`. What it learns about a folder it keeps with
  `remember`, for the next sessions.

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

[Unreleased]: https://github.com/GtechGovind/codez/compare/v0.0.1...HEAD
[0.0.1]: https://github.com/GtechGovind/codez/releases/tag/v0.0.1
