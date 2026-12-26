# Public Edition: progress ledger

The source of truth for the Public Edition program. Re-read it after any context reset.
- Facts: `docs/AUDIT.md`
- Tiers: `docs/FORMAT_MATRIX.md`
- Decisions: `docs/ARCHITECTURE.md`

## Phases

| Phase | Scope (short) | State |
|---|---|---|
| 0 | Ground-truth audit + four ledgers | **Done** 2026-12-19 (this commit) |
| 1 | Public-boundary fixes, design system, onboarding + demo sandbox, project v5, 3-zone shell, journal + history, Windows hardening | Planned, awaiting the owner's green light and the answers below |
| 2 | Profiles/fork registry, canonical column catalog, guards, synthetic corpus, Quick Edit 2.0 + Rust index. Size work targets the real **16 MiB** SData cap (`studio-base/src/sdata/envelope.rs:12`), not 32 MiB. | Planned |
| 3 | Visual editors, power grid, DB sync (mapping, rollback scripts, restart checklist) | Planned |
| 4 | 3D editor, VFX, icon renderer, OBJ export, FBX bridge | Planned |
| 5 | Archives/patch publisher, `UpdateVersion.ini`, `data.spk`, localization | Planned |
| 6 | `studio-cli`, `.shstudio-pack`, benchmarks, license file, a11y and zero-stub sweep | Planned |

## Baseline (2026-12-19, commit `b515d54`, this worktree)

