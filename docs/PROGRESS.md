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

## Next safe resume point

Phase 0 is complete and the owner green-lit Phase 1 (2026-12-19). Order:
1. 1.2 (locked-file messages).
2. 1.1a: `data.spk` key file as an optional override; the official keys stay built in.
3. 1.1b: corpus lookup via `SHAIYA_CORPUS_DIR` only.
4. 1.1c: registry levels.
5. Then 1.3 → 1.4 → 1.5 …

Run the gate after each batch.
