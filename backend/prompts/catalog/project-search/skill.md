---
name: project-search
description: Use when the task needs the project's documents (PDF, Word, PowerPoint, spreadsheets), shared folders of documents, or answers backed by evidence from the code or the documents.
---

# Searching the project and its documents

The aim: answers that the user can check, found without reading everything. The index covers the code and the documents of the folder, and is brought up to date before each `search`.

- **Queries.** Several short ones at once work best: names, words or paths. Hits come as `path:START-END`, best first. When there are few, related files follow.
- **Documents** are kept as Markdown in `.codez/docs/<path>.md`, with `## Page N`, `## Slide N`, `## Sheet: NAME`, or Word's own headings. Read around a hit with `sed -n START,ENDp` on the path that search gives, as the original file is not text.
- **Not found yet?** A large document is read in the background, so search again a little later. A scanned PDF has no text to search: tell the user.
- **Folders outside the project** that the user wants to use: add each path as a line to `.codez/library.txt` (`#` starts a comment), then search again. Their files are named `@FOLDER/…`.
- **Notes** from `remember` lift their folder in the results.
- **Evidence.** Cite `path:line` for code, and the page, slide or sheet for a document, with a quote when it helps. If you found nothing, say so, as a guess would look like a fact.
