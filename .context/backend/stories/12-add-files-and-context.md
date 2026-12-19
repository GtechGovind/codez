# Story 12: Add files and context to my message

**As a** user, **I want** to point the agent at files, folders, pages and long text right from the message box,
**so that** it starts from the right place instead of searching, and I do not have to copy and paste by hand.

**Today:** the message box is plain text. I can type a path and hope the agent finds it. There is no `@`, no
button to add a file, dropping a file does nothing, and a long paste fills the box. Pictures are story 11.

## Acceptance criteria

- **AC1** Typing `@` opens a list of the project's files and folders that narrows as I type (fuzzy, like the
  palette). Files the project ignores (`.gitignore`) are left out, and files made since show up. Enter or Tab
  picks one, Esc closes the list (it does not stop the task). With no file that fits, Enter sends.
- **AC2** A pick keeps `@name` in my sentence and adds the file as a chip, its path on hover (a long path is cut
  at the start, so the name shows). Backspace at the start of the text takes out the last chip.
- **AC3** A + button in the bar opens the system file picker. Dropping files or folders on the chat adds them
  too. A file inside the project shows its path from the project folder; a file outside it shows its full path.
- **AC4** When I send, a text file is sent with what it holds at that moment. Over 2,000 lines, the start is sent
  and the AI is told how to read the rest with its tools. A folder is sent as its tree, two levels deep.
- **AC5** A PDF is sent as a document to models that read PDFs, and refused with a short line for the others.
  Other binary files are refused with a short line.
- **AC6** Pasting more than 30 lines makes a chip "Pasted text · 240 lines" instead of filling the box. A click
  shows the text, and it can be turned back into plain text.
- **AC7** A link pasted on its own can be turned into a chip with "Add page". When I send, the page is fetched
  and sent as text. A page that cannot be fetched says why, and the message is not sent until I remove it.
- **AC8** A file whose name looks like a secret (`.env`, `*.pem`, `id_rsa`, `*.key`) is not added until I
  confirm. Cancel is the default, so Return or Esc keeps it out.
- **AC9** The bar shows how much the chips add to the context. If they would fill more than a quarter of it, a
  warning shows before I send (F7).
- **AC10** My message in the chat shows the chips. A click on a file chip opens the file in its own app (a
  program is shown in its folder instead, so a click never runs it).
- **AC12** A file or picture shows as loading until it is checked, and Enter does not send without it. It
  lands in the session it was added to, even if I switch. If the message cannot be sent (such as a file that is
  gone), it goes back into the box with the reason, and the chat looks as before.
- **AC11** The transcript keeps what was sent with each chip, so later turns and an edit of the transcript
  (story 5) know what the AI saw. Chips I have not sent stay with their session.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | Type `@mai` in a project with `src/main.rs` and an ignored `target/` | `src/main.rs` first, nothing from `target/` | `at_lists_project_files` |
| 2 | 2 | Pick a file, then press Backspace at the start | A chip, then no chip | `backspace_at_the_start_takes_out_the_last_one` |
| 3 | 3 | Drop a file from inside and one from outside the project | Two chips, the right paths | manual |
| 4 | 4 | Send with a 5,000-line file | The start is sent, with a note on how to read the rest | `a_long_file_is_cut_with_a_note` |
| 5 | 4 | Send with a folder | Its tree, two levels deep | `a_folder_is_sent_as_its_tree` |
| 6 | 5 | Add a PDF with a model that reads them, then with one that does not | Sent; refused | `a_pdf_goes_to_models_that_read_it` |
| 7 | 6 | Paste 240 lines, then 2 | A chip with 240 lines, then plain text | `a_long_paste_becomes_a_chip` |
| 8 | 7 | A page's HTML; a page, a paste and a file sent to a fake AI | Clean text; each marked in the request | `a_page_becomes_text`, `files_pastes_and_pages_reach_the_ai_marked` |
| 8b | 7 | Add a page that is not there, press Enter | The chip is red, the message is held | `a_draft_waits_for_its_pages` |
| 9 | 8 | Drop `.env` | Asks first | `a_secret_asks_first` |
| 10 | 9 | Add files worth 30% of the context | The warning shows | manual |
| 11 | 4, 11 | Change a file after adding it, then send | The AI gets the new text, the transcript keeps it | `a_file_is_read_when_it_is_sent` |
| 11b | 4 | Send with a file that was deleted | Refused, the message goes back into the box | `a_file_that_is_gone_is_not_sent` |
| 11c | 12 | Send while a picture is still loading, then switch sessions | Not sent without it; it lands in its own session | `a_picture_that_loads_stays_in_its_session` |
| 11d | 12 | Send a message whose file is gone | Back in the box with the reason, chat as before | `a_message_that_cannot_be_sent_comes_back` |
| 11e | 3 | Add a 50 KB text file and a 20 KB PDF | Both are added | `a_long_file_is_cut_with_a_note` |
| 12 | 1–10 | Real model: "@src/main.rs what does this do?" | It answers without searching first | manual |

**Code:** `backend/src/attachments.rs`, `backend/src/llm/client.rs`, `frontend/src/features/session/attachments.rs`,
`frontend/src/features/session/attach_box.rs`

**Tests:** `backend/src/attachments.rs`, `backend/tests/attachments.rs`, `frontend/src/features/session/attachments.rs`,
`frontend/tests/attachments.rs`

**Issue:** [#19](https://github.com/GtechGovind/codez/issues/19)

**Status:** Done, manual TCs left
