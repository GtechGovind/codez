---
name: project-search
description: Use when the task needs the project's documents (PDF, Word, PowerPoint, spreadsheets), shared folders of documents, or answers backed by evidence from the code or the documents.
---

# Searching the project and its documents

The index covers the code and the documents of the folder. It is brought up to date before each `search`.

1. Search with a few short queries at once: names, words or paths. Hits come as `path:START-END`, best first, grouped by folder. When there are few hits, related files follow: what imports or calls them, and documents that name them.
2. Documents are read as Markdown into `.codez/docs/<path>.md`: PDF with `## Page N`, Word (`.docx`) with its own headings, PowerPoint (`.pptx`) with `## Slide N`, spreadsheets (`.xlsx`, `.xlsm`, `.xls`, `.ods`) with `## Sheet: NAME`. A hit in a document carries a quote of the line that matched. Read around it with `sed -n START,ENDp` on the path that search gives, never the original file.
3. A large document is read in the background: if it is not found yet, search again a little later. A scanned PDF without text cannot be searched: say so.
4. Shared documents outside the project: when the user asks to use a folder of them, add its path (absolute, or relative to the project), one per line, to `.codez/library.txt` in the project (`#` starts a comment), then search again. Its files are named `@FOLDER/…` in the results, and search gives the path to read.
5. Notes kept with `remember` lift the code of their folder in the ranking, so keep one line about each folder you understood.
6. Evidence: cite `path:line` for code, and the page, slide or sheet for a document, with the quote when it helps. In a reply, a `path:line` inside the folder opens the file at that line. If nothing was found, say so instead of guessing.
