# Acceptance results

What each milestone was asked to do, what was built for it, and how far each part was checked. The words mean the
same everywhere:

- **implemented**: written.
- **tested**: a named automated test passes (`cargo test --workspace`, `npm run test:ui`).
- **window**: run in the real desktop window on a sample client (read only) or a disposable copy, with a profile
  made for the run. The scripts and their results stay with the run, outside the repository.
- **game**: tried in the game. Only the owner does that. Nothing below is game-checked.

A count such as "7 of 7" is the checks of one window run.

## M4: search, dependencies, repair, compare, review, history

State on 2026-12-23: built and checked, not committed, not released. Gates on the tree: typecheck clean,
`npm run test:ui` 2,043 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo test --workspace`
3,434 pass, 0 fail, 231 not run (they need sample files).

### By workflow of the completion brief

| # | Asked | Built in | Tested | Window | What remains |
|---|---|---|---|---|---|
| 1 | "What uses this" covers files, texts and maps both ways and never calls a part answer whole | `src-tauri/src/checks/` (`graph.rs`, `files/uses.rs`, `maps.rs`, `used.rs`), `docs/DEPENDENCIES.md` written from the rules | `graph_tests.rs`, `files/uses_tests.rs`, `maps_tests.rs`, `used_tests.rs`, `relations_tests.rs`: every supported reference of the made-up client found, none added | 14 of 14 on the Episode 5 sample, read only | Unsupported: a cloak's cloth profile, a skill's effect and sound files, hair and face rows, texts that mention a record in words. Partial: costumes, a map's records. Blocked without a linked server folder: drops, a server's maps. Each is listed as such in the window and in the document |
| 2 | A removal or a new number is asked about before it happens, in the backend too | `checks/guard.rs`, the session's remove and renumber paths | `guard_tests.rs` | 7 of 7, and again with the turns at reading | Not asked by the guard: a snapshot restore, Revert and Undo; the last row of a by-position model list; map references; a file deleted or renamed in a change list |
| 3 | A repair over several tables is all of them or none, also across a crash, and one Undo | `checks/repair.rs`, `table_journal.rs`, `crates/studio-tables/src/tables/session/journal*` | `repair_tests.rs` (a target is taken only where the reference would find it, line 872; a reference changed since the plan refuses the table, line 188), `table_journal_tests.rs` (one Undo and one Redo again after recovery, line 1435), `table_journal_actions_tests.rs`, `table_journal_late_tests.rs` | 17 of 18: a made-up failure after the first table wrote nothing and left nothing to recover; a stop before a save brought both tables back as one Undo and one Redo. The one miss is the script's own wording check | A table whose kept edits are still in trouble at the stop has no part on the disk. An edit joined to a follow step comes back as two steps. Files of a clone's own assets are in no journal |
| 4 | Ctrl+K finds exact numbers, parts, near misses, with filters, ranking and keys, and tells clients named alike apart | `src/features/Find.tsx`, `findRules.ts`, `findAsk.ts`, `findMore.ts`, `src-tauri/src/legacy/find_records.rs` | `tests/ui/findRules.test.ts`, `findAsk.test.ts`, the Rust tests of `find_records.rs` | 8 of 8 and 3 of 3 with eleven clients open, two named alike (debug build with the turns) | The index is in memory, about 52 MB a client. The 95th percentile is under the 100 ms budget by 9 to 12 ms |
| 5 | One record in two clients, with their differences in form, episode, text encoding and field meaning | `src-tauri/src/legacy/compare.rs`, `pairs*.rs`, `src/features/legacy/CompareClients.tsx` | `pairs_tests.rs`, `pairs_review_tests.rs`, `tests/ui/compareFields.test.ts` | 8 of 8 on clients of two episodes | Refusals for another type or encoding are tested only, not run in the window. Each client is read in its own code page |
| 6 | Review all says an outcome and a destination per document, retries nothing, and never says saved for what was not | `src/features/reviewAll/` | `tests/ui/reviewAll.test.ts` | 12 of 12, with a file that could not be written: said as failed, not tried again, the others saved, the work kept | None known |
| 7 | Named snapshots outlast a restart and are restored safely | `src-tauri/src/table_history.rs`, `src/features/history/` | `table_history_tests.rs`, `snapshot_tests.rs`, `tests/ui/history.test.ts` | 5 of 5, with a damaged snapshot and one of another client | Snapshots are not compressed, 40 a table. A table that keeps a part of each row by its place refuses a snapshot once its file was saved since |

### Reference accuracy and coverage

Accuracy on the made-up client of the tests: 22 of the 22 reference rules a client's index holds are found, each
with its found and its missing case, and nothing else is found (`graph_tests.rs`). Eleven more rules are of a
server's files, outside a client's index, and are followed when such a file is open.

Coverage of everything the studio knows to exist (`docs/DEPENDENCIES.md`, "Coverage in numbers"):

| Kind | Supported | Partial | Unsupported | Blocked |
|---|---|---|---|---|
| References by number | 26 looked up | 2 named only (maps), 5 inside its own file | 8 with no rule, 3 inside a text | 2 the server's |
| Files, texts and maps | 11 | 2 | 4 | 3 |

The two are different things: the first says that what is supported is found without a miss, the second how much
is supported. Neither says that the game was run.

### Performance, eleven clients (release build, 2026-12-23; `docs/PERFORMANCE.md`)

| What | Result |
|---|---|
| Reading all eleven for "what uses this" and the text search | 4.9 to 5.7 s, at most three clients at a time |
| Memory meanwhile, at most | 1.05 GB |
| Memory held afterwards | 0.80 to 0.88 GB |
| A text typed in Find, everything read, key to the finished list | 79 to 84 ms in the middle, 88 to 91 ms at the 95th percentile, 101 ms at worst, over 223 texts |
| The page while clients are read | a 5 ms timer late by 8 ms at most |

### The three earlier findings the M5 approval names

| Finding | State | Held by |
|---|---|---|
| A repair's target was not checked | fixed | `repair_tests.rs`, `a_reference_is_pointed_only_at_a_record_it_would_find` |
| Redo after a crash recovery | fixed | `table_journal_tests.rs`, `an_action_brought_back_in_every_table_is_one_undo_and_one_redo_again` |
| Removing the item of the highest type wrote a file the studio refused to read | fixed | `crates/studio-tables/src/tables/session/create_tests.rs` (line 89), `crates/studio-tables/src/sdata/item_ep5/tests.rs` (line 369) |

### Not done, and why

- **Episode 8 in the real window**: blocked. The sample has no `data.saf`, so no real Episode 8 client was opened.
  Its tables are covered by tests on made-up files only, which is not counted as a real run.
- **The game**: the owner's checks (`docs/GAME_CHECKS.md`).
- **A real client in a non-Latin code page**: none was at hand. The code pages are tested on made-up tables in each
  page and in the window on made-up clients.

### What can still cost data, and when

| When | What happens | The safe way |
|---|---|---|
| The studio is stopped while a repair's kept edits of one table could not be written | That table's part of the repair is not on the disk; after the restart the repair is refused whole rather than brought back in part | Save after a repair before closing; the window says when kept edits are in trouble |
| A row is brought back by a snapshot restore, Revert or Undo | The removal guard is not asked, so a reference made since is not counted | Run "what uses this" on the row after such a step |
| A file is deleted or renamed in a client's change list | Nothing asks which rows name it | Use "What names this file" first |
| A clone made its own asset files and the studio is stopped before the change list is saved | The table's rows come back from the kept edits; the copied files do not | Save the change list after cloning |

## M5: a form for every kind of record, and the translation sheet

State on 2026-12-23: built and checked, not committed, not released. Gates on the tree: typecheck clean,
`npm run test:ui` 2,067 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace
--all-targets` no warnings, `cargo test --workspace` 3,476 pass, 0 fail, 233 not run (they need sample files),
`cargo tauri build --no-bundle` exit 0. One line of the page changed after the Rust gates and the release build
(each table's sheet is mounted anew); the page's own three gates were run again after it.

Which fields each format keeps, field by field, is `docs/FIELD_COVERAGE.md` (written by a test, never by hand).

### By requirement of the approval

| Asked for | implemented | tested | window | game |
|---|---|---|---|---|
| Every field of every record family accounted for; unknown bytes kept | yes | `sdata/tests/coverage.rs` types into each field by itself in every format and holds that no other value moved and that an untouched table saves byte for byte; `docs/FIELD_COVERAGE.md` is its output | the per-family run below | no |
| A form for every family, with field descriptions, pickers and links to the record named | yes: rows inside another record have forms too; Episode 8's small tables, the guild house, sets, the mall and the blessing ladder have their own | `tests/ui` (record forms, `recordForms`, `formFields`), `route` and `tables` tests in `src-tauri` | 17 kinds in Episode 6, 15 in Episode 5, 14 in Episode 4 | no |
| Item and Monster as the standard | yes | as above | both in every episode | no |
| Templates, cloning with its own asset files, a free number chosen for the copy, scaling looked at first | yes; templates and Clone for item, skill and monster lists, "Put a template here" for items | `template_over_tests.rs`, `copy_over_tests.rs`, `clone_preview_tests.rs`, `tests/ui/templates.test.ts`, `cloneLinks.test.ts` | after the fixes: template over a row 8 of 8, with the row's record equal to the kept row's byte for byte but for its own id; Clone 8 of 8; scaling three rows' level to 200 %, shown before and after first, then one Undo, 5 of 5 | no |
| M4's Find, "What uses it", Review and History from a form | yes: in the form's head | `tests/ui` | yes | no |
| The translation sheet: every language of a table side by side, system messages too | yes | `src-tauri/src/legacy/translate_tests.rs` (16), `translate_messages.rs`, `crates/studio-tables` `text_sheet_tests.rs` and `sdata/tests/coverage/sheet.rs`, `tests/ui/textSheet.test.ts` (13) | yes, on disposable copies and on a made-up client of three languages | no |
| Byte lengths, letters a code page cannot hold, marks that differ, missing texts, a name on two rows | yes; nothing is cut short or replaced: a text that does not fit as typed is refused and stays in the sheet | as above | yes | no |
| Editing one field changes no other | yes | the coverage test above; `a_template_over_a_row_carries_the_record_bytes_no_column_holds` and its copy twin for whole rows | the per-family run compares every cell before and after | no |
| Undo, redo, cancel, an unsafe value, save and reopen, for every family | yes | four tests a family at the least (the coverage run, the truncation run, the save and reopen run, the refusal run) | the per-family run below | no |
| An independent review, confirmed defects fixed | one round of three reviewers; see "Review" below | each fix has a test | run again after the fixes on the disposable Episode 6 copy: the sheet 14 of 14 (the undo step stays with the text typed into when another row is clicked; typed texts are counted when the studio closes; a pasted text keeps its quotes) and 9 of 9 (typed, refused, reviewed, into the change list); three languages 13 of 13; system messages 7 of 7, saved into the copy and read back | no |

### Every family in the real window

One script per file kind, on a disposable copy of each sample client (the samples themselves are read only and their
hashes did not change). For each list of rows it: opens the record's form by a double click and applies one edit;
types a value the field cannot hold and reads the refusal; saves the table into the client, saves the client, opens
it again and compares every cell; puts the value back, saves, opens again and compares every cell and the file's
bytes. All four hold for every kind listed.

| File kind | Episode 4 | Episode 5 | Episode 6 |
|---|---|---|---|
| Item.SData | yes | yes | yes |
| Monster.SData | yes | yes | yes |
| Skill.SData | yes | yes | yes |
| NpcQuest.SData (three lists) | yes | yes | yes |
| NpcSkill.SData | yes | yes | not in this client |
| Cash.SData | yes | yes | yes |
| KillStatus.SData | yes (note 1) | yes (note 1) | yes |
| PriestTalk.SData | yes | yes | yes |
| SetItem.SData | not in this client | not in this client | yes |
| DualLayerClothes.SData | not in this client | not in this client | yes |
| GuildHouse.SData (three lists) | not in this client | yes | yes |
| `.ALT` | yes | yes | yes |
| `.MLT` | yes | yes | yes (three forms of the file) |
| `.ITM` | yes | yes | yes (three forms of the file) |
| `.MON` | yes | yes | yes |
| `.pc` (three lists) | yes | yes | yes |
| `.CTL` | yes | yes | yes |
| `.dat` | yes | yes | yes |
| Episode 8's tables | not run: the sample has no `data.saf` (see "Not done") | | |

A list with no rows in the sample had nothing to open (`GuildHouse.rest`, `Skill.npc_skills`). The controls of a
`.pc` file are not a list of rows.

Note 1, and one more place where the bytes differ although every value is equal:

- **KillStatus.SData** stores a level only where a bonus changes. When one level is edited, the writer repeats the
  bonuses it keeps for that level, so the file is longer by those bytes; the client reads the same values.
- **Cash.SData**: a text typed over is stored as its letters and one closing zero. One row of the sample had a spare
  zero after its text, which a retyped text does not get back. An untouched row keeps its bytes.

A defect this run found and that is fixed: a file name typed over in an `.MLT` or `.ITM` list lost the zero byte
that closes it (`mon_file::stored`; test `a_name_typed_over_a_closed_one_is_closed_the_same_and_the_old_name_gives_the_old_bytes`;
seen again in the window on untouched files, bytes equal after retyping).

### Review

Two rounds, five reviewers in all, each reading alone. Round 1: three read the M5 diff (Rust, the page's components,
silent failures). Round 2: two fresh ones read the fixes (Rust, the page). Each finding was checked against the code
before anything was changed. Round 2 found nothing critical or high; what it found is in the second table.

Round 1:

| Finding | Was it so | Now |
|---|---|---|
| A template or a copy written over an item left the target's own bytes where the record has no column (a mount's speed, seat and size, a wing's flag, the duration text), and the preview counted the record as copied | yes | the bytes cross in the same undo step and the preview lists each one, before and after (`copy_over.rs`, `clone_preview.rs`; two byte-level tests) |
| The message sheet read `sysmsg-uni.txt` in the tables' code page, and never said the page was unsettled | yes, for a file with no byte order mark | read as the text tab reads it; says so when nobody chose the page (`translate.rs`; test `a_message_file_without_a_mark_…`) |
| What the sheet "saw" was the bytes alone, so texts typed beside one code page could go in under another | yes | the page is part of it; such texts are refused and stay in the sheet (same test) |
| A list could be remembered as holding no texts from a first record whose inner lists were empty | yes in the code; no sample or fixture has such a table | remembered only when looked at to the bottom (`text_sheet.rs`) |
| Message number `1` and `01` counted as two messages | yes | one message written twice: neither line is typed into (test in `translate_messages.rs`) |
| One text sent twice in one change was not refused | yes | refused whole (`translate_tests.rs`) |
| Leaving a text box by clicking another row recorded the undo step against the row clicked | yes | the step is kept by the text's own key (`TextSheetParts.tsx`) |
| Typing while texts were read again or put in the change list was dropped | yes | nothing is typed while texts are put in; what is typed during a read stays (`TextSheet.tsx`) |
| Texts typed in the sheet were not counted when the studio is closed or reloaded | yes | counted: the studio asks first |
| A failed check left its error and an old answer standing | yes | its own message, gone with the next answer; an old answer is dropped |
| The row in hand was a place, not a text, across a re-read | yes | found again by its name (`placed`, tested) |
| A pasted field lost quotes it only began with, and an open quote swallowed the rows after it | yes | such a field is its letters as they are (`fields`, tested) |
| Of two templates holding the same row, Rename and Delete took the first | yes | the one picked by name (`chosenAt`, tested) |
| The Clone window closed on a click beside it with a name typed | yes | asks first |
| Tab left the Clone window | yes | stays inside |
| "Put a template here" could be closed while it wrote, and said "no template fits" when the kept templates could not be read | yes | stays open while it writes; says the templates could not be read |
| A text tab of the message file with unsaved typing is not seen by the sheet | yes | not changed: the tab's own save refuses a file changed under it and says why, so nothing is written wrong. Listed below |

Round 2, on the fixes:

| Finding | Was it so | Now |
|---|---|---|
| The template preview told the undo list it would make one step, and now makes two: on a list one step short of full it cost the oldest step and marked a saved table unsaved | yes (the new test fails without the fix) | told two (`template_over.rs`; `a_preview_on_a_full_undo_list_costs_no_step_and_leaves_a_saved_table_saved`) |
| A message file with a byte order mark was refused as "changed" after the client's code page was chosen, though its texts are the same | yes | the page counts only where it reads the file (`translate.rs`; tested) |
| A pasted cell that begins with a quote and a later one that ends with one run together | yes: the clipboard's text cannot tell them apart | a row that has not the first line's number of fields is left out whole and said (`pasted`, tested) |
| The Paste button typed into the sheet as it was when pressed, not as it is when the clipboard answers | yes | as it is when it answers |
| A clipboard that changes the kind of line break would make every text of several lines look typed | not seen; it depends on the clipboard | a line break of the other kind is no change, and a changed text keeps its own kind (`brokenAs`, tested) |
| One box was used for every row, so the box's own Ctrl+Z could reach the row before | possible | each text has a box of its own |
| A click into a locked box while texts were put in left a step that changed nothing | yes | a box that cannot be typed into holds no step |
| Undo was greyed while the first typed text was still in its box | yes | offered as soon as a text is typed |
| The Clone window said "no copy is made" when closed after Create was pressed | yes | closes without that question; the copy is made and said |

### Not done, and why

- **Episode 8 in the real window**: as for M4, the sample has no `data.saf`.
- **The game**: the owner's checks. Nothing of M5 is game-checked.
- **Templates and Clone** are for item, skill and monster lists; "Put a template here" is for items. Clone from the
  grid needs a list at the top of its table.
- **The sheet** shows a field by its key, not by a title; it has no code page of its own for one language (the
  client's page is set on the client); "no such row" and "empty" look alike for a language whose table has no row;
  system messages are the archive's `sysmsg-uni.txt` only.
- **A text tab and the sheet on the message file at once**: whichever saves second is refused and told to read
  again; typed text in the refused one has to be copied out by hand.
- **In the window, not seen**: a record byte listed in the template preview (the two items tried had the same
  bytes there; the listing is held by its test), Tab staying inside the Clone window, and typing while texts are put
  in (both held by tests of the source only).
- **Not covered by a test of its own**: the record bytes step failing half way (the code takes the columns back
  with it); a copy over a row with typed extra values and differing record bytes together.

## M7.2: the scene, one original weapon, the recovery risks, and the code-page check

State on 2026-12-23: built and checked, not committed, not released. M7.3 is not begun. Gates on the final tree:
typecheck clean, `npm run test:ui` 2,180 pass and 0 fail, `npm run build` exit 0, `cargo fmt --all --check` clean,
`cargo clippy --workspace --all-targets` no warnings, `cargo test --workspace` 3,731 pass, 0 fail, 235 not run (they
need sample files or are timings). The window runs are of the debug build made from that tree (the page served from
the same tree), each scenario in a window and a profile of its own, on the Episode 6 sample (opened, never saved
into), on disposable copies of clients the tests make, and on a copy of one real file (below). What M7.2 built, file
by file, is `docs/M7_ROADMAP.md`, "M7.2"; the 199 rows are `docs/M7_CAPABILITIES.md`.

### By requirement of the approval

| Requirement | Tested | Window, final build |
|---|---|---|
| R1 A kept file damaged in its middle is never read short and removed | yes | a clip's, a picture's and a model's kept file cut or changed in the middle: said, nothing removed, the same again at the next start (2+10+10, 2+11+10, 2+10+10 of as many) |
| R2 A crash, a clean close, a close that keeps work and a discard are four things | yes | five starts in a row (2, 8, 8, 7, 2 of as many) |
| R3 A failed look at the change list is said and staging waits for it | yes | clip 11 of 11, model 10 of 10, picture 10 of 10 |
| R4 A large stroke is not written under the lock all pictures share | yes | 6 of 6; the numbers are in `docs/PERFORMANCE.md` |
| One UV corner apart from its face | yes | 16 of 16 in two runs of three; the first run failed 7 (see "Not done") |
| Weights already there evened out | yes | 12 of 12 |
| A range of a clip retimed | yes | 16 of 16 |
| The icon as a PNG from the model view | yes | 13 of 13, four sizes |
| A project of the older layout read into the new one | yes | 33 of 33; the old file's bytes unchanged |
| Tested rows of M7.1 never run in the window: a snapped drag, bounded buffers, resources let go | yes | snap 10 of 10; memory 6 of 6 (36 rounds; `docs/PERFORMANCE.md`) |
| A scene from nothing: the four shapes, object mode, selection, keys | yes | 45 of 45 |
| Mesh editing inside a scene, split, checkpoints, pictures, export preview, save, reopen, a moved folder, a missing picture | yes | 41 of 41 |
| Search, order, lock, collections, join | yes | 32 of 32 |
| A studio that stopped, a clean close, a discard, for a scene | yes | 2, 6, 4, 5 of as many |
| The file's and the row's inspecting views on one viewer; unsaved steps the same in all three | yes | 22 of 22 |
| An original weapon from an empty scene, linked to an item row, reviewed, saved into the client, reopened | yes | 26 of 26 and, after a stop, 13 of 13: in the client only the new mesh and its picture are other bytes |
| Its icon into the sheet's cell, on a fresh copy | yes | 13 of 13: only the sheet and the mesh are other bytes |
| Keys that can be changed, kept over a restart | yes | 20 of 20 and 7 of 7 |
| The M7.1 scenarios again on this build | yes | 30, 30, 35, 13, 9, 16, 28, 16, 16, 12, 6 of as many; a hard stop of a model (3 steps offered and brought back), of a clip (3 and 6) and of a picture (5 and 8) |

A model linked to a **monster** row is held by a test on a file the test makes; the window links an item.

### The code-page check

The report listed eleven suspected defects. Each was first pinned by a test that failed. Nine were defects and are
fixed; one was a missing test and no defect; one was this repository's own description (ADR-15), rewritten.

| # | Suspected | Result |
|---|---|---|
| 1 | No page of its own for one language; the texts sheet ignored a page set by hand | defect, fixed: the sheet reads each language's table in that table's page |
| 2 | A new row copied one language's bytes into every other language's file | defect, fixed: each file gets the text written in its own page, and a guess is warned of |
| 3 | A comparison showed and copied the other table's texts in this table's page | defect, fixed |
| 4 | Find, the translations report and other readers read other languages in the client's page | defect, fixed |
| 5 | No test of the reported Cash case | no defect: the case reads right; a test on a made-up file of that shape now holds it |
| 6 | The choice of a page showed no text to judge by | defect, fixed: each candidate shows the same sample texts as it would read them |
| 7 | A late answer could overwrite a page just chosen by hand | defect, fixed |
| 8 | No way back to Automatic for one table or one file | defect, fixed; a hand choice is kept per table over a close and a restart |
| 9 | UTF-8 was neither found nor offered | defect, fixed |
| 10 | A table mostly in one language with a few texts in another was not flagged; a name too long gave a general message | defect, fixed: said as unsure, and the message names the limit |
| 11 | ADR-15's sentences on comparison were out of date | the document, rewritten |

Every fixture of these tests is made by the test and says so. In the window, on clients the tests make: 25 of 25
and, after a restart, 9 of 9; all 9 client files unchanged.

**The real file.** The owner gave the `Cash.SData` the report was about on 2026-12-23. A copy of it (never the
original, never in this repository) was opened first, before any other table and with no selector touched: its
page is found from its own texts as Simplified Chinese (GBK), not marked unsure; the names read as Chinese in the
grid; "More" shows "Automatic: Simplified Chinese (936)"; 519 texts, none unread, GBK the only page all of them
fit. 7 of 7. The original and the copy have the same SHA-256 before and after. This is one file of one client.

### Review

Three rounds, each by three reviewers who had not seen the work or each other (the scene and recovery code, the
code-page code, the page). They read; nothing was run by them. No round found a CRITICAL defect. Every HIGH finding
was confirmed by a failing test or in the window before it was fixed, and fixed with that test.

| Round | HIGH found | What they were |
|---|---|---|
| 1 | 11 | a scene's kept file had no size limit on write; steps made after "add to the change list" could not be brought back; a link staged a picture without comparing it to what was looked at; pairs and the drop-grade reader read in the client's page; a hand choice made again by Redo was not kept; a table opened by its language file kept its choice under another name; an import took its page from the bytes alone; and four of the page (keys reaching the scene from a focused control or under a dialog, a rename losing focus, unsaved scenes not counted at a project change) |
| 2 | 5 | Redo after a Save As that renamed an undone step gave the old scene; the rule against editing a locked linked mesh also refused older projects when they were read; a page guess was not the first thing a save warned of; a rename lost the keyboard; a project change did not close scenes |
| 3 | 8 | below |

Round 3, all eight fixed:

| Finding | Could it lose or misplace data | Now |
|---|---|---|
| Save As into another folder was a step: Undo took the pictures' new names back, and a checkpoint made before it lost its pictures | the picture link, not the mesh | no step; every state of the history is read with the new names |
| "Use the other side's value" in a pair, then another page chosen: the value was put into tables read in the new page | yes, a wrong text written into two files | such a value is held back, named, and has to be used again |
| A backup put back dropped the page chosen by hand for that file | the choice | the choice stays with the file |
| A paired save, and its Undo, into the server's file dropped that file's hand-chosen page | the choice | the choice stays with the file |
| A table file opened while its kept choices cannot be read looked sure of its page | a wrong page taken for right | marked unsure |
| In the pair view with "Only rows that differ", the picked cell's values and "Use row" followed the row's place in the grid, not the row | yes, the wrong row written. In the pair view since M4 | the row is found by its own key, or nothing is shown |
| Quit while a scene name was still in its box closed without asking | the name | the quit waits for the step and asks |
| A button pressed by keyboard that switched itself off let Tab, Enter and Space fall through to the scene | an unasked mesh editor, no data | the keyboard goes back to the button |

Left from the three rounds, by decision, each MEDIUM or LOW:

- **Scene.** A project whose log holds one step a later build refuses does not open at all (all or nothing). The
  one lock all scenes share is held across disk work, and a project over 256 MiB is built in memory at every step
  only to be refused by size. Numbers of a step are stored as JSON without the exact round trip (needs a feature of
  a dependency: the owner's decision). A save does not hold the project file against another program between its
  check and its write. A failed Save As after the names were read anew leaves the open scene with the new names.
  Ids can be given again after an Undo; the words of a step are rewritten before a later step fails. With no
  profile folder at all, model, clip and picture documents say their steps are kept when nothing can be.
- **Code page.** A failed re-stamp of a kept choice after a save is only in the log, and the choice is then dropped
  at the next open. Undo or Redo in the page window can miss a table of the same text file opened since. An import
  reads kept choices that cannot be read as "none" (the file-open path says unsure; the import does not). A project's
  page is changed in memory before the project file is saved. Two texts of equal bytes that read differently in two
  pages are not listed by a comparison. Two studios can overwrite each other's kept choices for files on the disk.
- **Page.** At a project close, a slow step that finishes while the question is shown is discarded with the rest,
  unasked. Numbers and names typed into a scene's boxes and not yet applied do not count as unsaved work. The snap
  boxes forget what was typed when the tab is left. A step refused after its tab was hidden says nothing. Redo of
  "Automatic" names no table. A pair tab closed while it is still reading leaves its pair open until the client closes.

### Not done, and why

- **The game.** Every in-game check is the owner's (`docs/GAME_CHECKS.md` G5 to G20, C1 to C5). Nothing is game-checked.
- **The UV corner scenario failed once in three runs** on the final build: its first click chose another corner than
  the one aimed at, and seven checks that follow from it failed. Two runs after it passed 16 of 16, as did the run on
  the build before. Why the click landed elsewhere once is not known.
- **The system's file windows** (open, save, pick a folder) are answered by the run, never driven.
- **Not run in the window, held by tests only:** a model linked to a monster row; a pose that would shear; hanging
  an object by dragging its row; turning and scaling by the handle in object mode; local against world axes beyond
  the key that switches them; the object origin; Save As into another folder.
- **One check of an M7.1 scenario was changed during this run:** the screen's colour profile changed between the
  morning and the evening, and a test that looked for the bounds box by its exact orange no longer found it. The
  picture holds the same 1,899 pixels of the code's colour when read through the screen's profile; the scenario now
  accepts both.
- **A fourth review round**: three is the limit set for this work. What the third round found below HIGH is listed above.
- **Exclusions and deferrals of the roadmap** are not accepted by the owner and stay open.

## M7.3: advanced polygon tools, the modifier stack, existing projects protected first

State on 2026-12-24: built and checked, not committed, not released. M7.4 is not begun; its proposed plan is
`docs/M7_4_PLAN.md`. The tree is revision `b42631c`, at the start and at the end, with everything since M7.1 as local changes (334
files changed, 241 new, 1 removed at the end). Gates on the final
tree: typecheck clean, `npm run test:ui` 2,250 pass and 0 fail, `npm run build` exit 0, `cargo fmt --all --check`
clean, `cargo clippy --workspace --all-targets` no warnings, `cargo test --workspace` 4,068 pass, 0 fail, 239 not
run (below), the debug and the production build made. The window runs are of the debug build made from that tree
(the page served from the same tree), each scenario in a window and a profile of its own, on a disposable copy of
the Episode 6 sample (opened, never saved into), on clients the tests make, and on a copy of one real file. What
M7.3 built, file by file, is `docs/M7_ROADMAP.md`, "M7.3"; each of the 25 rows with its tests and scenarios is
`docs/M7_CAPABILITIES.md`; the order and the decisions are `docs/M7_3_PLAN.md`.

The only dependency change of M7.3 is the `float_roundtrip` feature of `serde_json` in
`crates/studio-art/Cargo.toml`, same version, the feature it had kept. No package was added, none changed version.

The words below mean: **tested**, a test of the code holds it; **window**, it was also done in the real window of
the final build by clicks, keys and typed numbers, and the result read from the screen and from the files;
**partly**, a part named in the line is not; **blocked**, it could not be run and the line says why.

### By requirement of the approval

| Requirement | Tested | Window, final build |
|---|---|---|
| **1. Numbers.** A step's numbers come back to the bit after save, reopen and replay; a number the file cannot hold is refused before the document changes; whole numbers checked apart | yes | 77 of 77 projects that the M7.2 builds wrote read their steps and export the same bytes as before M7.3 |
| **1. Recovery.** A cut record, bad data in a whole record, an unknown step and a step that no longer replays are told apart; the log is kept whole; a copy up to the last good state can be saved | yes | 35 of 35: a project cut inside its last step, one with a changed byte in it, and one with a whole record of a kind this studio does not know are each opened; the reason is on the screen in its own words, what stood before opens with its checkpoint, the file is never written (also when Save As names it), and the copy saved as a new file opens whole. A step that reads and can no longer be made: tested only |
| **1. Identities.** A number once given is never given to another thing, after undo, save, reopen and a save that stopped half way | yes | in the tools' scenarios below (detach to an object, links, a modifier that names another object) |
| **1. Save and close.** A typed value that was not made a step; steps that could not be kept; a close held while a step is made | yes | 13 of 13, 9 of 9, 6 of 6 |
| **1. Large projects.** Each scene has a lock of its own; sizes are checked before the result is built | yes | not run in the window |
| **2. Rows 1 to 3, 5 to 18, 24, 25**, each tool: made, refused at its limit, cancelled, undone, made again, there after a reopen | yes | 51 of 51, 54 of 54, 47 of 47; on an object that stands turned and mirrored 48 of 48 |
| **2. Rows 19, 20, 22, 23**: the stack, its switches, order, copy, remove, the five shaping modifiers, triangulate, decimate, bake | yes | 45 of 45, 46 of 46 |
| **2. Rows 4 and 21**: curves; Boolean, deform, shrinkwrap | yes | 47 of 47 |
| **2. The tools on real meshes**: an item, a mesh with vertex frames, a character with bone weights | yes | 24 of 24 each |
| **3. The UV corner click** | yes | three cold opens on the final build, 14 of 14 each; eleven before them on the build before, each 14 of 14. The failed runs are kept (below) |
| **3. The M7.2 window gaps**: a row hung by dragging, a pose that would shear refused, turning and scaling by the handle, the object origin, local against world axes with their results, Save As into another folder; a monster row linked | yes | 36 of 36; 19 of 19. The system's file windows are answered by the run, not driven |
| **3. Memory** over 120 rounds with an idle run beside it | n/a | debug and production build apart, `docs/PERFORMANCE.md` |
| **3. Code pages**: the six risks | yes | 25 of 25 and 9 of 9; 7 of 7; 14 of 14 on the copy of the real file; 9 of 9 |
| **4. The weapon reworked**, baked twice, staged into a disposable client | yes | 24 of 24 and 25 of 25 |
| **4. A skinned and a vertex-animated fixture** that name every unsafe change | yes | the tools on real meshes, above |
| **Everything before.** The M7.1 and M7.2 window scenarios again on this build | yes | M7.1: 30, 30, 35, 13, 9, 16, 28, 16, 16, 12, 6 of as many, and a hard stop of a model (3 steps offered and brought back), a clip (3 and 6) and a picture (5 and 8). M7.2: scene 45, 41, 32; stopped, closed, discarded 2, 6, 4, 5; views 22; the weapon 26 and 13, its icon 13; recovery 2+10+10, 2+11+10, 2+10+10, five starts 2, 8, 8, 7, 2, change lists 11, 10, 10, a large stroke 6; corner 16, weights 12, clip 16, icon 13, snap 10, memory 6; older layouts 33; keys 20 and 7, 5; quit 4; code pages 25, 9, 7. Two of these needed a second run (below) |

The copy of the reported `Cash.SData`: 271 rows; the four product codes 17, 20, 62 and 63 read the four expected
texts in Record and in Name; a search for the two characters of "restore" finds them before Auto is changed; the
first description reads as expected; the original file and the copy are the bytes they were. The 519 texts read
are another measure (every text of the file), not the 271 rows.

The reworked weapon: the sword project the M7.2 run saved is opened from a copy, saved at once as a project of its
own, and the baseline's bytes are the same at the end. On the guard: a ring and a loop chosen by a click, two cuts
round it, an edge moved by the handle onto the grid, a knife cut, a bevel. A curve added, set in numbers and given
the sword's picture. Two modifiers on a spike; their other order is another mesh, in its numbers and in the view;
Undo brings the first order back; the spike's own mesh is changed under them and the built mesh follows. Saved,
the studio stopped, the next studio opens the stack and the curve as saved and writes the same game file. Baked
twice: the same bytes both times, and the same as unbaked; Undo brings the stack back. A modifier and the curve
are still changed in numbers after. Saved into a disposable client: only the mesh and its picture are other
bytes, the item row names the same files and draws the reworked mesh, its icon is the one it was, and the source
project still opens with its stack and its curve.

### Review

Three rounds, the limit set for this work; five reviewers in all (two, two, one), each given the files and the
goal and nothing of the author's reasoning. Every CRITICAL and HIGH finding was first confirmed, by a test that
failed or by the reviewer's own run, then fixed with a test.

| Round | Found | Would it have lost or damaged work | Now |
|---|---|---|---|
| 1 | CRITICAL: a scene recovered from a log with a numbering at its end gave a number below it to the next thing; saved, the log could not be made again | yes: a saved project that stopped opening in full | the numbering holds for the next step, and is written when steps are taken back |
| 1 | HIGH: an origin moved on a mesh took every object that hangs on its objects along | no bytes, the wrong place | what hangs on them stays where it stands, and is said |
| 1 | HIGH: an origin moved under a Mirror or a Deform modifier built another shape | the wrong export | a Mirror's plane goes with the mesh; under a Deform a new origin is refused |
| 1 | HIGH: a project switched or closed over a yes that was given before a step landed | yes, the step | the yes is for the revision it was given to; a scene changed since keeps its tab |
| 1 | HIGH: a studio that did not answer was taken to hold no unsaved steps, or kept the window open for good | yes, steps in memory | after 10 seconds the window asks, saying that it does not know |
| 1 | HIGH: a folder of kept steps that could not be listed read as "nothing was left" | steps not offered | said, and never taken for none |
| 1 | HIGH: three places dropped "the page chosen by hand could not be kept" (a backup put back, Redo to Automatic, a failed rollback) | the choice, silently | each says it |
| 1 | HIGH: a studio that opened a file in the middle of another studio's save took its kept page away | the choice | what is about to be written is said first; a choice goes only as it was found |
| 1 | MEDIUM, fixed: a number an undo took back was given again after a reopen; a weld at the middle kept one point's bone weights | a wrong link; wrong motion | the numbering is in the file; the weights are mixed, or it is said whose went |
| 2 | HIGH: after those fixes a project an earlier studio wrote was made again by the new rules for an origin and a weld | yes: a saved project that reopens as another | a later rule is asked only of new steps or switched on by a field the step carries; 77 of 77 real projects written by M7.2 export the bytes they did |
| 2 | HIGH: the window closed over an edit made, or a Cancel given, while it waited for the studio's answer | yes | what would be lost is read after the answer; one asking at a time; a Cancel ends the one on its way |
| 2 | MEDIUM, fixed: a slide opened a seam in the picture; an origin put far away flattened the mesh unsaid; text typed while a project opened went with the tab; a save that was refused replaced what another studio had said for its write | a damaged picture or mesh; typed text; a kept page | the faces are walked round the point; a far origin is refused; the scene keeps its tab; a refused save says nothing |
| 3 | no CRITICAL or HIGH. MEDIUM, fixed and not reviewed again: typed text was compared by its wording, not its value; a document that gained steps during the wait was not named and would have been discarded with the rest; two of the three quit questions did not end a waiting ask on Cancel | typed text; unnamed steps | compared by value; the studio is asked again; every Cancel ends it |

Left from the three rounds, by decision, each MEDIUM or LOW:

- **Mesh and scene.** One sign of handedness is taken for a whole mesh. Extrude builds inner walls when two chosen
  faces are wound against each other. Modifiers that name other objects are built anew for each use, so a long
  chain of them takes long, and working out a stack's key cannot be cancelled. Two Booleans that lie nearly flush
  can come out with other triangles (the same shape) after an origin was moved. A slide written by a test build of
  this stage, before the last fix, would be made again with the fix: no released build wrote one.
- **Save and close.** After "Quit anyway", a change begun while the studio is asked is not waited for. Work done
  while "Discard and quit" removes files goes with the window. A step of a model, a picture or a clip that is
  still being made is not counted as work in progress when the window closes. Text typed into a scene in the
  moment its tab is being closed goes with it. A step is said to be refused after it was kept, when the view of it
  cannot be made. The Backups list says there are none when its folder cannot be read. One record a studio does
  not know makes a kept file of a clip or a picture unreadable. "Close others" asks about one scene with typed
  text, not about each. The line for a folder of kept steps that cannot be listed has a Discard button that the
  studio then refuses.
- **Code page.** A page chosen by hand on a table that another studio has saved since it was opened is stamped
  with the old bytes and dropped at the next open. Redo to Automatic shows the first table's reason only. A
  client page that was read once is not written into the setup again. A studio of an earlier build takes no lock
  on the choices and drops what another said for its write.

### Not done, and why

- **The game.** Every in-game check is the owner's (`docs/GAME_CHECKS.md`, G21 to G30 for this stage). Nothing is
  game-checked.
- **The UV corner click, every failed run.** Kept in the private test output: the first failing run of M7.2 (seven
  checks failed after a click chose another corner), and four recordings made to find it (two cold opens that failed the
  same way, and two with a wait of 20 and of 400 ms before the click, which passed). What they show: a toolbar that settles
  after the editor opened gives the UV view another size than it was told first, and the picture stayed fitted to
  the first size, 18 pixels from where a fitted picture stands. A click aimed by the view's box then chose another
  corner. The run's timing decided whether it met that moment; the stale fit itself was the studio's, and stayed
  until the view was next placed. The picture is now fitted again whenever the view's size changes and the user
  has not placed it by the wheel or a pan. Fourteen cold opens in a row since (eleven on the build before, three
  on the final build), each recording every size the view was told, its box, the pixel ratio, the frame it draws
  with, the corner aimed at and the corner chosen, then the same after a resize, a zoom and a fit. The toolbar
  still settles late; that is not changed.
- **The tests that read the four real sample clients, for the model code: blocked.** 28 of the 30 such tests of
  `studio-art` stop at their first read, because the Episode 8 sample has had no `data.saf` since 2026-12-21 (its
  folder holds `data.sah` only; Episodes 4, 5 and 6 are whole). The two that need no Episode 8 pass. To run them
  again when the file is back: `STUDIO_LEGACY_SAMPLES=<the samples folder> cargo test -p studio-art --lib --
  --ignored --skip the_layout_2_fixtures_are_written --skip the_largest_meshes`. The other sample tests of the
  workspace (154 need that folder) were not run for the same reason.
- **Tests not run in the ordinary suite, 239:** 154 need the sample clients (above), 10 are long random runs, 15
  are timings or measurements, the rest need one named real file or write test input once.
- **The system's file windows** (open, save, pick a folder) are answered by the run, never driven: Save As into
  another folder, opening a project and every export were done with the answer given to the studio, not typed
  into the system's window.
- **Two earlier scenarios did not pass in the run of all of them, and were run again alone on the same build.**
  The M7.2 scenario for projects of the older layout failed 3 of 33: each looked for a saved file in layout 2, and
  M7.3 writes layout 3 by decision (`docs/M7_3_PLAN.md`). The check now looks for the layout this studio writes;
  33 of 33. The failing output is kept. And the M7.1 scenario that takes the editing view's graphics context away
  and gives it back had been overwritten in the private test kit by a recording made for the UV search, so the
  run of all did 1 check where there are 6. The scenario was brought back as it was written; 6 of 6.
- **Not run in the window, held by tests only:** a step that reads and can no longer be made (the other three
  kinds of a project that does not read to its end were opened in the window); two scenes at once with slow disk
  work on one; a request beyond the size limits; a save whose file another program replaced between the check and
  the write; a failed Save As into another folder; the refusal of modifiers that name each other in a ring (an
  operand that was removed is run in the window).
- **Parts of a row that are not done**, each named in its row of `docs/M7_CAPABILITIES.md`: a curve's tube wider
  than its tightest bend crosses itself and is not checked; a bevel along a seam of the picture closes the seam
  (said in the step's review); a weld can open one (counted in the review); a Boolean takes closed meshes without
  weights or frames only; loops end where three or five edges meet; slide and loop cut refuse a mesh of triangles
  only; there is no handle for a free move; after a soft edit the normals of vertex frames are calculated anew,
  not carried.
- **The first memory run of the production build failed its own limit**: the web view's graphics process gained
  93 MB over the last 60 of 120 rounds. Run again for 240 rounds with the page's drawing contexts counted: the page
  held none of the 490 it made, and that process did not grow (it moves by up to 90 MB between two readings, down
  and up). The debug run, the idle runs and the 240 rounds passed. Why the graphics process swings so is not
  explained (`docs/PERFORMANCE.md`).
- **Measured and slow:** a lasso with "Only what is seen" on 124,500 triangles takes 1 to 3 seconds
  (`docs/PERFORMANCE.md`). Cancelling a long evaluation of a stack was not timed, and no large scene was timed in
  the production build.
- **Known and left:** the degrees shown for a turn flip past a quarter turn (the turn itself is right); the link
  panel forgets the chosen mesh when the Scene chip is left; a message bar changes the height of the 3D view; a
  project saved over a file that is there is refused with the words "a mesh is saved as a new file only", which
  name a mesh where a project is meant.
- **A fourth review round**: three is the limit set for this work. The fixes made after the third round were
  tested and run in the window, and not reviewed by another.
- **Exclusions and deferrals of the roadmap** are not accepted by the owner and stay open.

