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
- Goal: Shaiya Data Studio public edition: deliver the brief's six milestones on local main. Owner, 2026-12-21: "do #3 (visual editors for each family) next and then continue in whatever order you feel is best". Push only on a fresh yes.
- Checkout: shaiya-data-studio-phase-1-c19e85@65c37151
- Branch: claude/shaiya-data-studio-phase-1-c19e85
- Revision: 27265e7beb9f
- Dirty inputs: CHANGELOG.md@2a732a84, crates/studio-tables/src/sdata.rs@b30a1ac1, crates/studio-tables/src/sdata/file.rs@c4b2494f, crates/studio-tables/src/sdata/unknown.rs@5ed51e2b, docs/FORMAT_MATRIX.md@a55c34e6
- Verified: everything up to de3194b is pushed (origin/main). Local main is ahead by 04e32ed (episode profiles), b470746 (size limits), 0be9186 (visual editors), 4a41333 (audit fix), 00ac544 (guild house, scale by map, templates), 55d3c99 (model document), 32cbf48 (clone with preview and linked rows), 6f2d3d0 (weapon/shield clone's own files), b35c746 (d4: Create new looks at the row, random boxes), 0ded44e (d5: armour clone's own files), and the d6 commit (a cloned item's own icon). Nothing pushed since de3194b.
- Verified: real armour lists: EP4 and EP5 have 16 lists per part, all the same length; EP6 has 246 to 249 rows per list, lengths differ between bodies, and rows with mesh -1 are real client data. Item.model is a ubyte.
- Verified: real costumes (temporary read-only survey of a scratch copy of the EP6 sample, removed again): DualLayerClothes has 249 records, index 1..=250, so models 59 and 251..=255 are the only free ones (the item's model is a byte); parts are upper, hand, lower, foot, face, helmet; face is 0 in every record, 18 records have 0 for a body part and 21 for the helmet; the rows go up to 246; every body's list of each part has 246 rows (one body 249), the face lists 8; the first costume item is worn by 24 race/job/sex combinations (8 distinct bodies). An EP6 scratch copy is at <scratchpad>/ep6copy (start-app-ep6.ps1).
- Verified: slices d4 to d7 (clone with preview and linked rows, own files for weapons, armour and costumes, own icon) are committed on local main with their checks green at each commit, each tried in the real exe on scratch copies and reviewed (details in git history and CHANGELOG): d6 = 0c4b443, d7 = 72849e6 (r175: cargo test 3,185 passed / 0 failed, test:ui 1,903; real EP6: costume copy made, undone, redone, saved into the client and drawn from its own files).
- Verified: slice e1 (quest Flow view, brief line 121) COMMITTED as 6d6bbc9: r182 cargo test 3,190 passed / 0 failed, test:ui 1,915; real EP6 quests tried in the exe; react-reviewer one round, 1 HIGH + 6 MEDIUM fixed.
- Verified: survey 2026-12-22 in the real exe: every .SData of the EP4, EP5, EP6 and EP8 scratch clients opens editable with a known schema (8, 9, 13 and 23 files); a made-up Mystery.SData and DBMysteryData.SData are refused with the list of known names (sdata/file.rs:65). So brief line 125 has no real unknown table to work on.
- Verified: slice e2 "a costume table row is drawn" (brief line 124): r190 on the final tree: fmt 0, clippy 0 warnings, cargo test --workspace 3,197 passed / 0 failed / 225 ignored, typecheck 0, test:ui 1,915 pass / 0 fail, diff --check 0, release build ok; 7 stage tests (commands/legacy_stage/costume_row_tests.rs). Real exe: EP6 row 0 (Bunny Costume) on a Human Fighter and a Vail woman, a typed part drawn before Apply, rows past the lists said (one, and all six = refusal with the reasons), F6 opens a model tab; EP8: both costume tables draw, the older file says the game reads the other. rust-reviewer (sonnet) one round: nothing HIGH; 1 MEDIUM + 1 LOW fixed.
- Verified: e2 COMMITTED as 5d7d191 on local main (14 ahead of origin/main de3194b, nothing pushed); its release build (r190) is placed as "data-studio (newest, 2026-12-22).exe" in the public tools folder, SHA-256 0D9E222A49CBF6F9DAE4AE8004A256B78D90D249DFBE8732D3ADE2EDB2A99606, 72,108,032 bytes.
- Verified: slice e3 (brief milestone 3 "Prove it": form coverage by schema): tests/ui/formCoverage.test.ts, 5 tests, holds every form to the built-in layout: no form names a field its row lacks (a monster's server side = monsterEx's fields), every field has a place for every row kind, 9 row types have no form, 34 fields of 10 types are named by no form (listed in the test). r191: typecheck 0, test:ui 1,920 pass / 0 fail, diff --check 0. No Rust or page source changed, so no new build.
- Verified: slice e4 (brief line 125, "expose exactly what is blocked"): the refusal of an .SData by an unknown name says what the file holds (sdata/unknown.rs, 4 tests): r193 fmt 0, clippy 0 warnings, cargo test --workspace 3,201 passed / 0 failed / 225 ignored, diff --check 0, release build ok; read in the real exe on two made-up files. Page untouched since r191 (test:ui 1,920).
- Unverified: carried over: clone on Episode 6/8 and a cash-shop place in the app; scale-by-map with a linked server folder or database; the profile dialog on Episode 8 or a project; two #[ignore] real-sample tests fail because the Episode 6 sample client was saved into on 2026-12-15; one full-suite run beside a release build failed a world-editor temp-name test (run the suite alone).
- Unverified: the security review covered origin/main..bee80a1 only. A private server's name is still in the history of three pushed commits and nine older files; a rewrite needs the owner's yes (not to be asked again unprompted).
- Unverified: d7: an Episode 8 client in the app (unit-tested with a generated table); the "changed again" and "taken out" refusals in the app (unit-tested); nothing tried in a running game. Real finding: the official EP6 costume type has all 255 item ids in use and one costume number (59) free.
- Unverified: e1: an Episode 8 or Episode 4/5 quest table in the app; a read-only table (the pencil's focus fallback) and a list that fails to load (pinned by source tests only); colour codes are marked, not drawn in the game's colours (no evidence which colour each number is in quest windows).
- Unverified: older slices in the app (details were in earlier records, in git history of STATE.md): d4 a kept template in the form, copying a box; d5 a list filled with empty rows; d6 an item whose sheet has a fallback. e2: an armour look against an empty list (fixed by construction, no test); a draft on the EP8 costume table in the page.
- Decision: a clone's own things: one change-list hold shared by look and icon (legacy/clone_own.rs: hold, stage, back); clone_skin.rs (files of its own: weapon/shield by name, armour by ending over every wearer's list), clone_icon.rs (icon). clone_with changes the other tables first, the copy's table last, stages the files LAST, and takes every table back on any error.
- Decision: ListStep::of_files (changes/step.rs, entry None) = the action's own files, Adds and Replaces. Undo/Redo: a row gone from the list is skipped; a Replace is not put in while a live change of that file that is not the step's own is there (note FILES_LEFT / FILES_LEFT_REDO); a lost change is ignored; a taken-out Replace lets Undo bring the earlier change back; refused while the replaced file is open in a tab; files stay when a table saved since names them or the client moved on.
- Decision: d6 icon: the first icon of the original's sheet that no row of the item table draws (an empty one first; booked under the sheet and its fallback), filled with the original's picture, the copy's Icon set to it; expect + blank from the preview refuse a stale copy; a typed Icon with the box ticked is refused.
- Decision: d4 built-in "templates" ruling: no universal built-in values; "validated" means the row is tried and looked at against this table and client before it is made. A random box is a kind by use (special 0x2a), contents in word24.
- Decision: the 3D view of files that are only staged Adds is DEFERRED (not dropped): every view finds files by entry number (about 40 call sites); it needs a file-handle redesign.
- Decision: d7 costume: types 150/151, record under the first index in 1..=255 that no record has and no costume item names; one new row number per covered part on every wearer body; costume table and lists are rewritten as Replace changes (changes_table::edited), never opened as tabs. "tied" files (StepFile.tied) step all or nothing: a foreign live Replace refuses; all taken out: Undo steps tables only, Redo refuses; ListStep.in_place + files_there: Redo after an Undo that left the files steps tables only.
- Decision: e1: links are read in Rust (Session::quest_links, command table_quest_links, read only), words and rules in questFlow.ts, view QuestFlowView.tsx inside QuestForm after the Quest lines; the flow writes nothing. Real-data rules: an empty row is no quest; every required quest past the table = switched off (official files use 9999), list faults then warn; no NPC named is a statement, not a fault.
- Decision: e2: looks::wanted gives a DLCL row ItemLook::Costume on any of the 24 characters; the open table (draft in it) answers both costume table paths in legacy_stage; TransformModel rows are NOT drawn: which character's lists the game takes a transformation's rows from was not read from the game. An unknown table gets no generic layout yet: EP8 DB* files name their own columns (sdata/ep8.rs Data::parse), so a by-column editor for an unknown DB*Data.SData is feasible and is the next candidate; an older unknown .SData has no self-description.
- Gotcha: start the scratch app from the PowerShell tool (start-app.ps1), never through a pipe in Bash. Build with CARGO_TARGET_DIR=<worktree>/target/alt. Do not edit source while a build or test run is going. Scratchpad scripts: rlib.js, nr1.js, iq0.js + icon1.js (clone form with the icon box), ar2.js / ar2b.js (Create / Copy over), icon2.js (compare two icons of a sheet), icon3.js / icon4.js (undo, redo), st.js.
- Gotcha: a table's id changes when its tab is closed and reopened; the page refuses the client's Save while its tables are open in tabs. EP4 scratch: weapon types are full (a copy goes over an unnamed row such as 1:3), armour type 67 has room.
- Gotcha: rows_still refuses only when BOTH revision and shape differ from what was seen; tests/ui/seen.test.ts pins where Create and the look check it.
- Gotcha: LOW left: the change list words a studio-made file as "saved from its editor"; the open-tab refusal also fires when the step would leave the sheet alone; a tab opened between that check and the change (same gap as the change list's own Undo); a sheet deleted in the change list refuses the table's Undo until undone there; a sheet that is only a staged Add is not seen by the free-icon scan; the free-ending search can re-read the change list many times; plan lists are re-announced while typing.
- Gotcha: client_table() locks the open tables: calling it inside with_doc deadlocks (the survey did).
- Gotcha: LOW left from d7 review: a new costume row number ignores armour items whose Model points past their list (armour copies have the same gap); after Undo(files stay) of two copies and a table save, Undo of copy 1 alone is refused with a way out. Calling legacy_save directly leaves the page's file list stale: restart or use the page's Save.
- Question: [answered] SPK write: do you have a real data.spk (version 3) I may read on this PC, and may a copy saved by the studio be tried in its game client? | options: yes, here is its path / no, leave data.spk read only | recommendation: leave it read only until a real file is here; four fields of the format are not known and a guess would make a client that does not start | blocks: data.spk write and repack only => Owner, 2026-12-21: answered with the path of a real client's game folder that holds a data.spk (the path is kept out of this file). That allows reading it. Trying a saved copy in the game client was not answered: still open, the game is not run.
- Question: [open] SPK write, second half: may a copy of the game folder with a data.spk saved by the studio be started (its game.exe) to prove the client accepts it? | options: yes, you start it yourself / yes, the studio session may start it / no | recommendation: you start it yourself on a copy, since the brief says bundled game programs are not run | blocks: only the claim 'the game accepts a data.spk the studio saved'
- Next: slice e3 (brief line 125): an Episode 8 DB*Data.SData the studio has no form for opens by its own columns (names from the file, 8-byte cells, the same bytes back when unchanged); an older unknown .SData says what its bytes are (envelope or not, size, whether it reads as a count and equal records) in place of the list of names. Then 3D of staged new files. No push without a fresh yes.
<!-- /task:public-six-milestones -->
