# Story 12: Add files and context to my message

**As a** user, **I want** to point the agent at files, folders, pages and long text right from the message box,
**so that** it starts from the right place instead of searching, and I do not have to copy and paste by hand.

**Today:** the message box is plain text. I can type a path and hope the agent finds it. There is no `@`, no
button to add a file, dropping a file does nothing, and a long paste fills the box. Pictures are story 11.

## Acceptance criteria

- **AC1** Typing `@` opens a list of the project's files and folders that narrows as I type (fuzzy, like the
  palette). Files the project ignores (`.gitignore`) are left out. Enter or Tab picks one, Esc closes the list.
- **AC2** A pick becomes a chip in the message: the name, and the folder on hover. Backspace on a chip takes it
  out whole.
- **AC3** A + button in the bar opens the system file picker. Dropping files or folders on the chat adds them
  too. A file inside the project becomes an `@` chip; a file outside it is added as a copy.
- **AC4** When I send, a text file is sent with what it holds at that moment. Over 2,000 lines, the start is sent
  and the AI is told how to read the rest with its tools. A folder is sent as its tree, two levels deep.
- **AC5** A PDF is sent as a document to models that read PDFs, and refused with a short line for the others.
  Other binary files are refused with a short line.
- **AC6** Pasting more than 30 lines makes a chip "Pasted text · 240 lines" instead of filling the box. A click
  shows the text, and it can be turned back into plain text.
- **AC7** A link pasted on its own can be turned into a chip with "Add page". When I send, the page is fetched
  and sent as text. A page that cannot be fetched says why, and the message is not sent until I remove it.
- **AC8** A file whose name looks like a secret (`.env`, `*.pem`, `id_rsa`, `*.key`) is not added until I
  confirm.
- **AC9** The bar shows how much the chips add to the context. If they would fill more than a quarter of it, a
  warning shows before I send (F7).
- **AC10** My message in the chat shows the chips. A click on a file chip opens it in the side panel (F6).
- **AC11** The transcript keeps what was sent with each chip, so later turns and an edit of the transcript
  (story 5) know what the AI saw. Chips I have not sent stay with their session.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Type `@mai` in a project with `src/main.rs` and an ignored `target/` | `src/main.rs` first, nothing from `target/` | `at_lists_project_files` |
| 2 | 2 | Pick a file, then press Backspace | A chip, then no chip | `a_chip_is_taken_out_whole` |
| 3 | 3 | Drop a file from inside and one from outside the project | An `@` chip and a copy | `dropped_files_become_chips` |
| 4 | 4 | Send with a 5,000-line file | The start is sent, with a note on how to read the rest | `a_long_file_is_cut_with_a_note` |
| 5 | 4 | Send with a folder | Its tree, two levels deep | `a_folder_is_sent_as_its_tree` |
| 6 | 5 | Add a PDF with a model that reads them, then with one that does not | Sent; refused | `a_pdf_goes_to_models_that_read_it` |
| 7 | 6 | Paste 240 lines | A chip with 240 lines | `a_long_paste_becomes_a_chip` |
| 8 | 7 | Add a page, fake web server, send | The page's text reaches the AI | `a_page_is_fetched_when_sent` |
| 9 | 8 | Drop `.env` | Asks first | `a_secret_asks_first` |
| 10 | 9 | Add files worth 30% of the context | The warning shows | `large_chips_warn_before_sending` |
| 11 | 11 | Send with a chip, reopen the session | The chip shows, the transcript has its content | `a_chip_stays_in_the_transcript` |
| 12 | 1–10 | Real model: "@src/main.rs what does this do?" | It answers without searching first | manual |

**Code:** `backend/src/domain/message.rs`, `backend/src/llm/client.rs`, `backend/src/backend.rs`,
`frontend/src/features/session/composer.rs`, `frontend/src/features/session/message.rs`

**Issue:** [#19](https://github.com/GtechGovind/codez/issues/19)

**Status:** To do