| Check | Result |
|---|---|
| `npm run typecheck` | exit 0 |
| `npm run test:ui` | 1,233 / 1,233 pass |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets` | exit 0, 0 warnings |
| `cargo test --workspace` | 2,748 passed, 0 failed, 65 ignored (corpus- or release-only) across 45 test binaries; whole gate ≈ 9 m 37 s on a cold `target` |
| Real-client tests | not run: no `STUDIO_LEGACY_SAMPLES` / `SHAIYA_CORPUS_DIR` set in this run, so they skip |
| Benchmarks | none exist yet; Phase 2 adds the first (`bench` for 100k-row filter/search) |

## Owner decisions (2026-12-19)

1. **`data.spk` keys (revised the same day):** the official client's four keys stay built in, so a standard client
   opens out of the box. A private server's keys are only ever user-supplied: a key file set under Keys, kept as a
   path and tried before the built-in keys. They are never bundled. Tests also use synthetic keys made in code;
   real-client checks stay behind env vars. The keys are not scrubbed from history.
2. **Owner path in public tests:** the real-data test files look up their corpus from `SHAIYA_CORPUS_DIR` only,
   with no drive fallback and no private names. The true count is 9 files, 8 of them inside the world-editor fence
   (first counted as 11 and 7 by mistake). A narrow exception allows editing the fenced files for the corpus-lookup
   lines only.
3. **GLB:** keep the hand-written reader and writer.
4. **Database passwords:** ask every time (default). Credential Manager would only ever be an opt-in
   "Remember password" toggle (ADR-06).
5. **FBX:** a local Blender CLI bridge, started with an argv list (no shell string), with zero `unsafe` in core
   crates and a clear status when Blender is missing (ADR-07).
6. **SData size:** the cap is 16 MiB (Phase 2 row).

## Open questions (do not block Phase 1)

1. **Product name.** The brief says "Shaiya Data Studio" and `shaiya-studio-cli`. "Shaiya" is a third-party
   trademark, and a rename moves the settings folder (`dev.datastudio.app`). Recommended: keep "Data Studio", say
   "for Shaiya" in descriptions, and name the CLI `data-studio-cli`.
2. **Project file** (ADR-12). Recommended: extend `data-studio-project.json` to v5, with `.shstudio-proj` at most as
   an alias extension, rather than a second format.
3. **License tooling.** Recommended: install `cargo-deny` as a local dev tool (not a dependency) in Phase 6 to gate
   licenses and advisories, and generate a third-party NOTICE file for releases.
4. **Episode labels without evidence.** Recommended: EP4.5, EP7 and EP9+ start as profile labels over the nearest
   proven layout (EP4/EP6/EP8). Each becomes its own layout only when real files prove a difference; until then,
   writes go through the proven layout's byte-exact self-check (ADR-01).

## Git history: already published, needs a scrub

The tree no longer holds the owner's corpus path, but **`origin/main` already does** (checked 2026-12-19): 7 commits
whose real-data tests (and one ledger) named the owner's local corpus folder, a private-named variable and a private
test label. The official `data.spk` keys stay, in the tree and in history (decision 1).

Taking the private name back:
1. Rewrite a separate copy (only the folder path, the variable and the label, in files and commit messages), review
   it, and rebase this branch onto it. A dry run is in `history-rewrite/` beside this repo (see its `README.md`).
2. Force-push `main`: only with the owner's yes.
3. Ask GitHub Support to purge cached views of the old commits.

Forks and clones made before the rewrite keep the old history.

## Phase 1: file-level targets (vertical slices, in order)

Each slice ships Rust + IPC + typed TS + UI + tests, and ends with the verification gate.

| # | Slice | Files (existing unless marked new) | Done when |
|---|---|---|---|
| 1.1a ✅ | `data.spk` keys: built-in official keys plus a user key file (revised) | `spk.rs` (`read_file`, `from_spk_first`), the `data.spk` open path in `src-tauri`, the Keys dialog | no key constants in the tree; `data.spk` opens with a user key file/profile; tests use synthetic keys; a clear message when no key is set |
| 1.1b ✅, 1.1c | Public-boundary cleanup (approved) | 1.1b: the 9 real-data test files (done: `SHAIYA_CORPUS_DIR` only). 1.1c: `studio-formats/src/registry.rs` (stale `ReadOnly` on 3DC/3DO/ANI/EFT/DG); `studio-art/src/legacy/mod.rs:5` doc | no owner path in the repo; registry matches FORMAT_MATRIX; a test asserts that registry levels agree with the writers |
| 1.2 ✅ | Locked-file messages for table saves (A3) | move the `IN_USE` mapping from `studio-sah/src/sah/edit.rs:30` into `studio-base` (new `io_problem.rs`); use it in `src-tauri/src/commands/table_files.rs`, `legacy/server.rs`, `folder_write.rs` | a save onto a file held open without sharing (test opens it with share mode 0) returns "…is open in another program (the game, ps_game or ps_dbAgent?): close it, then save again". The typed edits stay in the session. |
| 1.3 | Crash-recovery journal (ADR-03, A4) | `studio-tables/src/tables/session.rs` (step hook), new `studio-tables/src/tables/journal.rs`, `src-tauri/src/legacy/places.rs`, `src-tauri/src/commands/tables.rs`, `src/features/table/*` (recover banner) | tests: kill-and-replay, base-hash mismatch kept aside, refused step stops replay, journal removed on save |
| 1.4 | Named undo history panel (ADR-03) | `session.rs` (labels on `Edit::Group`), `src-tauri/src/undo_group.rs`, new `src/features/history/HistoryPanel.tsx` | labels on every step kind; panel lists cross-table steps; selective revert only when cells are untouched later (test) |
| 1.5 | Shell: status bar, rail, drawer, keys | `src/components/Shell.tsx`, `src/App.tsx`, `src/features/table/shortcuts.ts`, new `src/components/KeyMap.tsx`, `src/stores/app.ts` | status bar shows client, episode, live lock, DB engine + mode, unsaved count, problems count, jobs; Ctrl+B collapses the rail; Ctrl+J opens Problems; `?` lists every shortcut from the one shortcuts table (`tests/ui/shortcuts.test.ts` extended); the right drawer holds Inspector, Used by, Problems, Diff and History |
| 1.6 | Tabs: pin, drag-reorder, split H/V (pop-out deferred to its own slice) | `Shell.tsx`, `src/components/tabRules.ts`, `TabMenu.tsx`, `src/stores/app.ts` | pure-logic tests for order, pin and split state; the dirty dot is kept; keyboard parity |
| 1.7 | Design system pass | `src/styles/index.css`, `studio.css`, `src/lib/theme.ts` | app-wide Compact/Comfortable density; "follow system" theme; non-colour glyph + label on every diff/drift/severity cue; gold accent used only for selection, focus and primary actions (audit list in PR) |
| 1.8 | Demo sandbox (ADR-11) | new `fixtures` feature module in `studio-tables` + `studio-sah`; new command in `src-tauri/src/commands/project.rs`; `src/features/Welcome.tsx` | "Open demo workspace" creates and opens a generated client with no game files; a CI-safe test builds it and opens every table; the status bar shows Demo |
| 1.9 | Project v5 + environments + live lock framing (ADR-12) | `src-tauri/src/project.rs`, `commands/project.rs`, `prefs.rs`, `src/features/Welcome.tsx`, `Shell.tsx` | v4 files open and upgrade on save only; tests for v4 → v5, a refused newer version, the live lock on by default |
| 1.10 | Model viewport context-loss recovery (A5) | `src/components/ModelViewport.tsx` (pattern from `MapStage.tsx:225`, which stays untouched) | lost/restored handled; viewport rebuilds from Rust state; logic test for the rebuild path |
| 1.11 | Swallowed-failure review | `src/App.tsx:116,119` and the other 43 `.catch(() => undefined)` | each one either reports to Messages or carries a one-line reason |

Not in Phase 1, on purpose: multi-window pop-out (it needs a second Tauri window and capability, so it gets its own
slice); long-path `\\?\` work beyond what extract already does (A8 is low and goes with the Phase 5 archive work).

## Known limitations (carried)

See `AUDIT.md` §3 and §4. Short list:
- no `UpdateVersion.ini`;
- `data.spk` read-only;
- no OBJ export or FBX;
- no SMOD/VANI/3DE/SEFF writers;
- no BC2 encoder;
- SData cap 16 MiB;
- no 1256 / UTF-16LE table codepages;
- DB fixed to the `PS_GameDefs` shape;
- `studio-sah` and `studio-patch` do not compile off Windows.

## Milestones after the audit of 2026-12-21 (revision `de3194b`)

The audit of 2026-12-21 replaced the order of the phases above with nine milestones. A feature that is expensive, hard
or not carried by the game's own files is never removed from this plan: it gets a place, and what the game's export
does with it is said apart. The world editor is the floor for every screen, not the aim.

| # | Milestone | State |
|---|---|---|
| M1 | Safe item edit, from the search to the check: crash journal for tables, a guard on every edit, one review plan, Review as a pane with Verify, the write-target line, Quick Edit fixes | **In work** (approved 2026-12-21) |
| M2 | The redesign of the whole studio (the owner's brief of 2026-12-22): a design system, a workspace of docks, panes and panels for every document, every surface looked at and redesigned, proof on the real program. Tracked in `docs/REDESIGN.md` | **In work**: the design system's colour, type, corner and motion rules are named and counted by tests, with a sample page in the program; the window has its title line with menus and the write destination; a client's pages are listed once; Home, the tables list and the files page are redesigned. **As of 2026-12-26** (Direction D v31, the owner's order of 2026-12-23): the frame, the rail, the record pages, Compare, the texture, sound, model and effect pages, the change centre and the layouts are built and were walked in the real program, 38 stops in dark and light at 1500 and 1100, none wider than its window; an independent review found 6 of 35 stops close to their v31 picture, 21 different and 8 without one, so M2 is not a page-for-page match. What is left is listed in `docs/REDESIGN.md`, section 0, "What the three reviews of the final walk said" |
| M3 | Proof: the format levels and the compatibility table made from the writers and their tests, real database engines that are thrown away after, the owner's game checklist, a build named by its revision | **In work** beside M1: 204 proofs, by operation, by episode profile and by text encoding; the real engines run and cleaned up after; real-file proofs wait for the Episode 8 sample's missing `data.saf` |
| M4 | Search over every open client, what a change touches, one plan over several tables, named history | **Built and checked 2026-12-22 (approved that day; not committed, not released).** Find over every open client (exact numbers, parts, near misses, qualifiers, ranking, keys); "what uses this" and "what this uses" with five states and a coverage document (`docs/DEPENDENCIES.md`); what a change reaches, direct and through others, with severity and the other clients; Repair references (dry run, a tick per change, one Undo); the same record in two clients with values taken across; Review all over every changed table; named snapshots that outlast a restart. 100% of the supported references of the seeded fixture found, 0 wrong; the unsupported ones are listed apart. Completed to the owner's brief of 2026-12-22 ("M4 completion and verification"): files, texts and maps in "what uses this" both ways; a removal or a new number asked about in the backend; a repair that is all of its tables or none, also across a crash, and one Undo again after recovery; Find told apart for clients named alike; Review all with an outcome and a destination per document; history refusals. Run in the real window on sample clients and disposable copies, debug and release builds; an independent review of the finished work (two reviewers, 25 findings, no critical; the two high ones and the confirmed medium ones fixed with tests). Not checked in the game (the owner's checks) and Episode 8 not run in the real window (the sample lacks its `data.saf`) |
| M5 | A form for every table family, a translation editor | **Built and checked 2026-12-23, not committed, not game-checked** (`docs/ACCEPTANCE.md`, "M5"; `docs/FIELD_COVERAGE.md`). Episode 8 was not run on a real client: the sample has no `data.saf` |
| M6 | One asset document for models, one viewer with undo, FBX read in the jailed helper | **In work**: an `.fbx` is read in a jailed child of the studio's own exe, in an AppContainer profile of its own, and never in the studio's process (`crates/studio-art/src/model/fbx_host.rs`; 7 unit tests, 5 with a real jailed child). A security review found nothing critical or high; its three medium findings are corrected (only a picture's own file name is read for the child; memory is taken as bytes arrive and the model is capped at the caller's limit; a profile apart from the script host's). Of its three low findings two are closed (one read at a time in a process; a refusal always labelled as about the FBX model); left: `--fbx-host` started by hand reads unjailed at the caller's own rights. The item model's document is in (from its file or a row; steps, undo, redo, preview, change list), and since 2026-12-22 a model file (`.glb`, `.gltf`, `.fbx`, `.obj`) is one undoable step of it, seen in the real window. Not done: one viewer for both routes, a document for character meshes and clips |
| M7 | Modeling for Shaiya first (polygons, UV, painting, three-bone skinning, clips, icon from the model); then sculpting, retopology, material graphs, procedural modeling, simulation and advanced rendering, each baked to what the game's files hold | Planned, after M6. **Not started: the owner has approved M1, M2, M3 and M6 for building; this one waits for the owner's yes to its plan** |
| M8 | Restore, batch work, a patch that undoes a patch, database mapping, what must start again after a save | Planned, after M1 and M3. **Not started: the owner has approved M1, M2, M3 and M6 for building; this one waits for the owner's yes to its plan** |
| M9 | Command line, packs, signed installers, notices, a demo client | Planned, after M3. **Not started: the owner has approved M1, M2, M3 and M6 for building; this one waits for the owner's yes to its plan** |

Owner, 2026-12-21: update checks are started by the user only; FBX stays and its reader moves into the jailed helper;
the owner tries saved files in the game from a list the studio makes, and nothing is called game-compatible before
that; real SQL Server and PostgreSQL engines for tests are ones already on the PC, thrown away after, and nothing is
installed without asking; no push, release or new dependency without the owner's yes.

Owner, 2026-12-22 (the brief "Complete the public Shaiya Data Studio"): M1, M2, M3 and M6 within its approved scope
are built; M4, M5, M7, M8 and M9 each wait for the owner's yes to a plan put to them one at a time, and nothing of
them is written, tested or delegated before it. No commit, push, release, upload, new dependency or install without
a separate yes. The owner runs the game checks.

### The run's checklist (one list; newest state)

**Paused by the owner, 2026-12-22 (the brief "M2 design review and interactive concepts").** The application-wide
visual rollout stops at this checkpoint. The owner chooses the design language and interaction model from three
interactive concepts, built outside this repository as fixtures only; this project is read-only for that review, and
nothing here changes until the owner names a direction. The checkpoint's state: `npm run typecheck` clean,
`npm run test:ui` 1,916 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace
--all-targets` no warnings, `cargo test --workspace` 3,175 pass, 0 fail, 226 set aside. The M2 rows below say what was
reached; none of them is closed by a concept.

**Owner, 2026-12-22, later: "skip m2 for now and continue".** No design direction was chosen: M2 stays as it stands
above, parked, and none of the three concepts is applied here. The other approved milestones (M1, M3, M6) go on in
this worktree. M4, M5 and M7 to M9 still each wait for the owner's yes to a plan. The state after that stretch,
2026-12-22: `npm run typecheck` clean, `npm run test:ui` 1,925 pass, `npm run build` exit 0, `cargo fmt --all --check`
clean, `cargo clippy --workspace --all-targets` no warnings, `cargo test --workspace` 3,188 pass, 0 fail, 226 set
aside. Nothing is committed. M4's plan was put to the owner; nothing of M4 is written.

**Owner, 2026-12-22, later still: "M4 is approved for autonomous local implementation, testing and verification"**,
with nine added requirements (exact, partial and near matches with ranking and keys; coverage by record kind and
episode, and no incomplete answer shown as the whole one; 100% of the supported references found in deterministic
fixtures, the unsupported ones reported apart; direct and transitive impact with severity and the clients it reaches;
repair with a dry run, a choice per change, conflicts, undo and redo, before and after; comparison that accounts for
schema, episode, code page and field meaning; snapshots that outlast a restart; measurements with eleven clients; the
real window apart from the automated checks). M4 is built to that. The state after it, 2026-12-22 at `4a41333` plus
the working tree: `npm run typecheck` clean, `npm run test:ui` 1,965 pass, `npm run build` exit 0,
`cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets` no warnings, `cargo test --workspace` 3,228
pass, 0 fail, 226 set aside. Nothing is committed. M2 and the World Editor were not touched. M5 and M7 to M9 still
each wait for the owner's yes to a plan.

**Owner, 2026-12-22, last: "M5 is approved for autonomous local implementation, testing and verification"**, with
five groups of requirements (a field-by-field coverage matrix with every field accounted for; Item and Monster as the
standard for every other editor; a translation editor that never cuts or replaces a character unseen; the open M4
findings resolved first; real-window checks for every family), and with it a brief to finish M4 against seven
workflows. M4 is finished to that brief: the state at `4a41333` plus the working tree is `npm run typecheck` clean,
`npm run test:ui` 1,985 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace
--all-targets` no warnings, `cargo test --workspace` 3,254 tests, 0 failing (one test of the untouched patch crate
failed once on a temporary-folder error while another build ran, and passes when run again). The release build was
measured with eleven clients (`docs/PERFORMANCE.md`). M5 is in work. M7 to M9 each still wait for the owner's yes.

A second independent review of the crash-recovery code for actions over several tables then found eleven defects
(five of them serious: a part brought back in one table and not the other, later edits lost behind a mark that never
closes, a journal started again forgetting the action). Each is fixed with a test that fails without the fix
(`src-tauri/src/table_journal_actions_tests.rs`, `checks/repair_tests.rs`, `checks/graph_tests.rs`). The item
writer's open finding is fixed too: an emptied slot or an empty text is one zero byte, as the item files of the
Episode 4, 5 and 6 samples store it, so a table saves as a file that opens again whatever was removed. The state
after that: `npm run typecheck` clean, `npm run test:ui` 1,985 pass, `npm run build` exit 0, `cargo fmt --all
--check` clean, `cargo clippy --workspace --all-targets` no warnings, `cargo test --workspace` 3,263 tests, 0
failing, 227 not run (they need sample files). In the real window (debug build, a disposable copy of the Episode 6
sample): a repair made, undone and redone; a made-up failure after the first table leaves nothing written and
nothing to recover; a kill with the repair unsaved brings both tables back as one Undo and one Redo.

A third review of those fixes found one serious defect (saving the table whose kept edits were in trouble did not
release the word that the action is whole, so a stop after it could lose the other table's half) and five medium
ones; each is fixed with a test that fails without the fix. The owner's code page requirement was then built (ADR-15)
and reviewed twice. The state at `4a41333` plus the working tree, last of 2026-12-22: `npm run typecheck` clean,
`npm run test:ui` 2,043 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace
--all-targets` no warnings, `cargo test --workspace` 3,429 pass, 0 fail, 230 not run (they need sample files).
Nothing is committed.

**M4 in the real window, run again on that last tree** (debug build, scratch profiles; the Episode 5 sample read
only, the others disposable copies), because the code under it changed with the code pages and with local main's
work taken over by hand: a record's files, texts and maps and a file's own window, 14 of 14; a row others name asked
about before it goes, 7 of 7; the repair over two tables, with a made-up failure after the first table (nothing
written, nothing to recover after a restart), made for real and the studio stopped before a save (both tables back
as one Undo and one Redo), 17 of 18, the one miss being the script's own words for "nothing was written"; Find over
eleven clients with two named alike, 9 of 10, the miss being a wait of 15 seconds that a debug build's first reading
of eleven clients outlasts (the release build's is measured in `docs/PERFORMANCE.md`); one record in two clients of
two episodes, 8 of 8; Review all and Save all with a file that cannot be written (said as failed, not tried again,
the others saved, the work kept), 12 of 12; named history with a damaged snapshot and one of another client, 5 of 5.
Episode 8 was not run in the window: its sample has no data file.

**Turns at reading, 2026-12-23.** The release build made from that tree held 1.44 GB after eleven clients were read
through the page, where the build before the code pages held 0.59 GB. Nothing more is kept (closing the clients gave
the memory back; one client alone keeps what it kept): eleven sets of decoded tables in memory at once left their
room behind. At most three clients are now read whole at a time (`src-tauri/src/turns.rs`), the others wait, and a
reading stopped while it waits reads nothing. Measured on the release build with the turns: all eleven read in 4.9
to 5.7 s (3.1 s all at once), 1.05 GB at most meanwhile (2.76 GB), 0.80 to 0.88 GB held afterwards (1.44 GB); a text
typed in Find with everything read, 88 to 91 ms at the 95th percentile over 223 texts (`docs/PERFORMANCE.md`,
"Turns at reading"). The gates on that tree: `npm run typecheck` clean, `npm run test:ui` 2,043 pass, `npm run
build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace --all-targets` no warnings in the studio's
code, `cargo test --workspace` 3,434 pass, 0 fail, 231 not run (they need sample files). In the real window (debug
build with the turns, eleven clients, two named alike): Find 8 of 8 and 3 of 3, the first of them with its wait put
right (a record search reads the names; the first text search reads the rest, 5.7 s in the debug build); a row
others name asked about before it goes, 7 of 7. Nothing is committed.

**M5, 2026-12-23.** Every kind of row has a form, the texts sheet takes every language of a table and the system
messages, and Clone, templates and "Put a template here" work from a row (`docs/ACCEPTANCE.md`, "M5"). Each file
kind of the Episode 4, 5 and 6 samples was run in the real window on a disposable copy: a form edit, an unsafe value
refused, saved and reopened equal, put back with the file's bytes equal. That run found one defect, fixed: a file
name typed over in an `.MLT` or `.ITM` list lost its closing zero byte. Two review rounds (five reviewers) followed;
what held up is fixed, each with a test, the gravest being that a template or a copy written over an item left the
target's own bytes where the item's record has no column. The gates on that tree: `npm run typecheck` clean, `npm
run test:ui` 2,067 pass, `npm run build` exit 0, `cargo fmt --all --check` clean, `cargo clippy --workspace
--all-targets` no warnings, `cargo test --workspace` 3,476 pass, 0 fail, 233 not run (they need sample files). The
release build opens a record's form in 12 to 14 ms and applies a value in 23 to 26 ms at the median
(`docs/PERFORMANCE.md`, "Forms and the texts sheet"). Not done: Episode 8 on a real client (the sample has no
`data.saf`), and the game. Nothing is committed. M7 to M9 each still wait for the owner's yes.

States: *inspected* (read), *implemented* (written), *tested* (a named test passes), *Studio-verified* (seen or run
in the real window on a sample client), *game-verified* (the owner tried it in the game). Nothing below is
game-verified.

| Task | Needs | State | Where | Proof | Blocked by | Next |
|---|---|---|---|---|---|---|
| M1 slices 0 to 10 | none | tested; **the sixteen checks run in the real window 2026-12-22** (table "M1's sixteen checks" below): 12 pass, 4 pass in part | the slice table below | Rust and window suites; the killed-process run of slice 10 | none | the four checks that pass in part (1, 4, 12, 14) are the owner's to accept or to have changed; a connection lost in the middle of a save, in the window (held by tests); the owner's game list |
| M2 the frame (flat planes, edge-to-edge work, square tabs, title line with menus and write destination, F11) | none | Studio-verified in both themes (graphite `#0E0F12` frame; the amber write warning has its own fill in light) | `docs/REDESIGN.md` | pictures of 2026-12-22; `tests/ui/commands.test.ts`, `theme*.test.ts` | none | the sidebar's top and foot, the client's menus (findings 16, 17) |
| M2 Home as a start page | none | Studio-verified dark | `Welcome.tsx` | picture | the owner's word on the look | light; first-launch walk |
| M2 tables and the grid (32-px rows, category arrows, header that fits at 1024) | none | Studio-verified dark at 1024, 1280, 1500 | `table/*` | arrows clicked in the window (0, 165, 0) | none | corrected and seen 2026-12-22: under an 860-px pane the kinds are one drop-down; the save state is one line; the kept-typing notice has one right edge. Left: one toolbar control shape (finding 13), an inspector open on the grid (5) |
| M2 a client's pages (pages listed once, flush folder list) | none | Studio-verified dark | `legacy/LegacyHome.tsx`, `ClientFolder.tsx` | pictures | none | corrected and seen 2026-12-22: Tables is one flush list in groups, each table once; Maps is a list with a head; an empty Server or Databases page is set top left with its button once. Left: Effects, the Client folder's "Open as" (19), a tab title a page (18) |
| M2 viewers (mesh inspector, ground grid and axes, looks along X / Y / Z, counts, one header size) | none | Studio-verified dark; the view also in light | `LegacyModel.tsx`, `MeshFile.tsx`, `MeshEdit.tsx`, `viewGuides.ts`, `media.css` | `tests/ui/legacyMlx.test.ts` 13; the Z look and the counts line read in the window | none | a row's model (`ModelViewer.tsx`) is still a second viewer with other controls; texture and sound pages in light |
| M2 docks, one to four panes, movable searchable tabs, named layouts (C2 to C6) | none | **built in part, 2026-12-24, each seen in the real window:** one to four areas, named layouts that survive a restart, the tab row (drag, pin, walk by last use, reopen, a searchable list), Details at the right, left, below, floating or folded, the Clients list with tags and groups. Not built: shared docks for Jobs, Output and Review, a strip per area, restoring open documents | `panes.ts`, `layouts.ts`, `tabRules.ts`, `tabDrag.ts`, `features/drawer/place.ts`, `clientsRules.ts` | `tests/ui` (panes, layouts, tabStrip, detailsPlace, clientGroups) | none | the rows of `docs/REDESIGN.md` section 4 still open |
| M2 second independent review (G11) | new pictures in both themes | **run** 2026-12-22 on 21 pictures: 28 findings, "generic" and "unfinished" still hold | `docs/REDESIGN.md` | findings 1, 2, 3, 8, 9, 14 corrected and seen in the window, 6 in part | none | findings 4, 5, 7, 10, 11, 13 (one document header, docks and an inspector, one list part, Home), then a third review on fresh pictures |
| M2 beside the World Editor (G3), joining its frame (C15) | owner | **waiting** | none | none | the owner: a client with a server map; a separate yes for C15 | none until then |
| M3 compatibility matrix from the registry, build identity, evidence harness | none | **evidence table made and held by tests** 2026-12-22: 204 proofs (file kind, form, operation, fixture or real files, the test) in `crates/studio-formats/src/evidence.txt`; a test finds each named test in its file and checks it runs when the line says; the table by operation in `docs/FORMAT_MATRIX.md` and the list in `docs/FORMAT_EVIDENCE.md` are the code's. Four kinds the application's own tests save into a client (`.3DO`, `.DG`, `.WTR`, `.ENV`) were called read-only by the registry and are now called written. No cell is the game's answer | `crates/studio-formats/src/evidence.rs`, `registry.rs` | `cargo test -p studio-formats --lib`: 11 pass. Since then, 2026-12-22: the same table **by episode profile** (EP4, EP4.5, EP5, EP6, EP8, custom; EP4.5 is a row of dashes, because no reader of its own exists and no line may claim it by guessing) and **by how a text is held** (cp949, cp1252, UTF-16, Episode 8's languages), each made from the proofs and held by a test against the built-in profiles; 8 fixture tests for the gaps (`.MLT`, `.ALT`, `.MON`, `.ITM`: open, save unchanged, one edit changes only its bytes, a value the client would not read is refused: `raw_file/list_edit_tests.rs`); the real SQL Server and PostgreSQL tests name their databases `data_studio_test_<8 hex>_<what>`, drop only names of that form, and passed (4 of 4, six databases made and dropped, none left) | **18 of 20 real-file proofs did not run**: the Episode 8 sample has its `data.sah` and no `data.saf` (found so 2026-12-22; the cause is not known and nothing of this work writes there), and every real-file helper opens all four samples. The two that ran passed | the owner puts the Episode 8 sample's `data.saf` back, then the real-file proofs are run; a database of an earlier run, `studio_dump_test_273232_mobs` of 2026-12-16, is still on the local SQL Server and was left alone (not of this run) |
| M6 the item model as one document, from its file or a row (main's `55d3c99`) | none | **Studio-verified** 2026-12-22 on the Episode 5 sample: `Item\3DO\01001.3DO` from Find and from the Long Sword row (F6) are one document ("2 views show this model"); a turn of 90° about Y previewed, made a step, undone and made again (the box's sides swap and return); "Add to change list" staged it, the client's files untouched | `src-tauri/src/legacy/mesh_doc.rs`, `MeshEdit.tsx`, `LegacyModel.tsx`, `MeshFile.tsx` | `tests/ui/meshDoc.test.ts`, `legacyMlx.test.ts`; Rust 3,169 passed, 0 failed, 226 ignored on the merged tree | none | "Save as…" (a system dialog) not driven; one viewer for both routes; the owner's game check of an edited model |
| M6 FBX read in the jailed helper | none | tested; run by the real debug exe 2026-12-22 (the step above read its `.fbx` through it) | `crates/studio-art/src/model/fbx_host.rs` | 8 unit tests, 5 with a real jailed child | none | of the security review's three low findings, two are closed 2026-12-22: one `.fbx` is read at a time in a process (two studio windows at once are not held to it), and a refusal is always shown as words about the FBX model, whatever the child wrote (test `a_refusal_is_always_shown_as_about_the_fbx`). Left, with its reason: `--fbx-host` started by hand reads at the rights of whoever started it, as any program they start does; closing it needs the child to ask Windows whether it is jailed, which is new unsafe code in `studio-jail` and was not written |
| M6 a model file as a step of the model's document ("Take the mesh from a model file…") | none | **Studio-verified** 2026-12-22 on a disposable copy of the Episode 5 sample, debug build: a text `.fbx` of one triangle, read in the jailed child, became step 1 of `Item\3DO\01001.3DO` (169 vertices, 152 triangles to 3 and 1); Undo gave the 169 back and Redo the 3; a 90° turn on it was step 2; both undone and made again; the graphics context lost and restored, the model drawn again with both steps; a file that is no model was refused with the model as it was; "Add to change list" staged it, and the copy's `data.sah` and `data.saf` kept their hashes | `mesh_doc.rs` (`Step`, `replace_from`), `glb_replace.rs` (`item_mesh`), `MeshEdit.tsx` | `mesh_doc_replace_tests.rs`, 3 tests (one step undone and made again byte for byte; two views are one document; in the list only when added; a file that does not read adds no step; a model of several pictures is refused, because its UVs would be places in a packed picture the step does not take). One review round (Rust): its one high finding, that very case, corrected and tested; the correction was not read again by a reviewer | none | the picture of the model file is not taken by this step (the file page's own "Replace from a model file…", which checks first and puts mesh and picture into the change list as one change, stays beside it until the document carries the picture too); the row's view (`ModelViewer.tsx`) is still a second viewer; the system's file dialog was stood in for; the owner's game check |
| M4 search, dependencies, repair, compare, review all, history | none | **Studio-verified** 2026-12-22, debug build, on the sample clients (read only) and disposable copies of them; eleven clients open at once, two named alike | `src-tauri/src/checks/graph.rs`, `checks/repair.rs`, `table_history.rs`, `legacy/find_records.rs`; `crates/studio-tables/src/tables/relations.rs`, `session/repoint.rs`, `session/journal/snapshot.rs`; `src/features/{Find.tsx,findAsk.ts,findRules.ts,uses,repair,reviewAll,history}` | Rust: graph 15, repair 7, history 3, snapshot 5, relations 3, record search 7; UI: 75 in nine files | the owner's game checks; an Episode 8 sample with its `data.saf` | known limits are in the M4 report (the index is in memory and read again after an edit; a table whose file keeps a part of each row by its place refuses a snapshot once the file was saved since) |
| Code pages told by the texts, per table and per client (the owner's added requirement of 2026-12-22; `docs/ARCHITECTURE.md` ADR-15) | none | **Studio-verified** 2026-12-22 on clients a test makes (debug build, scratch profile): 33 real-window checks pass; two independent reviews, their findings fixed with tests (ADR-15, Review) | `src-tauri/src/legacy/route/page_of.rs`, `route/pages.rs`, `crates/studio-document/src/tables/page_fit.rs`, `src/features/table/CodePages.tsx` | the acceptance table of ADR-15: every old table format and the Episode 8 pair in nine languages; choice per client, kept and not shared; tables with edits keep their page; typed text written in the told page; saves byte for byte; in the window: two clients of two languages side by side, the per-client and per-table selectors, "Check code page", a name typed, saved and found again after a restart | none | no real client of another language was at hand: the owner's client is the first. A table of two languages takes the page of most of its letters and the rest is shown in it without a mark; comparing two clients reads each in its client's page. The message named an attached bug-fix prompt and the IDs OP-028, DATA-028, DATA-115, DATA-123 and "Direction D": the prompt did not arrive and those IDs are in no document of this project, so the work is recorded here, under D19 of `docs/REDESIGN.md` and as ADR-15 |
| M5 editors for every family, the translation editor | none (approved 2026-12-22) | **Studio-verified** 2026-12-23 on disposable copies of the Episode 4, 5 and 6 samples (every file kind: a form edit, an unsafe value refused, saved and reopened equal, put back with the file's bytes equal); tested; two review rounds, confirmed findings fixed | `docs/ACCEPTANCE.md` "M5", `docs/FIELD_COVERAGE.md` | Rust 3,476 pass, 0 fail, 233 not run; page 2,067 pass; clippy no warnings | Episode 8: no real client at hand; the game: the owner | the owner's game checks; M7's plan is put to the owner |
| M7.1 core mesh editing and what M6 still owed (the first of M7's thirteen stages, `docs/M7_ROADMAP.md`) | none (M7 approved 2026-12-23, to be built without stopping through M7.1) | **Studio-verified** 2026-12-23 on disposable copies of the Episode 6 sample, debug build, scratch profiles: every scenario named in `docs/M7_CAPABILITIES.md` passes; two review rounds, their confirmed findings fixed with tests | `crates/studio-art/src/edit/*`; `src-tauri/src/legacy/{mesh_doc,mesh_doc_edit,mesh_doc_keep,paint_doc,painted,clip_doc,step_keep,icon_sheet}.rs`; `src/features/legacy/edit3d/*`, `ClipEdit.tsx`, `IconFromModel.tsx` | Rust 3,553 pass, 0 fail, 233 not run; page 2,108 pass; clippy no warnings | the game: the owner (the checklist is in the M7.1 report) | five M7.1 rows are partly there (`docs/M7_CAPABILITIES.md`): one UV point apart from its face, weights already there evened out, a range of a clip retimed, the icon as a PNG from the model view, and a converter between layouts (there is one layout) |
| M7.2 the scene, one original weapon, the recovery risks M7.1 left, its five partly-done rows, and the code-page check (`docs/M7_ROADMAP.md` "M7.2") | none (approved 2026-12-23, M7.2 only) | **Studio-verified** 2026-12-23, debug build of the final tree, scratch profiles, on the Episode 6 sample (read only), disposable copies of clients the tests make, and a copy of the real `Cash.SData`: every window scenario passes (one of them in two runs of three); three review rounds, every HIGH finding confirmed and fixed with a test | `crates/studio-art/src/scene/*`; `src-tauri/src/legacy/{scene_doc*,step_keep,step_write}.rs`, `legacy/route/{pages,page_of,file_pages}.rs`; `src/features/legacy/scene/*`, `src/lib/modelKeys.ts` | Rust 3,731 pass, 0 fail, 235 not run; page 2,180 pass; clippy no warnings | the game: the owner (`docs/GAME_CHECKS.md` G5 to G20, C1 to C5) | what the reviews found below HIGH and what was not run in the window: `docs/ACCEPTANCE.md` "M7.2" |
| M7.3 to M7.13, M8, M9 | the owner's yes, one at a time | **not started** | none | none | approval | M7.3's plan is put to the owner with the M7.2 report |

### What local `main` gained after `4a41333` (to `0c4b443`), and where it belongs

Nothing is merged or rebased by this run; joining the two lines of work in git is the owner's decision. Since the
owner's M5 approval of 2026-12-22 ("including the three existing features from local main") the work of every commit
below, through `b30e162`, stands in this working tree, carried over by hand and not merged; `b06ea58` changes only
`STATE.md` and was not taken.

| Commit | What | Belongs to | Here |
|---|---|---|---|
| `55d3c99` | An item model edited as one document, from its file or a row's model | M6 (approved) | **taken**: applied as a patch, two files merged by hand with the new inspector |
| `00ac544` | The guild house as a table with forms; scaling one map's monsters; kept row templates | M5 (forms), M8 (batch work) | **taken** 2026-12-22, by hand |
| `32cbf48`, `b35c746` | A clone shown before it is made, following the original into other tables; Create new looks at the row first | M4 (what a change touches) | **taken** 2026-12-22, by hand; the clone over several tables now goes through the crash journal's action marks (`Together::done_with`), as a repair does |
| `6f2d3d0`, `0ded44e`, `0c4b443` | A cloned weapon, shield, armour piece or item gets model, texture and icon files of its own | M4 and M7 (asset work tied to records) | **taken** 2026-12-22, by hand; the files a clone makes are in no journal (a stop between the files and the rows leaves files no row names) |

Files changed on both lines, to be merged by hand when the lines are joined: `CHANGELOG.md`, `STATE.md`,
`docs/FORMAT_MATRIX.md`, `session.rs`, `session_tests.rs`, `commands/tables.rs`, `lib.rs`, `state.rs`,
`QuickRecord.tsx`, `Welcome.tsx`, `src/lib/api.ts`, `src/stores/app.ts`.

### M1, slice by slice

| # | Slice | State | Evidence |
|---|---|---|---|
| 0 | Speed limits written before the code | Done 2026-12-21 | `docs/PERFORMANCE.md`, "Limits for the crash journal" |
| 1 | The journal's own encoding of an edit | Done 2026-12-21 | `crates/studio-tables/src/tables/session/journal.rs`, `journal/code.rs`; `journal_tests.rs`: 16 tests, among them 2,400 thrown edits, undos and redos brought back the same after each one, a file cut at every byte, and records changed at every byte refused without harm |
| 2 | Writing the journal; a failed write warns, is tried again, and offers Save As | Done 2026-12-21 for tables opened from a client | `src-tauri/src/table_journal.rs`; test `a_folder_that_cannot_be_written_never_refuses_an_edit_and_says_so_until_it_is_put_right`; the bar `src/features/table/StepsKept.tsx` |
| 3 | Bringing edits back after a stop | Done 2026-12-21 in tests; not yet run in the window | `table_journal_tests.rs`: a stop before a save, in the middle of writing a step, at every point of a whole save and of a save of some changes, a second stop after a recovery, a journal of other bytes, a journal in use by another window, hostile file names |
| 4 | Typed and not entered text kept | Done 2026-12-22 in tests; not yet run in the window | Grid and Quick edit: `keep_typed` in `table_journal.rs`; tests `text_typed_and_not_entered_is_kept_as_typed_and_shown_after_a_stop_never_put_in_the_table`, `text_being_typed_in_another_window_is_not_offered`; `tests/ui/stepsKept.test.ts`. The record form: what it holds and has not applied is kept the same way (`draftTyped`, source "record"). Values typed for the server's database (a monster's EXP, gold, drops): `src-tauri/src/legacy/db/typed_kept.rs`, one file in the client's own place, brought back when the client opens, each with when the database was read; `typed_kept_tests.rs` (3 tests: comes back as given, a refusal keeps what was kept, a file that is not the studio's is set aside unread); `tests/ui/review.test.ts` (a file that is not shaped as drafts never reaches a save) |
| 5 | Every edit command says what its page saw | Done 2026-12-21 | `seen_or_refused` in `src-tauri/src/commands/tables.rs`; test `every_edit_door_is_known_and_an_edit_that_says_nothing_of_what_it_saw_is_refused` pins the 30 edit doors in 14 files. The map editor's edits are let through as before (its scope is frozen) |
| 6 | One review plan: build, apply, verify | Done 2026-12-22 in tests; three review rounds, the third's fixes not read by a reviewer | `src-tauri/src/legacy/db/review.rs`; `review_tests.rs`, 19 tests: a plan writes nothing; another selection, server, folder or connection is another plan; anything changed between plan and save refuses with nothing sent; one save per plan, never tried again; every place read again; a record kept in the client's place. Commands `legacy_review_plan`, `legacy_review_apply`, `legacy_review_verify` |
| 7 | Review as a pane: three values of a conflict, six states of a database value, Verify | Done 2026-12-22 in tests and typecheck; **not seen in a window** | `src/features/review/planRules.ts`, `ReviewFrame.tsx`, `frame.ts`, `ReviewChanges.tsx`; `tests/ui/reviewPlan.test.ts` (6 tests), `tests/ui/review.test.ts`. One React review round; its two serious findings fixed (below) |
| 8 | The write-target line | Done 2026-12-21 in tests; not yet seen in the window | `target` in `src/components/statusRules.ts`; `tests/ui/statusLine.test.ts` |
| 9 | Quick Edit: composition guard, shorter wait, fuller result rows | Done 2026-12-21 in tests; the wait is Find's 40 ms and was **not timed** in the window | `QuickRecord.tsx`, `QuickTables.tsx`, `editors/shared.ts`; `tests/ui/stepsKept.test.ts`, `tests/ui/uiSpeed.test.ts` |
| 10 | The run in the real app, the documents, the owner's game list | **Done in the studio 2026-12-22; no game check.** Real window, debug build, the Episode 5 sample opened in place: Quick edit changed two values of item 1001; the process was killed; the restart offered both edits back and showed a value typed and not entered; Review as a pane made its plan, staged the two edits, read them again and kept its record; the sample's `data.sah` hash and `data.saf` size and time were unchanged. Found there and corrected: the pane stayed beside another tab; the recovery line counted rows otherwise than the grid. Real engines: `review_real_tests.rs` passes on SQL Server Express (a database of the test's own, dropped) and PostgreSQL 18.7 (a server of the test's own, stopped): the save is in the row when the engine's own tool reads it, a value changed behind a plan refuses with nothing sent, reading again names a value changed afterwards | `docs/GAME_CHECKS.md` (P1 to P8); `src-tauri/src/legacy/db/dump/review_real_tests.rs`; `src/features/review/frame.ts`, `onScreen.ts` |

Also on 2026-12-21, from the owner's added requirements:

- **A commit whose answer is lost is never sent again.** Rust test
  `a_commit_whose_answer_was_lost_is_never_sent_again_by_the_studio` (one place sends COMMIT; the same save asked
  three more times reaches the database with nothing); `tests/ui/review.test.ts` (two buttons save to a database,
  each once, with no loop or timer). Review used to head that refusal "Not applied": it now says that it is not known.
- **A save of some changes keeps the others, also when it is cut off:**
  `a_save_of_some_changes_keeps_the_others_through_a_stop_at_every_point`.
- **Ruling.** Work given up with "Discard and quit" stays in its journal and is offered once more when its table is
  opened again, with "Give up…". A wrong click costs nothing that way; the price is one more question.
- **Not done, and said so in the changelog:** no journal for a table opened from a file of its own, nor for a client's
  server maps.

**Reviews of the crash journal (2026-12-21 and 22).** Two reviewers read the work without being told how it was
meant to work: one for Rust and data safety, one for security.

| Found | What was done | Proof |
|---|---|---|
| A save through the paired-file review, a database save put back, and Undo or Redo told the journal nothing | Every way to a table settles its journal before and after it runs; the paired-file save writes its marker before its bytes | `a_stop_after_the_picked_value_was_saved_brings_the_value_that_was_not_picked_back` (it fails when the marker is taken out: tried once); `an_undo_after_a_save_that_told_no_journal_is_kept_in_a_journal_of_the_saved_bytes` |
| A journal started again on a table no kept step leads to kept nothing while saying it kept steps, and removed the old file | It stops, says that crash recovery is off until the table is saved, and leaves the old file | `a_table_no_step_leads_to_any_more_says_that_nothing_is_kept_and_keeps_the_journal_there_was` |
| Bringing steps back removed the left journal before the copy was written | Removed only when the table's own journal holds them, flushed | `a_left_journal_stays_until_its_steps_are_held_again_and_one_that_cannot_be_read_is_named` |
| A step read from a file was checked only at its surface | Every value is checked against the schema all the way down, and the saved base against the table's | `a_step_whose_values_are_not_shaped_as_the_table_holds_them_is_refused_whole` (eight misshapen steps, alone and in a group) |
| A left journal was read whole whatever its size; one that could not be read was skipped | Larger than any journal the studio writes: named, never read. Unreadable: listed with the reason | the same test as two rows above |
| The map editor's command for several rows took no "what the page saw" on any table | Refused on every table that is no map | the door census in `every_edit_door_is_known_and_an_edit_that_says_nothing_of_what_it_saw_is_refused` |
| Typed-text limits counted the text only; a refusal was never shown; a text another window is typing could be removed | The place and the number of places count too; the refusal is shown once; the removal is refused | `text_typed_and_not_entered_is_kept_as_typed_and_shown_after_a_stop_never_put_in_the_table` |
| Temporary files a stop left held typed text for ever | Removed at the next start once they are ten minutes old; nothing else is touched | `temporary_files_a_stop_left_are_removed_and_nothing_else_is` |

The second reviewer, on the fixes, found one more serious fault, made by the first round's own fix, and smaller ones:

| Found on the second round | What was done | Proof |
|---|---|---|
| After a change of format on a client's table, neither the change nor any edit after it came back: the new check of the saved base compared it with a table that holds none yet | A table opened again takes the step; from then on the base is compared as before | `steps_made_after_a_change_of_format_come_back_with_the_change` (without the fix: 1 of 3 steps back; tried once) |
| A code page changed in place left the journal under the old page, and its steps were refused later | The journal starts again under the new page | `a_code_page_changed_in_place_starts_the_journal_again_under_the_new_page` |
| A row of any object was taken into an empty list | The list's field says what its rows are | the misshapen-step test, its empty-list case |
| A journal started again with more unsaved steps than a journal may hold replaced the old file with one that is never read | None is started; the table says so; the old file stays | by reading only: no test builds 64 MiB of steps |
| An edit made while a paired save wrote its files left the saved mark on the old file | The table is marked as differing from what is saved, as every other save does | the existing paired-review tests still pass; the case has no test of its own |
| The thread that asks the disk to hold the journals had a file open for a moment, so a removal or a "was it left" check at that instant failed (one test failed so in a whole run) | Both wait past a moment's hold; the "held by the disk" mark is set only after the disk answered | the whole run that follows |

Left open, with the reason, in `docs/ARCHITECTURE.md` ADR-03 ("Known and left open"). Agents run for this: three
(one Rust reviewer and one security reviewer on the first round, one Rust reviewer on the fixes). The second round's
fixes have **not** been read by a third reviewer: two rounds were run, and what the second found is listed above.

**The review plan and its pane (2026-12-22).** Review changes used to call one of three saves from the window. It
now asks the studio for a plan (what would be written, where, on what state of each place), shows it, and saves that
plan and no other. The plan is in `src-tauri/src/legacy/db/review.rs`.

Rulings, each the smallest honest choice:

- **Where it lives.** The plan was to be a new `src-tauri/src/review/`. It is in `legacy/db/` beside the three saves
  it composes, because it adds no fourth writer: it calls the client's stage, the server-file save or the database's
  one transaction, each with its own guards.
- **A pane, not a tab kind.** The plan named "one tab kind in `stores/app.ts`". Review is a pane at the right of the
  workspace (the table beside it stays in use) or a window, the choice remembered. M2's pane work can make it a tab
  kind; nothing in the plan's rules depends on which.
- **The write-target line.** Review shows the plan's own places (the client's change list, the server's file with
  its path, the database with its server and user) instead of repeating the status bar's line: it is the more exact.
- **A table whose saved copy was taken back or replaced takes no save of "some changes"** until it is saved whole:
  its list of changes no longer names everything the file lacks.

Three Rust reviewers read it in turn, each without the reasoning of the one before, and one React reviewer read the
pane. What each round found and what was done:

| Round | Found (serious ones) | Done | Proof |
|---|---|---|---|
| 1 | The plan did not name its server; one change could be asked twice or for two servers; an error was returned after a client-only write; the database was read back by place, not by key; a table edited while the client was staged still went to the database | All five fixed | `a_plan_is_of_one_server_and_is_not_taken_for_another_that_holds_the_same`, `a_change_named_twice_or_two_servers_at_once_is_no_plan`, `a_table_closed_during_the_save_still_gets_the_saves_answer_and_its_record`, `the_database_is_read_for_what_was_sent_and_a_row_gone_or_a_null_never_passes`, `a_table_edited_while_the_client_was_staged_sends_the_database_nothing_and_puts_the_client_back` (the last fails with its fix taken out: tried once) |
| 2 | After a put-back with an edit in between, a later "pick all" wrote unplanned values; a table closed during a server-file save lost the save's answer and record; a put-back needed the open table; a put-back could remove another action's change; Verify read what a later request named, not what the plan sent | All five fixed | `a_table_whose_saved_state_is_saved_nowhere_takes_no_save_of_some_changes`, `the_servers_file_alone_and_a_table_closed_while_it_was_written_answer_as_saves`, `a_table_closed_while_the_client_was_staged_for_the_database_leaves_no_half`, `a_put_back_never_takes_back_a_change_that_is_not_the_saves_own` (fails without its fix: tried once), `a_monsters_server_only_values_are_in_the_plan_and_read_again` |
| 3 | A server-file plan did not name its folder: a folder linked later with the same bytes got the same plan | Fixed: the file's path is in the plan and in what the save checks | `a_plan_of_the_servers_file_is_of_its_folder_and_writes_into_no_other` (fails with the fix taken out: tried once) |
| 3, smaller | Verify could read another connection standing at the same place in the list; a put-back trusted an equal depth of undo steps; a put-back's other failures did not say the staged change stays; added rows and the server file's rows were not checked by row; a one-byte column passed by its low byte | Fixed | `the_database_read_again_is_the_plans_and_no_other_at_its_place`; the others **by reading only, no test of their own** |
| Pane | A conflict's choice survived a change of the values it was made on; a save's answer was lost, and a second save could start, when Review was closed or moved to another table mid-save | Fixed: a choice is of its three values; Review stays on its table while it saves, and an answer that finds it closed is said as a message | `tests/ui/reviewPlan.test.ts`, `tests/ui/review.test.ts` |

**Left open, known:**

- The third round's fixes were **not read by a reviewer**: three rounds is the limit set for data work.
- An Episode 8 table saved with its text file is staged as two files. When the database then refuses, the studio
  does not take the stage back: it says so, and the staged change stays in the client's change list to be undone
  there. Nothing is sent to the database in that case.
- No test stops a save *during* the database's transaction with an edit or a close of the table (the tests do it
  during the stage); none makes a put-back fail for another reason than a changed list; a removed row is checked by
  the whole-file comparison only.
- The shared dialog of the app does not keep the Tab key inside it. Review as a window inherits that; it was so
  before this work.
- The shared dialog keeps Tab inside since 2026-12-22 (`src/components/ui/focusTrap.ts`).
- Run in the real window and against real engines on 2026-12-22 (slice 10). Not checked in the game: the owner's list is `docs/GAME_CHECKS.md`.

**Built on Phase 1 (2026-12-22, owner's word).** This work was moved onto revision `4a41333`, which holds the episode
profiles, the Episode 8 tables and forms and the set builder. Four files were changed on both sides and were merged
by hand with nothing lost on either. Work of that session that is not committed yet is not in here.

### M1's sixteen checks, run in the real window (2026-12-22)

A debug build started on its own scratch profile, two disposable copies of the Episode 5 sample in folders `one` and
`two` (both named "Shaiya EP5"), no table open, no server, driven by the keyboard over the WebView's debugging port.
The database half used one database made for the run on the PC's SQL Server (`data_studio_test_<8 hex>`), dropped
after and checked gone. The sample's item 1001 is "Long Sword" at level 1, so the run typed 1 to 70 where the plan
says 11 to 70. Pictures and the run's notes are outside the repository (they show the PC's paths).

| # | Check | Result | What was seen |
|---|---|---|---|
| 1 | Find with the table closed | in part | Ctrl+E with no table open; `item 1001` and `1:1` reach 1:1 (1001). `Sword` lists other swords first: the sample's name is "Long Sword" |
| 2 | Edit | pass | a wrong value is flagged as typed; the first Escape drops only the typing |
| 3 | Review opens and writes nothing | pass | Ctrl+Enter opened Review; both copies' files hashed the same as before |
| 4 | Client only | in part | one button, "Stage 3 client edits"; the line of the unconnected database is shown beside it |
| 5 | Server file line | pass | says the server reads these fields from its database table |
| 6 | SQL shown, Export | pass after a fix | the guarded `UPDATE … WHERE … AND CAST(…) = @P3` with its parameters and "expects exactly 1 row; another number takes everything back". **Found:** Export wrote over a file that was there. **Fixed:** refused with the file left as it was (`write_plan`; test `a_script_into_an_open_clients_folder_is_refused_and_writes_nothing`). The fix is held by the test, not seen again in the window |
| 7 | Independent paths | pass | both; database only ("The client's file is not touched: 3 changes stay in the table, unsaved"); client only, the unticked rows still listed after |
| 8 | Conflict | pass | "It was 70, you typed 74, and the database holds 55.", three choices, "Nothing is sent until one of these is chosen", Apply and Export off; read from outside: 55 before the choice, 74 after one Apply |
| 9 | Six states | pass | NULL, empty text, zero, no row, no database connected, no column: each in its own words |
| 10 | Verify | pass | "The database holds what was saved."; after a change from outside, "The database was not confirmed. … holds 60, not 74."; the client's side "read again from the change list" |
| 11 | Reload line | pass | says "is not known" where the project has no evidence |
| 12 | Crash | in part | killed after the edits; the restart's Home offers "Reopen", then "3 edits of this table not saved. Bring back / Give up"; brought back, Review completed. The offer comes when the client is opened again, not before |
| 13 | Wrong twin | pass after a fix | **Found:** two clients of one name could not be told apart anywhere. **Fixed and seen:** the rail, tabs, title line, status line, Quick edit and Review say "Shaiya EP5 (one)" and "(two)", Review also the path. Save wrote copy two; copy one's two files kept their hashes |
| 14 | Interruptions | in part | Save refused while tabs were open; a table changed under Review made the plan again and said so (found silent, fixed, seen); Disconnect kept all typed changes (found silent in Review, fixed: a line says the link ended; held by a test); a closed port: "Nothing was read". A connection lost in the middle of a save was not run in the window (tests: `a_commit_whose_answer_was_lost_is_never_sent_again_by_the_studio`, `a_save_of_some_changes_keeps_the_others_through_a_stop_at_every_point`) |
| 15 | Speed held | pass | release build, the made-up client of 65,535 products, 12 pastes of 65,535 lines over four sessions: median 477 ms, 95th percentile 557 ms against a limit of 610 (485 ms once before the journal); each undone in 111 / 114 ms against 119. One paste's journal is 7.1 MiB and its undo's the same again; after eight such steps the journal says it is full and keeps what it holds. One cell's edit is timed in the studio's own code only (0.0027 ms with the journal). The window was minimized and the paste given as an event: `docs/PERFORMANCE.md` says what that differs in |
| 16 | Floor | pass | kept edits after a kill, a save state on screen, a reason beside each refused action |

Also corrected from the run: "1 change goes into…" (was "go"); the Save refusal counts an open table once; a plan that
failed says so in the status and names Review's own button ("Make the plan again", which reads the database again).
Left as found: a value changed in the database after Review read it is noticed by the plan's guard at Apply or at the
next plan (nothing is sent), not by unticking and ticking the database.

M1 closes as **studio-verified** when its sixteen checks pass in the running app. It is **game-verified** only when
the owner's list comes back. The task record is `m1-safe-item-edit` in `STATE.md`.

### M2, the redesign of the whole studio (the owner's brief of 2026-12-22)

M2 is no longer "blue, layouts, four panes, one command list". It is a redesign of how every screen of the studio
looks and is worked in, with the world editor as the least any screen may be. Its requirements, its tasks with what
"done" means for each, the look at every surface and the proof it needs before it is called done are in
**`docs/REDESIGN.md`**, which is M2's tracker.

| Part | Tasks | State on 2026-12-22 |
|---|---|---|
| The design system (colour, type, space, states, motion, icons, shared parts) | B1 to B13 | B1 (the blue accent) and B13 (the owner's silver and blue mark) done; B3 and B5 (type and corner sizes) and B12 (the dialog keeps the keyboard) in work; the rest open |
| The workspace (frame, docks, splits, tabs, navigator, layouts, inspector, panels, command list, keys, write destination) | C1 to C15 | open; C15 (the world editor joins the frame) is the owner's decision |
| Every surface, each looked at, assessed, redesigned and checked | A1, A2, D1 to D24 | 11 of 24 surfaces looked at in the real window (4 of them in both themes); Home redesigned, the tables list and the two empty pages reworked, each seen in the window |
| The main jobs, counted and timed before and after | E1 to E10 | open |
| What M3 to M9 inherit | section 7 of that file | set |
| Proof on the real program: pictures before and after, both themes, window sizes, scaling, keyboard, an independent review | G1 to G13 | G1 in work; G3 blocked (no client with a server map among the samples to open the world editor) |

#### M2 approved for building: Direction D v31 (owner's order of 2026-12-23, begun 2026-12-24)

**The approval.** The owner approved M2 across the whole public Data Studio and locked the design: **Direction D
v31**, the reviewed reference of 2026-12-23 (its Studio entry page has SHA-256 `24379348…61fd8`, its checksum list
`e9a74ecd…b276`; the package is the owner's and stays outside the repository). The order took effect in the running
session once M7.3 was handed off, on 2026-12-24, with no further start message.

**Scope.** All 77 rows of `docs/REDESIGN.md` (A1, A2, B1 to B13, C1 to C15, D1 to D24, E1 to E10, G1 to G13), the
reference's 51 specifications and 619 numbered cases, its 292 pictures, 40 tool destinations and 42 commands (the
studio has 44: `scene.new` and `scene.open` are kept), built in this application on its own documents, commands and
services: no second application, no copied sample data, no style layer over the old screens.

**What this replaces.** The pause of 2026-12-22 ("M2 design review and interactive concepts"), "skip m2 for now and
continue" of the same day, the requirement of a separate session in the package's own order, and the look that was
rejected on 2026-12-22. Where the palette in `docs/REDESIGN.md` section 3 and v31 as measured differ, v31 wins; the
contrast rules stay.

**What stays as it was (not part of this approval).**
- The World Editor and the client map editor work exactly as they do today and stay reachable from the redesigned
  studio. Their files (`src/features/servermap`, `src/features/workspace`; `docs/AUDIT.md` section 7, ADR-00) are not
  edited. C15, the editor joining the shared frame, is still the owner's separate decision. A change inside that
  boundary is shown to the owner first and waits; the rest goes on.
- M7.4 waits for the owner's decision on `docs/M7_4_PLAN.md`. M7.5 to M7.13, M8 and M9 are each gated as before.
- Local changes only: no commit, push, merge, release or installer signing; no live database or service; no
  write to an original sample; no new dependency without asking.

**Where it starts from.** Revision `b42631c` with the M7.3 tree on it (2,610 files; 334 changed and 241 new
against the revision, one removed). A private snapshot of that tree with every file's hash was taken before the
first M2 edit, and the reference's scanner was run on it first: 10,196 rows to prove with the reviewed reference
(10,180 with the original approved source), against 9,830 in the reference's own frozen list; the scanner itself
stops at "Reconcile command crosswalk" because of the two scene commands, as its authors said it would. Every one
of those rows is open: nothing counts as proven until it was seen in the real window.

**Where it stands (2026-12-24, end of the first day of building).** Built and seen in the real window: the frame,
Home, tables and records in v31's measures, one to four areas with named layouts, the tab row, Details in five
places, the Clients list, the texture inspector, the sound spectrum, the write target named for a scene as well,
menus by F10 and Alt, less motion as a setting, recovery named on the start page before a table is opened, the game
preview under an item's model, Review all as the change centre page (every unsaved document and every change
list, narrowed by kind and client, with the chosen change beside it), the Checkpoints page (the open tables
kept under one name and put back together, each as one change, on the History the tables already have), and
Properties as the row's own form (an item's or a monster's own groups with choices in words, written at once),
the row's head over its model (Details, Workshop, Grid, Compare, Links, Actions) with the stage's tools (side,
Display, Parts, fit, whole window), and the rail's Records (the editors of the client in front in one list,
each opening the editor the studio has) and Layout. Four clients with twenty tables were run at
once; what that run found (a restart brought back twelve tabs at most, in one area) is mended with the owner's yes
of 2026-12-24: the workspace comes back whole, up to 48 documents over four areas (`docs/REDESIGN.md`, "The
workspace after a restart"). `docs/REDESIGN.md` section 0 has the slice table, the measured before-and-after of the reference's ten tasks (E1 to
E6 run on both builds; E7 to E10 not run, each with its reason) and the rows still open. The reference's scanner
was run again on this tree through an additive working copy of its mapping that names the 21 commands M2 added
(the originals kept, the difference kept beside them): 10,432 rows on the tree with the change centre, all still open in the reference's own
verifiers, because no row has its evidence entry written yet. M2 is not done: the open rows, the contact sheet
against the reference, the independent review (G11) and the closing report are still owed.

**Where it stands (2026-12-26).** The closing audit is run: a walk of every surface in the real program (38 stops on
the release build, dark and light, 1500 and 1100, none wider than its window, no console error), a side-by-side
sheet against the reference's pictures, and three independent reviews (visual, usability, engineering) with no
critical finding. The checks on that tree: 2,718 interface tests, the production build, format, clippy without a
warning, 4,115 Rust tests. The reference's own inventory was run again last; its verifiers still report every row
open, because no row's evidence entry is written, and no gate was weakened to change that. What the reviews found
and what is left is in `docs/REDESIGN.md`, section 0.

The task record is `m2` in `STATE.md`; the tracker is `docs/REDESIGN.md`, section 0 first.

## Next safe resume point

Read the task record `m1-safe-item-edit` in `STATE.md`, then the table above. The older order below is history.

Phase 0 is complete and the owner green-lit Phase 1 (2026-12-19). Order:
1. 1.2 (locked-file messages).
2. 1.1a: `data.spk` key file as an optional override; the official keys stay built in.
3. 1.1b: corpus lookup via `SHAIYA_CORPUS_DIR` only.
4. 1.1c: registry levels.
5. Then 1.3 → 1.4 → 1.5 …

Run the gate after each batch.
