# Story F16: Select many sessions

**As a** user, **I want** to select several chats in the sidebar and archive or delete them in one go, **so that**
cleaning up a long list does not take one menu per chat.

**Design:** `.build/multi-select-sample.svg` (approved)

**GPUI:** the row's dot becomes a check; an action bar takes the place of the bottom bar of the sidebar; the
delete question is the dialog of F15.

**Backend:** archive and delete one session at a time (story 7). Deleting a chat deletes its subchats.

## Acceptance criteria

- **AC1** ⌘/Ctrl-click on a chat adds it to the selection, a second ⌘-click takes it out. Shift-click selects
  every chat between the last click and this one, in the order shown. Shift without a last click selects one.
- **AC2** A selected chat shows a check instead of its dot. Its subchats come along and are marked too.
- **AC3** A working chat cannot be selected. The click says why.
- **AC4** While something is selected, an action bar replaces the bottom bar: `N selected · Archive · Delete · ✕`.
- **AC5** Archive acts at once and shows a toast with Undo, which brings every chat back.
- **AC6** Delete asks once, counting chats and subchats: "Delete 2 chats? Their 1 subchat is deleted too", with
  the button "Delete 2". It starts at Cancel.
- **AC7** Esc or ✕ ends the selection. ⌘A selects all chats of the folder of the last click.
- **AC8** If some chats cannot be archived or deleted, the others are, and one toast names what failed.
- **AC9** The archive is a list of its own: a selection never mixes archived and normal chats.

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 1 | ⌘-click a chat twice | In, then out | `a_click_adds_a_chat_and_a_second_takes_it_out` |
| 2 | 2 | Select a chat with 2 subchats | All three are marked | `subchats_come_with_their_parent` |
| 3 | 1 | Click A, Shift-click D | A, B, C and D, in the order shown | `shift_picks_every_chat_between_in_the_order_shown` |
| 4 | 1 | Shift-click with no last click | Only that chat | `shift_without_a_last_click_picks_one` |
| 5 | 3 | ⌘-click a working chat | Refused | `a_working_chat_is_refused` |
| 6 | 7 | ⌘A after a click in folder B | Every chat of B, none of A | `select_all_takes_the_folder_of_the_last_click` |
| 7 | 9 | Select in the archive, then a normal chat | The selection starts again | `the_archive_is_a_list_of_its_own` |
| 8 | 6 | Delete 2 chats with 1 subchat | "Delete 2 chats? Their 1 subchat is deleted too", button "Delete 2" | `the_question_for_several_chats_counts_them` |
| 9 | 4, 5 | Select 3, Archive, Undo | Bar shows "3 selected"; they go, then come back | manual |
| 10 | 8 | Delete 3 while one file is locked | 2 go, a toast names the third | manual |
| 11 | 2, 4 | Compare with `.build/multi-select-sample.svg` | Same checks, bar and spacing | manual |

**Code:** `frontend/src/features/sidebar/selection.rs`, `frontend/src/features/sidebar/selecting.rs`,
`frontend/src/features/session_menu/delete.rs`, `frontend/src/app/session_actions.rs`

**Issue:** [#66](https://github.com/GtechGovind/codez/issues/66) (related: [#51](https://github.com/GtechGovind/codez/issues/51), [#52](https://github.com/GtechGovind/codez/issues/52))

**Status:** Done, in PR #83; manual TCs (9 to 11) left
