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

**Still the owner's:** pushing and any release, only on their word; before either, a security review of the public/private boundary (it has `git grep NotoriousCaptureData` to look at), signed installers and a try on a clean machine.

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
- Goal: Shaiya Data Studio public edition, the owner's six-milestone brief; work the "still missing" list in the agreed order.
- Checkout: shaiya-data-studio-phase-1-c19e85@65c37151
- Branch: claude/shaiya-data-studio-phase-1-c19e85
- Revision: 74e6bb6faf13
- Dirty inputs: CHANGELOG.md@045f9a82, crates/studio-tables/src/server_link.rs@7a9cc4c0, src-tauri/src/commands/legacy_db.rs@6e8ff377, src-tauri/src/legacy/db/edit.rs@b480c756, src-tauri/src/legacy/db/mod.rs@08585269, src-tauri/src/legacy/db/rows.rs@ffdfd062, src-tauri/src/legacy/db/rows_tests.rs@2241a99c, src-tauri/src/legacy/db/save.rs@039b04f1, src-tauri/src/legacy/db/save_tests.rs@f54fecca, src-tauri/src/legacy/db/sync.rs@ada3fcdc, src-tauri/src/legacy/db/sync_tests.rs@444a20a4, src/components/cloneRules.ts@96b89af0, src/features/legacy/dbPairs.ts@b8585ff9, src/features/review/AddRows.tsx@95034ace, src/features/review/ReviewChanges.tsx@810df90b, src/features/review/rules.ts@f9fa3ed1, src/lib/legacy/dbApi.ts@94e8b159, tests/ui/legacyDbPairs.test.ts@b617d0ab, tests/ui/review.test.ts@900daaa3
- Verified: local main = ae67d1d (clone in Quick edit, scale several columns, scale the server's EXP/gold/drop rates through Review changes); fmt, clippy 0, 2,979 Rust tests with real data 0 failed, 1,749 page tests, npm build, diff check at that revision.
- Verified: real app on the EP4 copy + scratch SQLite: item cloned over an unused row and undone; HP scaled for a level range and undone; 5 server values scaled, kept, reviewed, saved and read back with sqlite3.
- Verified: public folder data-studio.exe is the ae67d1d build (SHA-256 47A66FA6...E1604E, same as target); the previous one kept as data-studio-2026-12-21-afternoon.exe.
- Verified: "Where it is used" for an item in Quick edit (merchants, quests, cash shop, sets; take out of a merchant, put into a merchant, show the NPC or quest): real app on the EP4 copy, each path run; 2,983 Rust tests with real data 0 failed, 1,754 page tests.
- Verified: model files both ways on local main cf58cbb (FBX in c728407, gltf/obj in d14bd5a, export of gltf/fbx/obj in cf58cbb); fmt, clippy, typecheck, test:ui 1754, cargo test --workspace (app 1147, art 363), npm build, release build all pass at cf58cbb
- Verified: real-data test every_creature_plays_from_its_fbx_as_from_its_glb: 5,023 creatures of EP4/EP5/EP6/EP8, at most 0.0052 apart; real exe on the EP4 copy exports an item as 4 kinds and a monster as gltf/fbx and puts them back, one Undo
- Verified: public folder exe is the cf58cbb build, SHA-256 96CB7A28...49BD8E; previous kept as "data-studio (where used, 2026-12-21).exe"
- Verified: item into/out of a quest's rewards and a cash shop product from "Where it is used", local main 5784ab4; test:ui 1757, typecheck, npm build pass; real exe on the EP4 copy put, refused and took out in Cash.SData and NpcQuest.SData (values read back)
- Verified: public folder exe is the 5784ab4 build, SHA-256 C264FEFC...5D599842; previous kept as "data-studio (model files, 2026-12-21).exe"
- Verified: find and replace with Ctrl+H and "any case", local main 7a88d4f; cargo test --workspace, clippy, fmt, test:ui 1758, npm build pass; real exe on the EP4 copy replaced "wolf" in 38 monster names and one undo took it back
- Verified: public folder exe is the 7a88d4f build, SHA-256 52ABC2DA...1B64D507; previous kept as "data-studio (quests and cash shop, 2026-12-21).exe"
- Verified: "Check tables" and the client's three checks in the Problems drawer, local main 4e5dd86; fmt, clippy, cargo test --workspace (26 results ok, 0 failed), test:ui 1762, build pass; real exe on the EP4 copy found one unsaved wrong quest number and opened it on its Id cell
- Verified: public folder exe is the 4e5dd86 build; previous kept as "data-studio (find and replace, 2026-12-21).exe"
- Verified: a client's Properties says which episode its tables fit, local main 74e6bb6; the four sample clients name exactly 4, 5, 6 and 8; full checks pass (27 Rust results ok, test:ui 1764); real exe on the EP4 copy shows "Episode 4" with eight tables
- Verified: public folder exe is the 74e6bb6 build; previous kept as "data-studio (problems list, 2026-12-21).exe"
- Verified: Review changes adds a changed record's row to the database (INSERT in the save's transaction, model row, undo DELETE); fake-database and real SQLite tests (rows_tests.rs, 4); full checks pass (26 Rust results ok, app 1156; test:ui 1765); real exe on the EP4 copy: item copied over 1:3, "Add Test Dagger" like row 1001 wrote (1003, Test Dagger, 1, 3, 70, 1200, 5, old) into a scratch SQLite file, and the kept undo script removed it on a copy and left a row changed since alone
- Unverified: real SQL Server / PostgreSQL never used; the server-file write only by tests (this PC's live guard refuses it in the app).
- Unverified: any .fbx made by Blender/3ds Max/Maya; the studio's text .fbx opened in those programs; binary FBX is not written
- Unverified: the EP8 item mall (DBItemSellData) in "Put it into a cash shop product"; only the classic Cash.SData was run
- Unverified: Check tables on a client with real errors (the four originals have none); the drawer's lists with thousands of lines
- Unverified: a row added on real SQL Server or PostgreSQL (no such server here); a model column of a date or other non-number, non-text type; a skill's levels added in the real app
- Decision: owner 2026-12-21: go in the order given; dependencies are authorized (say which and why). Nothing is pushed.
- Decision: database rows are never removed by the studio (server_link.rs compare: players may hold them); an add is off until ticked
- Gotcha: file names that differ only in case clash on Windows (ScaleServer.tsx vs scaleServer.ts): name rules files differently.
- Gotcha: the app's preferences.json and recent-projects.json are always the real ones (APPDATA does not redirect them): in test runs never switch a preference, never open or create a project, never print preferences.
- Gotcha: cargo test relinks the debug exe, and a release build's page is the one Vite built at its start: run the app from a copy, and rebuild after page edits.
- Gotcha: a scripted click under an open dialog makes states a user cannot reach; do not read them as app faults.
- Gotcha: ufbx 0.11.8 gives a take the next element's curve for a property it does not key (worked round by held() + create_anim in model/fbx.rs); its Rust binding frees StringOpt::Owned names in an owned list (lend names from the scene)
- Gotcha: the secret-path hook also blocks a grep pattern that names the keys folder; leave that word out of private-text greps
- Gotcha: never start the exe in the public folder (it runs on the owner's real profile); one start with an unknown argument exited at once and wrote no profile file (checked by file times)
- Gotcha: 2026-12-21 11:29 the owner's studio runs from the public folder (the 4e5dd86 build): data-studio.exe there was NOT replaced; the 74e6bb6 build is beside it as "data-studio (newest, 2026-12-21).exe" (SHA-256 57BDD6E5...52F8AA14). Swap it in only once that studio is closed
- Question: [open] SPK write: do you have a real data.spk (version 3) I may read on this PC, and may a copy saved by the studio be tried in its game client? | options: yes, here is its path / no, leave data.spk read only | recommendation: leave it read only until a real file is here; four fields of the format are not known and a guess would make a client that does not start | blocks: data.spk write and repack only
- Next: SPK write, then media, performance measurements, accessibility
<!-- /task:public-six-milestones -->
