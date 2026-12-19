# Your data

Everything is in `.codez` in your home folder, except the API keys.

The index of a project is the exception: it is kept in a `.codez` folder inside that project, with a `.gitignore` that keeps it out of git. You can delete it at any time, and Codez builds it again.

| File | Content |
|---|---|
| `settings.json` | Model, endpoint and limits |
| `window.json` | Theme, text size and panes |
| `sessions/<id>/session.json` | Title, folder, dates and usage |
| `sessions/<id>/transcript.json` | The messages |
| `sessions/<id>/outputs/` | The full output of every command |
| `sessions/<id>/attachments/` | The pictures and PDFs you sent |

All files are plain JSON, so you can read, back up, or move them with any tool.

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
