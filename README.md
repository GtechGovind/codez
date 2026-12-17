# Codez

A desktop coding agent, all in Rust. It follows the idea of
[Microsoft FreeHand](https://github.com/microsoft/FreeHand): one loop, one `bash` tool, and a context
the AI can edit. It works with Claude, GPT, Gemini and other AI providers.

> **No sandbox.** Commands run with your permissions and nothing asks first.

The backend and the window are built. What each part must do is in
[.context](.context/README.md): the domain model and the stories.

## Try it

It runs on Windows and macOS. You need [Rust](https://rustup.rs) and, on Windows,
[Git for Windows](https://git-scm.com/download/win). `rust-toolchain.toml` makes rustup use Rust 1.100.1,
which GPUI Kit needs. Without rustup, for example with `brew install rust`, use 1.100.1 or newer.

```
cargo run --release -p codez-app            # the window; the first build takes a while
```

To try the window with other data, set `CODEZ_HOME` to an empty folder first.

### On a Mac

```
scripts/mac-app.sh          # builds target/release/Codez.app; arguments go to cargo, such as --offline
```

Drag `Codez.app` to your Applications folder and open it like any app. It needs macOS 12 or newer. It is
signed only for the Mac that built it, so on another Mac build it there.

- **macOS asks once after every build whether Codez may use your key.** The app has no developer certificate,
  so macOS knows it by its exact content, and a new build is a stranger. It asks when you send the first
  message, not at the start. Type the password of your Mac and choose **Always Allow**. It then stays quiet
  until the next build. With **Deny** the task ends with an error, and the key is not lost.
  With an Apple Development certificate it should not ask after a build: put the name of the certificate in
  `CODEZ_SIGN_IDENTITY` when you run `mac-app.sh`. This was not tried yet.
- **macOS can also ask for your folders again**, such as Documents or Desktop, when a command first uses
  them. It asks in the name of Codez, because Codez runs the command.
- **Commands find the same programs as in your terminal.** An app opened from the Finder gets a short
  `PATH`, without Homebrew, `cargo` or `node`. So at the start Codez asks your login shell for its `PATH`.
  It waits at most 3 seconds: if your profile is slower, Codez keeps the short one. Other variables from your
  profile, such as `ANTHROPIC_API_KEY`, are not taken over. Save the key in the settings instead.

### In the terminal

Without the window, there is a small chat in the terminal.

Set the key of your provider (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, ...), go to a
project folder, and start the chat:

```
cargo run -p codez-backend --example chat   # claude-opus-5-5
cargo run -p codez-backend --example chat -- gpt-6-sol
cargo run -p codez-backend --example bash -- "ls -la"   # only the bash tool, no AI
cargo test                                  # needs no key and costs nothing
```

## How one task flows

```
Backend::send          backend.rs    starts the task, returns a channel of events
└─ run_task            agent.rs      the loop:
   1. session.save     session/      write to disk, take in an edit of the transcript
   2. ai.send          llm/          send the transcript, stream the reply
   3. tools.run        tools/        run the commands, add their output
   4. no commands?     agent.rs      then this was the final answer, else back to 1
```

## Structure

```
Codez/
├─ .context/             domain model and stories
├─ frontend/             the window, see .context/frontend/architecture.md
├─ scripts/              mac-app.sh builds Codez.app, mac-icon.sh draws its icon
└─ backend/              the agent as a library, with no user interface
   ├─ prompt.md          what the AI is told
   ├─ src/
   │  ├─ lib.rs          list of modules
   │  ├─ backend.rs      Backend: the one object the window uses
   │  ├─ agent.rs        the loop
   │  ├─ domain/         plain data: Message, Event, SessionInfo, Settings, Usage
   │  ├─ llm/            client.rs (all AI providers), pricing.rs (cost per model)
   │  ├─ tools/          mod.rs (list of tools), bash.rs
   │  ├─ session/        store.rs (create, list, open), transcript.rs (messages, edits, rollback)
   │  ├─ keys.rs         API keys in the operating system's credential store
   │  └─ files.rs        read and write JSON files
   ├─ examples/          chat and bash, to try it by hand
   └─ tests/             one file per story, with a fake AI in support/
```

The frontend depends on the backend, never the other way around. A new tool is one file in `tools/`.

## Where data is

Everything is in `.codez` in your home folder, except API keys.

| File | Content |
|---|---|
| `settings.json` | model, endpoint, limits; see `backend/src/domain/settings.rs` |
| `window.json` | what only the window remembers: theme, text size, panes |
| `sessions/<id>/session.json` | title, folder, dates, usage |
| `sessions/<id>/transcript.json` | the messages; you and the AI may edit it |
| `sessions/<id>/last_good.json` | the version to go back to if an edit is refused |
| `sessions/<id>/outputs/` | the full output of every command |

## License

The code is under the [MIT license](LICENSE). The fonts in `frontend/assets/fonts/` are under the SIL Open
Font License; their license files are next to them.
