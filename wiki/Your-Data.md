# Your data

Everything is in `.codez` in your home folder, except the API keys and the index of each project.

| File | Content |
|---|---|
| `settings.json` | Model, custom providers, chosen models and limits |
| `models.json` | The models that each provider offered last |
| `window.json` | Theme, text size and panes |
| `sessions/<id>/session.json` | Title, folder, dates and usage |
| `sessions/<id>/transcript.json` | The messages |
| `sessions/<id>/outputs/` | The full output of every command |
| `sessions/<id>/attachments/` | The pictures and PDFs you sent |
| `catalog/<name>/skill.md` | The skills: the built-in ones, and any you add |

The settings and sessions are plain JSON, so you can read, back up, or move them with any tool.

## In each project

The index of a project is kept in a `.codez` folder inside that project, with a `.gitignore` that keeps it out of
git. See [The project index](Project-Index).

| File | Content |
|---|---|
| `index.db` | The index, a SQLite file |
| `docs/` | The text of the PDF, Word, PowerPoint and spreadsheet files of the project |
| `library.txt` | Folders outside the project to search too, if you write this file |
| `catalog/<name>/skill.md` | Skills of this project, if you add any |

You can delete `index.db` and `docs/` at any time, and Codez builds them again.

## API keys

Keys are kept in the credential store of your system, such as the Keychain on macOS and the Credential Manager on
Windows. Codez never writes them to a file.

## What leaves your computer

Only what a session sends to the AI provider you choose: the transcript, with the pictures, files and pages you
added to your messages. With a local model in Ollama, nothing
leaves your computer at all.

## Another data folder

Set the variable `CODEZ_HOME` to a folder before you start Codez, and it keeps everything there instead. This is
handy to try things with fresh data.
