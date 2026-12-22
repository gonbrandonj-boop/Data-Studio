# STATE: Shaiya World Editor (master prompt, 24 sections)

**Program:** the world editor the master prompt asks for (full text: `MASTER_PROMPT.local.txt`, git-excluded). **All 24 sections are closed (2026-12-20).** Sections 1–8 are committed (`3dc2384`..`daff02a`); sections 9–24, the later work on 1–6 and the work owed from the owner's answers are committed too, on this PC only, since the owner's "yes do it" of 2026-12-20: five commits on top of `daff02a`, by layer (534 files; "The commits" below). Nothing was pushed, released, installed or handed out.

## The program's final report (2026-12-20)

`ACCEPTANCE.md` has a row for every requirement: **716 rows: 636 found, 70 partly, 7 not found, 3 unknown.** A row is "found" only when the program was seen doing it; `TEST_RESULTS.md` has each run with its numbers.

**Met** (by a run in the program on real client files)
- Formats: old clients of Episodes 4 to 8 opened (archive or folder), 419 of 421 maps read (Episode 8's two are refused as their client refuses them), an unedited save byte for byte, every edit proven to change only its own bytes, a safe save with `.orig` and `.bak`, read back before it is kept.
- The editor: workspace, two pictures (Studio and Game), cameras, picking, selection, handles, numeric Details, the World Outliner (run at 100,000 placements), Content Browser with placement and model import, copy across maps, deletion of both halves.
- World tools: terrain sculpting and painting, roads, foliage, stamps, the generator, dungeon builder and floors, water, fog, sky, sounds, monsters, NPCs, portals, walls, effects, animations at the game's rule for 60 or 30 frames a second.
- Safety and history: undo and redo of both halves and over a save, versions, snapshots, unsaved edits kept against a crash (the studio killed for real), comparison, validation, notes, proposals from other tools.
- Tests and tools: 2,915 Rust tests and 1,625 of the page pass on the final code, and 144 more read the sample clients on request (138 pass, the six known ones fail); the headless starts and `world-editor.exe`; a user's guide (`docs/WORLD_EDITOR.md`); a release build with both installers from a clean copy of the source, and the first milestone run in that build.

**Partly met** (70 rows; each says what is missing, and `ROADMAP.md`, "Where it stands", groups them)
- Section 2 (18 rows): the crates' names and split are not the specification's, and the edit list is kept by the tab (the owner's answer 13: stays).
- A river lays a bed and no water; places along a line are not tilted to the slope; no ready-made stamps ship.
- The Game picture draws no fog, sky or motion and reads a map whole; memory is counted and freed at a tab's close, with no limit in bytes.
- Restricted zones are shown, not edited on the 3D page; the extra views are look only; minimap, coordinates and distance need a field's ground; the camera passes through a dungeon's walls.
- Rule 7: not every fixed fault has a test (about 75 of about 172 do; `ROADMAP.md`, gap 106).
- Rule 12: `BUILD.md` was followed from a clean copy of the source, on a PC that already had the tools; not on a clean machine.
- Rule 14: sections 9 to 24 were one uncommitted tree until the owner said to commit (2026-12-20); they are five commits by layer, not one per section or milestone.
- Rule 15: where the Welcome page's knight and the brand pictures come from is not recorded.
- Rule 16: read, edited and saved on four real clients; no saved map was loaded in the game itself.
- Release packaging: installers built, not signed, not installed, not tried on a second machine.

**Not met** (7 rows)
- wgpu, winit, egui, glam, rayon (five rows of section 2) and the "native Rust editor interface" of the first milestone as written: by the owner's answer 1 the Data Studio (Tauri 2, a page, Direct3D 11) is kept and extended.
- A scaled copy of a model (section 9; the owner's answer 5: not until the model tools are taken).
- Level of detail (section 19): the client's model files hold one shape each.

**Unknown** (3 rows, section 7): typography, restraint and "serious professional software" are taste; no run settles them.

**The owner's answers of 2026-12-20, after this report** (`QUESTIONS.md`, top)
- Settings without a project: **yes. Done**: a row of the sidebar, opens with no project, "Old client" only with one (seen in the program).
- The knight and the brand pictures: **"leave it"**. Nothing changed; their origin is still not written down, so rule 15 stays partly met.
- Real-data tests to `#[ignore]`: **yes. Done**: 144 tests in 85 files; asked for without the folder they fail.

- Asked back by the owner, explained in words, then answered on the same day:
  - The installers carry `world-editor.exe`: **"include it"**. They already do, as built (read from the MSI's file list and the NSIS script; the papers' earlier "do not carry it" was wrong and is corrected). Nothing changed in the build.
  - "Original" in the Game picture's light: **"leave it"**. The name stays.
  - Committing: **"yes do it"**. Done, below.
  - A saved map loaded in the game itself: **"understood"**. Still run by no one; the owner's to do, on a test copy.

**Still the owner's:** pushing and any release, only on their word; before either, a security review of the public/private boundary (it has the name of a private capture folder to look for), signed installers and a try on a clean machine.

**The commits** (2026-12-20, on this PC, not pushed; `git log daff02a..` names them)
1. `feat: the world editor's format readers, writers and proofs` — `crates/` (126 files).
2. `feat: the world editor's commands and save path` — `src-tauri/`, but for the headless starts (113 files).
3. `feat: the world editor's headless starts and its console launcher` — `src-tauri/src/cli.rs`, `cli/`, `bin/world-editor.rs`, `Cargo.toml` (12 files).
4. `feat: the world editor's page` — `src/` and `tests/ui/` (274 files; the page's own self-test is here, since the page starts it).
5. `docs: the world editor's papers, sections 9 to 24` — the nine papers.
- Checked before committing, in a scratch copy of `daff02a`: after 1, after 1+2 and after 1+2+3, `cargo check --workspace --all-targets` ends with 0 errors (after 1+2 with 17 "never used" warnings, which 3 takes away: the commands the headless starts call). Not checked one by one: the tests at 1 and 2, and the page at 4 without the papers. The whole, as committed, is the tree every check above was run on.
- A split by section was not possible without rewriting history: the sections changed the same files in turn.

**Not verified, said plainly**
- "Save as…" held for an NPC removal, and the tab's refusal while the server's map is unsaved: by tests of the rule and of the code's text, not by a run (a Windows folder dialog; a state a press of Save does not give).
- The models' own milliseconds behind the 60 or 30 frames measurement were not read from their files; the measured counts fit only 33, 66 and 100 ms.
- The picture of the 100,000-placement scratch map (it has no model files).
- The six real-data test failures below: the same six as before these sections; why each fails was not looked into.
- The installers: built only.

## Done (verified), by section

- 1–8: committed. 9–18: built, run in the real app, reviewed (`ACCEPTANCE.md`, `TEST_RESULTS.md`).
- 1–6 again (the owner's instruction of 2026-12-19, done before 19): every row met by a run or in `QUESTIONS.md` 13 with its reason.
- 19 (rendering and performance), 20 (undo, redo, history), 21 (the headless tests): closed 2026-12-20, each with its review rounds.
- Owed from the owner's answers of 2026-12-20, all done: question 3 (the saves not covered), question 6 (the Outliner at 100,000), question 13 (an NPC from the middle of its list with its server row), question 12 (60 or 30 frames a second).
- 22 (the seven phases: 47 found, 5 partly), 23 (the rules: 12 found, 5 partly), 24 (the first milestone: 16 found, 1 partly): `TEST_RESULTS.md`, "Sections 22 to 24". Two review rounds, none critical or high.
- After the owner's answers (2026-12-20): Settings without a project and the 144 sample tests ignored; one review, none critical or high (`TEST_RESULTS.md`, "after the owner's answers to the final report").
- Checks on the final code: `cargo fmt --all --check` and `cargo clippy --workspace --all-targets` clean; `cargo test --workspace -j 6 --no-fail-fast` 46 suites, 2,915 pass, 0 fail, 214 ignored (144 of them the sample tests); `npm run typecheck` clean; `npm run test:ui` 1,625 pass; `npm run build` built. The 144 with the samples named: 138 pass and the six known failures; without the folder all 144 fail, as they should.

## Next (if the work goes on; `ROADMAP.md`, "Planned")

1. Gap 104's first item: an edit costs more the more edits the tab keeps (17 ms with 1, 675 ms with 205).
2. Gap 106: tests for the fixed faults that have none (the three in Rust first); the small wording items.
3. `#[ignore]` for the real-data tests, if the owner says so.
4. The partly met rows, as the owner ranks them.

**Decisions:** a requirement counts only when the program does it and the run was seen; code that is partly there does not count. A choice that can be undone goes into `QUESTIONS.md` with a recommendation, and work continues. Effect rows are removed with `remove_effect` (40-byte rows, `world_write/added.rs`). MANI rows are neither added nor deleted by the studio. An NPC leaves the middle of the client's list only with its server row, and the page holds the save while the server's map still holds it (`halves.ts` `serverStillHolds`).

**Approvals:** work autonomously through the sections in order. Parallel tasks are allowed up to 20 of 24 cores when nothing collides. Commit only when the user says. Never push (public repo, CRITICAL). A release, or an installer handed out, needs the owner's yes in that session.

**Gotchas**
- Public repo: no owner paths, private content or keys in committed files. Harness notes and the code map are in `HANDOFF.local.md` (git-excluded); the samples' folder is named only on a command line.
- CRLF files; never `sed -i` them: `LegacyMap3D.tsx`, `TerrainPanel.tsx`, `terrain/live.ts`, `world/map3d.tsx`, `MapStage.tsx`, and in `studio-worldview/src`: `actors`, `effects`, `protocol`, `session`, `win.rs`, `world.hlsl`. (`map_edit_rows.rs` is LF since 2026-12-20: a formatter hook converts a Rust file when it is edited.)
- `ACCEPTANCE.md` was emptied once by a cp1252 write and rebuilt. Edit the papers with the Edit tool, or as UTF-8 through a temp file and a replace.
- Two locks, one order: the change list's (`hold.rs` `hold`) is taken before the saves kept for Undo (`map_edit_steps.rs` `kept`), never the other way round; a save of the client holds the first while it takes the second (`save.rs`). A test holds this (`a_step_back_that_waits_for_the_list_does_not_hold_the_saves_kept`).
- Real-data failures that were already there (six), seen again on 2026-12-20: `real_tests.rs` (`each_sample_opens_without_a_project_and_lists_every_entry_once`), `extract_real_tests.rs`, `glb_replace` (`the_sample_clients_rows_go_out_and_back`), `mesh_write` and `convert` real tests, and studio-tables `every_episode_6_weapon_list_becomes_it2_over_episode_8s_and_back`.
- One test of timing can fail when the PC is busy: `studio-sah` `a_file_another_program_holds_is_left_as_it_is_and_saved_once_it_is_let_go` (five tries, 150 ms apart). Run it alone before believing it.
- The 144 tests that read the sample clients are `#[ignore]` (2026-12-20): a plain `cargo test` never reads the samples, even with the folder named. The run with real files is its own start (`BUILD.md`, "Checks": `-- --ignored`, or the Git Bash line that names the 144 alone). A new test that reads the samples gets the same `#[ignore = "needs STUDIO_LEGACY_SAMPLES, …"]`, and its helper fails when the folder is not set. Tests of other real folders still return quietly without theirs (`ROADMAP.md`, gap 106).
- UI tests can't import `.tsx`, three.js or `lib/api` modules: the wiring of a save is tested by the text of its code. Never touch a `data-studio.exe` this session didn't start. A hook blocks any Bash command that names an environment file or a key path, even inside text it writes.
- The webview draws about 475 to 566 frames a second here: anything counted in whole milliseconds a frame must keep the part left over (`WholeMs`), and the game's own rule is counted from the time itself (`GameFrames`, `anim/frames.ts`).
- A session started in another worktree may edit this one only with the Edit and Write tools, never by a script; begin every Bash command with a `cd` into this worktree (a command that ends elsewhere throws the shell back).
- The harness's page reload must really reload: check the bundle's name against `dist/index.html`. A release build carries its own page (`http://tauri.localhost`), a debug build reads the Vite preview of `dist`.
- Pictures a second differ from run to run on the same build: compare milliseconds, and never measure while a test suite runs.
- With a terrain tool on, a press on a control over the picture is the control's (`useTerrain.ts` `onControl`); a new overlay that is not a button, a link, a field or `role=application` must be added there.
- While the generator's plan is looked at the tab takes no other edit, Undo included (`useMove3D.hold`), and `map.floor` answers the map's own ground (`beneath`); what is drawn on the plan asks `map.shownFloor`.
- `tests/ui/findButtons.txt` lists every button whose words end in "…" or "...": a new one fails `findRules.test.ts` until it is listed.
- The headless starts: a `.wld` alone needs `ep6` or `ep8` after its path. The view checks' counts are held in two places that must change together: `ASKED` in `viewChecks.ts` and `CHECKS` in `tests/ui/viewChecks.test.ts`. A command the page calls must be registered in `lib.rs` (or be the self-test's one in `self_test.rs`): `tests/ui/commands.test.ts` fails otherwise.
- Clippy warns on `unwrap`/`expect` in tests too: a test module or helper carries `#[allow(clippy::unwrap_used)]` (or `expect_used`), as the others do.
- The worktree's drive has under 4 GB free: a second `target` (a clean build) goes on another drive.

**Where:** repo `data-studio`, worktree `.claude/worktrees/shaiya-world-editor-69da4c`, branch `claude/shaiya-world-editor-69da4c`, five commits past `daff02a`. Code of sections 22 to 24 and the owed work: `src-tauri/src/legacy/map_edit.rs` (`ServerNpc`, `Op::RemoveRow.with_server`), `map_edit_rows.rs` (`remove`), `crates/studio-art/src/legacy/world_write/rows_npc.rs` (`remove_npc_at`), `src/features/servermap/halves.ts` (`serverNpc`, `serverStillHolds`), `clientHalf.ts`, `saveAs.ts`, `tools/picked.ts` (`npcHalves`), `tools/clientRows.ts` (`removedMany`), `src/features/legacy/LegacyMapEdit.tsx` (`save`), `src/features/table/useSave.ts` (`stage`); `anim/frames.ts` (`GameFrames`), `anim/PlayRate.tsx`, `anim/useMapMotion.ts`; `placeLines.ts` (`rangeOf`, `rangeCutWords`), `PlaceList.tsx`; `crates/studio-world/src/model_import.rs` (`plain_values`); `src/features/gameview/GameViewBar.tsx` (the tips). Section-20 code: `src-tauri/src/legacy/map_edit_steps.rs`, `legacy/changes/swap.rs`, `src/lib/legacy/mapEditApi.ts`, `servermap/HistoryPanel.tsx`, `servermap/tools/gestureLog.ts`. Section-19 code: `servermap/perf/`, `servermap/livePlaces.ts`, `servermap/clientScene.ts`, `servermap/pickBvh.ts`, `studio-worldview/src/` (`cull.rs`, `pick_tree.rs`, `counters.rs`). Section-21 code: `src-tauri/src/cli.rs`, `src-tauri/src/cli/`, `src-tauri/src/self_test.rs`, `src/features/selftest/`. Earlier sections: `servermap/generate/`, `servermap/terrain/`, `servermap/stamps/`, `servermap/effects/`, `servermap/anim/`, `src/features/effectInspect/`, `legacy/map_edit_ground.rs`, `studio-world/src/stamps.rs`. Papers: `ACCEPTANCE.md`, `TEST_RESULTS.md`, `ROADMAP.md` (gaps 1 to 106), `QUESTIONS.md` (sections 1 to 17), `FORMAT_SPEC.md`, `BUILD.md`, `README.md`, `docs/WORLD_EDITOR.md`.

## Task checkpoints

<!-- task:public-six-milestones -->
### Task: public-six-milestones
- Goal: Shaiya Data Studio public edition: deliver the brief's six milestones on local main (never pushed); order (owner, 2026-12-21): sound/text, performance, accessibility, pictures (all done), then the rest of the missing list.
- Checkout: shaiya-data-studio-phase-1-c19e85@65c37151
- Branch: claude/shaiya-data-studio-phase-1-c19e85
- Revision: a4f6d7cd41f1
- Dirty inputs: BUILD.md@57e08c06, ROADMAP.md@8a5fa73f, TEST_RESULTS.md@983ebcfd, crates/studio-worldview/src/cull_tests.rs@3bc795f2, crates/studio-worldview/src/draw_tests.rs@6ff9449f, crates/studio-worldview/src/pick_grid_tests.rs@726dbdd6, crates/studio-worldview/src/pick_tree_tests.rs@9d16a7f1, tests/ui/clients.test.ts@fd383664, tests/ui/compareRows.test.ts@cffd4117
- Verified: sound trim/level 59b35e9, text files 8bf91d3, performance 567946a, accessibility 190d4c4: full checks and real-app runs at those revisions (docs/PERFORMANCE.md, docs/ACCESSIBILITY.md).
- Verified: pictures (the commit after 190d4c4): fmt, clippy (0 warnings), cargo test --workspace 3,043 passed 0 failed, npm test:ui 1,790 passed, typecheck, release build; real-data test over every icon sheet of the four samples (0 refused, 0 pixels outside the icon changed).
- Verified: real exe on the EP4 scratch copy: "Replace picture…" and "Save as PNG…" through the real Windows dialog; 31 of 32 icons byte-equal after a replace; saved into data.saf and read back equal; EP4 icons draw whole; a KTX2 and a 3-frame GIF open from disk with their kind in words; 01.cur opens with hotspot boxes.
- Verified: comparison across clients (the commit after 7abce06): "Same item in another client…" and "give the first item this value" in Compare items; typecheck, npm test:ui 1,795 passed, fmt, clippy 0 warnings, cargo test --workspace 3,043 passed 0 failed, release build; real exe with the EP4 and EP5 scratch copies open: EP5's item beside EP4's (3 of 52 values differ), Level given to the EP4 item (table dirty, one undo step, record editor shows it), the EP5 table untouched and closed with the window, nothing given under text typed in the editor.
- Verified: JSON on the table clipboard (the commit after 1f2b64d): "Copy records as JSON" and JSON read by the record paste; fmt, clippy 0 warnings, cargo test --workspace 3,050 passed 0 failed, npm test:ui 1,796 passed, release build; real exe on the EP4 scratch copy: 2,000 real item records copied as JSON (79 ms) and pasted back over their rows change nothing (94 ms), an edited record changes its row and keeps its key, five malformed forms refused with the table unchanged, the row menu lists the entry.
- Verified: translation report for Episode 8 tables (the commit after 1551bf4): a Translations button on each table with text files; fmt, clippy 0 warnings, cargo test --workspace 3,056 passed 0 failed, npm test:ui 1,802 passed, release build; real exe on the EP8 scratch copy: items, 28,171 records, German 9 without a row and 9 repeated keys, Portuguese 12,059 empty texts paged 200 at a time (about 170 ms a page), compared with German instead, "Open in French" opens the table in French.
- Verified: data.spk "Save a changed copy" (never in place; changed files appended whole, every other sealed byte the source's own, copy read back before it gets its name). r48: fmt 0, clippy 0, cargo test --workspace 3,065 passed 0 failed 225 ignored, typecheck 0, test:ui 1,806 pass, git diff --check 0, release build OK. Real file (read only, copy in a temp folder): layout test, every file reads, a changed copy reads back with 51,968 files the same in both. Real exe on a scratch copy: compared a folder (2 changed, 1 new), saved in 7 to 14 s, the saved copy opens (51,971 files) and compares 3 the same, 0 changed.
- Verified: Compare for every list of records (monsters, skills by a chosen level, any rows), the same row from another open client, and the row as the old server's database has it. r51: fmt 0, clippy 0, cargo test --workspace 3,065 passed 0 failed, typecheck 0, test:ui 1,813 pass, git diff --check 0, release build OK. Real exe on scratch clients: 3 monsters compared from the grid menu; a level given to the first and undone; a monster added by the search; the same monster from a second client; the database column on a connected scratch SQLite (name, level, HP read; a value given back from it; both changes undone, table not dirty); two skills compared, level switched, a level's value given and undone; items as before.
- Verified: "Give several values" in the comparison (compareRows.ts takeMany, GiveMany.tsx): typecheck 0, test:ui 1,815 pass, release build OK; real exe on a scratch client: two items, 8 values listed with now and would-be, 7 ticked and given as one change, one Undo took all back, table not dirty.
- Verified: per-field account of a change of format for items and skills (episode_fields.rs: copied, moved, by column, filled in, cut short, no place; counts taken from the change's own "Not kept" list), shown in the Format menu's question and in Save in another format. r53/r54: fmt 0, clippy 0, cargo test --workspace 3,069 passed 0 failed, typecheck 0, test:ui 1,819 pass, git diff --check 0, release build OK. Real exe on a scratch copy of an Episode 6 client: Item.SData (23,685 items) into 81 bytes gave "20 no place, 2 cut short, 27 moved, 15 copied", 14 losing fields = the 14 "Not kept" lines; Cancel changed nothing. Real-sample conversion tests (read only): 36 passed.
- Verified: security review of origin/main..bee80a1 (one reviewer, read only): no secret, no owner path, no private-edition code, no binary or game-data fixture, SQL parameterised, no capability or CSP change; added dependencies ufbx 0.11.8 and @codemirror/merge 6.13.0. Its one MEDIUM finding, a private server's name in a test variable and three documents (17 lines in 10 files), is out of the tree; r55 on that tree: fmt 0, clippy 0, cargo test --workspace 3,069 passed 0 failed, typecheck 0, test:ui 1,819 pass, git diff --check 0.
- Unverified: nothing of the pictures piece tried in a running game; KTX2 and GIF opened from disk only, not from inside a client; cursor hotspot write not re-tested here.
- Unverified: EP8 22.dds/40.dds are 8 icons across where the grid names 4 (recorded in docs/FORMAT_MATRIX.md, not changed).
- Unverified: comparison against a database row, an older version of the same client, or Episode 8 (its items are in other files: said and refused); only items compare across clients, no monsters or skills; no insert/delete review or faction copy.
- Unverified: the JSON copy was not put on the Windows clipboard in the test run (it would have replaced the owner's clipboard): the command was called directly; Excel itself was not opened for the tab-separated round trip (its rules are covered by the clipboard tests).
- Unverified: "Copy these rows" was not clicked in the test run (it writes the Windows clipboard); only the item table's dialog was opened on real data, the other five tables by tests; the quests say they are matched by place and are not compared.
- Unverified: that the game accepts a copy the studio saved (never run); that the game reads a file kept whole above 262,144 packed bytes; header bytes 84 to 100 (kept as they are); how the game derives a piece's nonce (so the studio makes no pieces).
- Unverified: the guard that takes a column out when rows were added or removed (the window is modal, so no path in the app reaches it: covered by the unit test of `mayBeAnother` only); the database column for skills and products on a database that has those tables (the scratch database has none for skills).
- Unverified: the account for skills and for Episode 8's column files in the real app (unit tests only). Monsters, quests and the small tables have no per-field account. One real-sample test outside this change fails: raw_file::format_real_tests::every_episode_6_weapon_list_becomes_it2_over_episode_8s_and_back (an Episode 6 .itm has no file of its name in the Episode 8 sample; the panic is at that lookup, before any conversion runs).
- Unverified: the review did not cover a4f6d7c and this commit (read by the main session only), each of the 63 new commands, or cargo/npm audit. The name is still in three unpushed commits' history (0d1b4d6, 9789a9a, 4fb4ebb) and in nine files of origin/main's public history, which docs/PROGRESS.md plans to rewrite with the owner's yes.
- Decision: data.spk stays read only; icon rows are counted from the sheet; GIF and KTX2 are never written (rulings 2026-12-21, docs/FORMAT_MATRIX.md).
- Decision: docs/FORMAT_MATRIX.md, ruling of 2026-12-21, replaces "data.spk has no writer": a copy writer exists, labelled as not tried in the game on the dialog and in the result.
- Decision: an older version of a table is already compared by More, "Compare with a file…": no second way was added. The record editor's "Compare with…" stays items only (a monster's editor holds server-side values in its draft).
- Decision: insert/delete review already exists in "Compare with a file…" (ChangedFields.tsx: "Only here" → Remove this row, "Only there" → Add this row, one line at a time); nothing was added for it.
- Gotcha: the app's invoke is locked (isolation), so a file dialog cannot be stood in for in the page: a small script answers the dialog of the scratch app by window messages, with Windows-style paths. Save is refused while a table of the client is open.
- Gotcha: clippy wants as_chunks::<4>() not chunks_exact(4); cargo test takes one name filter.
- Gotcha: a table no tab shows has not read its client's names (GridView.namesLate): read them first (readNames) or a number without its name reads as a difference.
- Gotcha: a studio started from target/release blocks the build's exe; build with CARGO_TARGET_DIR=<worktree>/target/alt instead. A native folder picker answered by my dialog script needs up to three answers.
- Gotcha: pushing as it is publishes those three commits with the name in their history; the tip is clean.
- Question: [answered] SPK write: do you have a real data.spk (version 3) I may read on this PC, and may a copy saved by the studio be tried in its game client? | options: yes, here is its path / no, leave data.spk read only | recommendation: leave it read only until a real file is here; four fields of the format are not known and a guess would make a client that does not start | blocks: data.spk write and repack only => Owner, 2026-12-21: answered with the path of a real client's game folder that holds a data.spk (the path is kept out of this file). That allows reading it. Trying a saved copy in the game client was not answered: still open, the game is not run.
- Question: [open] SPK write, second half: may a copy of the game folder with a data.spk saved by the studio be started (its game.exe) to prove the client accepts it? | options: yes, you start it yourself / yes, the studio session may start it / no | recommendation: you start it yourself on a copy, since the brief says bundled game programs are not run | blocks: only the claim 'the game accepts a data.spk the studio saved'
- Next: the owner's yes for the push, with their choice about that history.
<!-- /task:public-six-milestones -->
