# Build from source

You need [Rust](https://rustup.rs). `rust-toolchain.toml` picks the right version. On Windows you also need
[Git for Windows](https://git-scm.com/download/win).

```bash
git clone https://github.com/GtechGovind/codez
cd codez
cargo run --release -p codez-app     # the app; the first build takes a while
cargo test --workspace               # needs no key and costs nothing
```

## Installers

| Installer | Command |
|---|---|
| macOS | `DMG=1 scripts/mac-app.sh` |
| Linux, on any computer with Docker | `scripts/linux-app.sh` |
| Windows | `.github/workflows/windows.yml` shows the steps |

## The terminal chat

There is also a small chat for the terminal. It takes the key from a variable such as `OPENAI_API_KEY`:

```bash
cargo run -p codez-backend --example chat -- gpt-6-sol
cargo run -p codez-backend --example bash -- "ls -la"   # only the bash tool, no AI
```

To see what the agent gets from the project index, build the index of a folder and search it:

```bash
cargo run --release -p codez-backend --example index -- path/to/folder "first query" "second query"
```

## Measure the numbers

```bash
cargo run --release -p codez-backend --example numbers
```

It prints the context size, the time per turn, how long output is cut, and the cost per model. It uses a fake AI,
so it needs no key.

The cost there is of a made-up task of 30 turns. To measure the sessions on your computer instead, subchats included:

```bash
cargo run --release -p codez-backend --example replay
```

It builds each request of each session again, and prints what was sent, what would be sent with older outputs
shortened, and the tokens that the provider counted. It reads `~/.codez/sessions` and sends nothing.
