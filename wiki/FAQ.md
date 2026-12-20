# FAQ

### Is Codez free?

Yes. Codez is free and open source under the MIT license. You pay only your AI provider, and a local model in
Ollama costs nothing.

### Do I need an account?

No. Codez talks straight to the provider you choose, with your own key.

### Which model should I use?

Any model that is good at code and at using tools. Try a few: you can switch in the middle of a session with
<kbd>⌘</kbd> <kbd>M</kbd>, and the usage page shows what each one used.

### Does Codez ask before it runs a command?

No, commands run right away, so the agent can work without waiting for you. You see every command as it runs, and
<kbd>Esc</kbd> stops it. Work in a folder under version control, so every change is easy to review and undo.

### When does Codez ask me something?

Only for what is yours to decide: the plan of a large task, a feature you did not ask for, or a point where a wrong
guess would cost much. The question comes as a card with choices, the recommended one first, and the sidebar marks
the chat with "Question" until you answer. Click a choice or write your own answer.

### Can Codez use my tools, like `npm`, `cargo` or `docker`?

Yes. Commands run in `bash` with your permissions, and Codez takes the `PATH` of your login shell, so it finds the
same programs as your terminal.

### Can it read my PDFs and other documents?

Yes. PDF, Word, PowerPoint and spreadsheet files in the project are read as text into the project index, so the
agent finds them and quotes the page. Folders outside the project can be added in `.codez/library.txt`. A scanned
PDF without text is left out. See [The project index](Project-Index).

### Where is my data?

In `.codez` in your home folder, as plain JSON. Keys are in the credential store of your system. See
[Your data](Your-Data).

### macOS asks whether Codez may use my key

Choose **Always Allow**. It asks once for each new version, because the app is not signed with a developer
certificate.

### How can I help?

See [Contributing](Contributing). Bug reports, ideas and pull requests are all welcome.
