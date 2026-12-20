# Contributing to Codez

Thank you for helping make Codez better. Bug reports, ideas, documentation and code are all welcome.

## Ways to help

- **Report a bug** or **ask for a feature** with the [issue forms](https://github.com/GtechGovind/codez/issues/new/choose).
- **Ask a question or share an idea** in [Discussions](https://github.com/GtechGovind/codez/discussions).
- **Improve the docs**: the [wiki](https://github.com/GtechGovind/codez/wiki) lives in [`wiki/`](wiki) and the
  website in [`docs/`](docs), so both change through pull requests like the code.
- **Write code**: issues labelled `good first issue` are a friendly start.
- **Sponsor** the project with the Sponsor button on the repository.

## Set up

You need [Rust](https://rustup.rs). `rust-toolchain.toml` picks the right version for you. On Windows you also need
[Git for Windows](https://git-scm.com/download/win).

```bash
git clone https://github.com/GtechGovind/codez
cd codez
cargo run -p codez-app        # the app
cargo test --workspace        # needs no key and costs nothing
```

To try the app with other data, set `CODEZ_HOME` to an empty folder first.

## How the project is organised

| Folder | Content |
|---|---|
| `backend/` | The agent as a library: loop, sessions, providers, tools, project index (`backend/src/project/`) |
| `frontend/` | The window, built with [GPUI](https://gpui.rs). It only shows what the backend does |
| `.context/` | The domain model, the architecture, and a story with its tests for every feature |
| `scripts/` | The installers |

The frontend depends on the backend, never the other way around. A new tool is one file in `backend/src/tools/`.
The system prompt is `backend/prompts/system_prompt.md`. A built-in skill is a folder with a `skill.md` in
`backend/prompts/catalog/`, listed in `backend/src/catalog.rs`.

## Making a change

1. **Start from a story.** Every feature has a story in `.context/` with acceptance criteria (AC) and test cases (TC).
   For a new feature, add or update the story first, so the change and its tests are clear before the code.
2. **Keep it simple.** Small, clear code over clever code. Name things with the words of
   [`.context/domain.md`](.context/domain.md).
3. **Test it.** Each TC names its automatic test. Tests use a fake AI, so they never need a key.
4. **Check it** before you open the pull request:

   ```bash
   cargo fmt
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

5. **Open a pull request** and fill in the template. Screenshots help for anything you can see.

## Commit messages

Write a short sentence that says what the change does for the user, for example
`Show the cost of each session in the sidebar`. Add more lines below it when the reason is not obvious.

## Releasing

1. Run `scripts/release.sh x.y.z`. It raises the version in `backend/Cargo.toml`, `frontend/Cargo.toml`,
   `Cargo.lock`, `CITATION.cff` and the site, moves the notes under `[Unreleased]` in `CHANGELOG.md` to
   `## [x.y.z] - date` with its compare link, checks the notes with `scripts/release-notes.sh`, and opens a pull
   request. The notes are always the same shape: [`.github/release-template.md`](.github/release-template.md)
   with the changelog section in it.
2. Merge it when the checks pass. The Tag workflow ([`.github/workflows/tag.yml`](.github/workflows/tag.yml)) then
   tags `vx.y.z` and starts the macOS, Windows and Linux builds, which put their installers and `SHA256SUMS.txt`
   on the release. Nothing else is done by hand.

## Code of conduct

Everyone who takes part agrees to the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

By contributing, you agree that your work is published under the [MIT license](LICENSE) of the project.
