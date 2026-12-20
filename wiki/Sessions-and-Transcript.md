# Sessions and the transcript

## Sessions

A **session** is one conversation about one project folder. The sidebar groups sessions by folder.

- **New session:** <kbd>⌘</kbd> <kbd>N</kbd>, or the pencil next to the logo.
- **Switch:** <kbd>⌘</kbd> <kbd>↑</kbd> and <kbd>⌘</kbd> <kbd>↓</kbd>, or search with <kbd>⌘</kbd> <kbd>K</kbd>.
- **Rename** with <kbd>F2</kbd>. **Pin**, **duplicate**, **archive**, **delete**, or **copy as Markdown** from the
  menu of the session.
- **Find** text in the open session with <kbd>⌘</kbd> <kbd>F</kbd>.

- **Select many:** <kbd>⌘</kbd>-click or <kbd>Shift</kbd>-click chats, or **Select…** in the menu of a chat, to
  archive or delete them together. <kbd>⌘</kbd> <kbd>A</kbd> selects every chat of the folder,
  <kbd>Backspace</kbd> asks to delete them, and <kbd>Esc</kbd> ends selecting. Archive has Undo.

Subchats are listed under the chat that started them. The chevron on a chat's row folds them, and then shows how
many there are. <kbd>⌘</kbd> <kbd>↑</kbd> and <kbd>⌘</kbd> <kbd>↓</kbd> pass folded subchats by, and opening a
chat shows its subchats again. Archiving or deleting a chat also archives or deletes its subchats.

Several sessions can work at once. Each one shows whether it is running, done or failed.

## Sending messages

- While a task runs, <kbd>Enter</kbd> adds a message that waits for the agent's next step. Click it to change it,
  or × to not send it. <kbd>Esc</kbd> stops the task.
- Add pictures, PDFs, files, folders, long pastes and links by dropping or pasting them. Type `@` to add a file of
  the folder.
- A failed task offers **Try again**, or **Open Settings** when the key is the problem. A stopped task can go on.
- Suggested follow-ups show after a finished task.

## The terminal pane

Every command the model runs is a card with its time and output. Fold it, copy it, or open the files it wrote.
Show or hide the pane with <kbd>⌘</kbd> <kbd>J</kbd>.

The model sees at most a set amount of each command's output (16,000 bytes by default). The full output is always
kept in a file, so nothing is lost.

## The transcript

The **transcript** is the list of messages the model gets: yours, its replies, and the output of each command.
Nothing else is sent.

- The **context ring** next to the model shows how full the model's window is.
- **Transcript** (<kbd>⌘</kbd> <kbd>E</kbd>) shows exactly what the model gets on its next turn. The page is
  read-only: to remove what the model no longer needs, click **Edit file**, change the file in your editor and save.
  You can't edit while Codez is working.
- The model can edit its own transcript too. If a provider refuses an edit, Codez goes back to the last good
  version.

## Usage

The **Usage** page shows tokens, cache share and commands, by day and by model, and what is left to use at providers that tell it.
