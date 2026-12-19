# Story F20: Collapse subchats

**As a** user, **I want** to fold the subchats under a chat, **so that** a chat with many helpers does not fill
the sidebar, and I still see that they are there.

**GPUI:** the arrow is `ui::Chevron` in a small button on the row; its click stops before the row's click. The
folded chats are a `Global` (`sidebar::subchats::Folded`), so that ⌘↑/⌘↓ in `AppState` can read it.

**Backend:** none. A subchat is a session with a `parent` (story F17). The folded state lives only as long as
the app runs.

## Acceptance criteria

- **AC1** A chat with subchats has an arrow on its row: down while they show, right while they are folded. It is
  seen while the mouse is on the row, and always while they are folded.
- **AC2** A click on the arrow folds the subchats, or shows them again, and does not open the chat.
- **AC3** A folded chat shows how many subchats it has, such as `3`, and a working dot if one of them works.
- **AC4** All chats show their subchats until the user folds them. The choice is kept per chat while the app runs.
- **AC5** Opening a chat shows its subchats. Opening a subchat shows its parent's subchats, so the open row
  always shows; if its parent is folded afterwards, the open subchat stays.
- **AC6** ⌘↑/⌘↓ pass folded subchats by.
- **AC7** The sidebar has no keyboard focus on rows, so Left and Right do not fold (nothing to do).

## Test cases

| TC | AC | Steps | Expected | Test |
|---|---|---|---|---|
| 1 | 2 | Fold a chat with 2 subchats, then open it | They hide, then show again | `a_click_folds_the_subchats_and_a_second_opens_them` |
| 2 | 1, 2, 3 | Fold a chat in the sidebar | Its rows go, the row shows `2 ›` | `folding_a_chat_hides_its_subchats` |
| 3 | 5 | Open a folded chat, or one of its subchats | Its subchats show | `opening_a_chat_or_its_subchat_opens_its_subchats` |
| 4 | 5 | Fold the parent of the open subchat | The open subchat stays | `the_open_subchat_stays_when_its_parent_folds` |
| 5 | 6 | ⌘↓ on a folded chat | The next chat opens, not its subchat | `the_keys_pass_folded_subchats_by` |
| 6 | 3 | A subchat in the archive | It is not counted | `the_count_leaves_the_archive_out` |
| 7 | 1 | Hover a chat with subchats, in light and dark | The arrow shows and the row does not move | manual |

**Code:** `frontend/src/features/sidebar/subchats.rs`, `frontend/src/features/sidebar/session_row.rs`,
`frontend/src/features/sidebar/mod.rs`, `frontend/src/app.rs` (`step_session`)

**Status:** Done, in PR #83; manual TC left
