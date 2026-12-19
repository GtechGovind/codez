# The project index

Every folder you open gets a small index, so the agent finds code and documents in one step instead of many
turns of `ls`, `cat` and `grep`. The index is built on your computer with no AI call, and it costs nothing.

## What it does

- **Builds once, then keeps up.** Opening a folder builds the index in the background. After that, only files
  that changed are read again. Nothing waits for it: while it is built, the agent uses `grep`.
- **Gives every session a map.** The prompt starts with a short map of the project: its folders, their main
  functions and types, and the notes the agent kept.
- **Searches by words and names.** The `search` tool takes a few short queries and returns `path:line`
  references grouped by folder, best first. Code whose comment has the words ranks higher, and so does code in a
  folder whose note has them.
- **Follows links.** Imports in Rust, JavaScript, TypeScript and Python, and file paths named in documents, link
  files to each other. When a search finds little, it adds what is linked to the hits, up to 2 steps away: the
  code that uses them, the code they use, and the documents that name their file.
- **Keeps notes.** After the agent understands a folder, it keeps one line about it with `remember`. The note is
  in the map of later sessions, and it is dropped when a file is added to the folder or removed from it.

## Documents

PDF, Word (`.docx`), PowerPoint (`.pptx`) and spreadsheets (`.xlsx`, `.xlsm`, `.xls`, `.ods`) in the project are
read as text, so the agent can find and quote them. The text of each one is kept as Markdown in
`.codez/docs/<path>.md`, with a heading for each page (`## Page 2`), slide (`## Slide 3`) or sheet
(`## Sheet: Costs`). A search hit in a document quotes the matching line, and the agent cites the file, the line
and the page.

- A scanned PDF without text is left out. Codez does not read pictures.
- Documents up to 50 MB are read, and at most 2,000 rows of each sheet.

## Library folders

To search folders outside the project too, such as shared specs or a handbook, list them in
`.codez/library.txt` inside the project, one per line. A path can be absolute or relative to the project, and a
line that starts with `#` is a comment:

```text
# Shared documents
/Users/me/Documents/Handbook
../specs
```

Their files are named after the folder, such as `@Handbook/oncall.md`. A folder that does not exist is skipped.

## Where it is

The index is `.codez/index.db` inside the project, a SQLite file. The folder has a `.gitignore` that keeps it out
of git. You can delete `.codez` at any time, and Codez builds it again. See [Your data](Your-Data).

Files ignored by `.gitignore`, binary files, lock files, files that look like secrets (such as `.env`) and code
files over 1 MB are not indexed.
