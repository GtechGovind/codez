# Getting started

## 1. Connect a model

On the first start, Codez asks for a model. Either:

- **Add an API key** for a provider such as OpenAI, Anthropic or Gemini. The key goes into the credential store of
  your system, never into a file.
- **Choose Ollama** to use a model on your own computer, with no key and no cost.

You can add more providers later in **Settings → Providers and keys**. See [Models and providers](Models-and-Providers).

## 2. Pick a folder

Choose the project folder Codez should work in. Commands run there with your own permissions, so a folder under
version control is a good idea: every change is easy to review and undo.

## 3. Give it a task

Type what you want, for example:

> Add a `--json` flag to the CLI that prints the result as JSON, with a test.

Press <kbd>Enter</kbd>. Codez sends the task to the model, and each command it runs appears as a card in the
terminal pane, with its time and output. Press <kbd>Esc</kbd> to stop at any moment.

You can give it more than words:

- **Pictures.** Paste a screenshot, or drop picture files on the window. Click a tile to see it large.
- **Files and folders.** Type `@` to pick a file or folder of the project, drop them on the window, or use the
  paperclip. A file is read when you send, so the model gets what it holds then. PDFs work with models that read
  them.
- **Long text and pages.** A long paste becomes a "Pasted text" chip. A link pasted on its own can be added as a
  page.

While it works, you can send another message. It waits above the box, and the model reads it at its next step
without stopping. Click it to change it, or × to take it back. <kbd>Esc</kbd> stops the task and puts waiting
messages back in the box.

## 4. Review the result

When the model replies without commands, the task is done. Look at the changes with `git diff`, or ask for more in
the same session.

## Tips

- <kbd>⌘</kbd> <kbd>K</kbd> (<kbd>Ctrl</kbd> <kbd>K</kbd> on Windows and Linux) opens search and every action.
- <kbd>⌘</kbd> <kbd>M</kbd> switches the model, also in the middle of a session.
- The ring next to the model shows how full the context is.
