# Sessions and the transcript

## Sessions

A **session** is one conversation about one project folder. The sidebar groups sessions by folder.

- **New session:** <kbd>⌘</kbd> <kbd>N</kbd>, or the pencil next to the logo.
- **Switch:** <kbd>⌘</kbd> <kbd>↑</kbd> and <kbd>⌘</kbd> <kbd>↓</kbd>, or search with <kbd>⌘</kbd> <kbd>K</kbd>.
- **Rename** with <kbd>F2</kbd>. **Pin**, **duplicate**, **archive**, **delete**, or **copy as Markdown** from the
  menu of the session.
- **Find** text in the open session with <kbd>⌘</kbd> <kbd>F</kbd>.

Several sessions can work at once. Each one shows whether it is running, done, stopped or failed.

## The terminal pane

Every command the model runs is a card with its time and output. Fold it, copy it, or open the files it wrote.
Show or hide the pane with <kbd>⌘</kbd> <kbd>J</kbd>.

The model sees at most a set amount of each command's output (40,000 bytes by default). The full output is always
kept in a file, so nothing is lost.

## The transcript

The **transcript** is the list of messages the model gets: yours, its replies, and the output of each command.
Nothing else is sent.

- The **context ring** next to the model shows how full the model's window is.
- **Edit transcript** (<kbd>⌘</kbd> <kbd>E</kbd>) shows exactly what the model gets. You can remove what it no
  longer needs, to save context and cost.
- The model can edit its own transcript too. If a provider refuses an edit, Codez goes back to the last good
  version.

## Usage

The **Usage** page shows cost, tokens, cache share and commands, by day and by model.
