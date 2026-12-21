# Ground-truth audit (Phase 0)

Audited 2026-12-19 on branch `claude/public-edition-config-2ec04e` at `b515d54` (94 commits, app version 0.1.2).
Read-only: nothing in the code changed for this audit. Each fact is marked **V** (verified by reading the code or
running the command), **I** (inferred from names, comments or partial reads) or **U** (unknown). This file records
the state of the code. The plan lives in `docs/PROGRESS.md` and the decisions in `docs/ARCHITECTURE.md`.

## 1. Stack and versions (V)

| Piece | Planned in the brief | Actual |
|---|---|---|
| Rust | edition 2024 | edition 2024, resolver 3, `rust-version = 1.92` (src-tauri) |
| Tauri | 2 | `tauri 2.13.0`, `tauri-build 2.8.0`; no Tauri plugins at all |
| React | 19 | `react ^19.3.1` |
| TypeScript | "verify" | `typescript ^7.0.2` |
| Tailwind | 4 | `tailwindcss ^4.3.5` + `@tailwindcss/vite` |
| Zustand | 5 | `zustand ^5.1.0` |
| Three.js | yes | `three 0.187.0` |
| CodeMirror | 6 | `@codemirror/* 6.x` (json, xml, legacy-modes, search, merge) |
| Virtual list | `@tanstack/react-virtual` | `^3.14.31` |
| Build tool | | `vite ^8.4.0`, `@vitejs/plugin-react ^6.3.0` |
| Fonts | Geist + Geist Mono | Geist and Geist Mono bundled as local woff2 (`src/assets/fonts`), with IBM Plex Sans and JetBrains Mono as fallbacks for missing glyphs (`src/styles/index.css:10-26`) |
| Databases | MSSQL, PostgreSQL, SQLite | `tiberius =0.13.0` (SQL user + Windows auth), `postgres =0.19.15` + native-tls, `rusqlite =0.44.0` bundled |
| glTF | `gltf` crate | **not used.** GLB is read and written by hand on `serde_json` (`studio-art/src/model/glb/*`) |
| FBX | `fbxcel` or similar | **none** |
| Keychain | `keyring` | **none.** Database passwords are never stored (section 6) |

### Workspace crates

The crates the brief expects are all present. One it names is missing: `studio-cli`.

| Crate | Rust lines | `#[test]` | Role |
|---|---:|---:|---|
| studio-tables | 61,356 | 621 | `.SData` readers and writers, table editing session, server maps, server CSVs |
| studio-sah | 53,162 | 460 | `data.sah`/`data.saf`, extracted folders, encryption recipes, `data.spk` (read) |
| studio-art | 31,205 | 277 | meshes, clips, effects, GLB in/out, OBJ in, maps (world editor side) |
| studio-crypt | 13,202 | 152 | cipher, codec and KDF primitives for recipes |
| studio-script | 6,949 | 43 | Rhai + wasmi recipe scripts, run in the jailed child |
| studio-worldview | 5,735 | 26 | D3D11 map renderer (world editor; **out of scope**) |
| studio-media | 4,848 | 48 | DDS/TGA/BMP/PNG/JPG/KTX2/GIF/CUR, WAV |
| studio-world | 3,891 | 31 | map history and notes (world editor; **out of scope**) |
| studio-document | 3,014 | 31 | FlatBuffers table document, layouts, codepages |
| studio-base | 2,681 | 19 | file names, SData envelope (SEED), FlatBuffers, ini scanner |
| studio-formats | 2,287 | 17 | facade over the format crates + the `sah-recipe` binary |
| studio-patch | 2,197 | 19 | `.patch` (ZIP of update.sah + update.saf) |
| studio-jail | 1,446 | 1 | Job Object + AppContainer for the script host (`unsafe`, isolated) |
| studio-worldfiles | 1,388 | 14 | newer FlatBuffer world tables; text/ini read+write |
| studio-view | 936 | 7 | DirectComposition surface (world editor; **out of scope**) |
| studio-drag | 713 | 2 | OLE drag-out to Explorer (`unsafe`, isolated) |
| src-tauri | 113,142 | 1,039 | the app: 330 `#[tauri::command]`s, state, jobs, database layer |

Frontend: 216 `.tsx` files, about 63k lines of TS/TSX; `tests/ui` holds 195 files of pure-logic `node --test` tests (no
DOM rendering harness).

### Lints and `unsafe` (V)

- `[workspace.lints.rust] unsafe_code = "forbid"`; `clippy::unwrap_used` and `clippy::expect_used` are `warn`.
- Four crates relax `forbid` to `deny` and allow `unsafe` in one Windows module each: `studio-jail` (Job Object,
  AppContainer, process creation), `studio-drag` (OLE), `studio-view` (DirectComposition), `studio-worldview` (D3D11).
  `studio-jail` sets `undocumented_unsafe_blocks = "deny"`. All the core format crates stay under `forbid`.
- Non-test `unwrap()`/`expect()`: none found in the format crates. src-tauri shows about 434 raw hits, an overcount
  because inline `#[cfg(test)]` modules are included (I). Clippy reports 0 warnings (section 9).

### Licenses (V, from `cargo metadata` and `node_modules/*/package.json`)

- **Rust:** 652 third-party crates, all permissive (MIT/Apache-2.0/BSD/ISC/Zlib/Unicode-3.0/Unlicense/CC0/BSL-1.0),
  with these exceptions to note:
  - MPL-2.0 (file-level copyleft; fine to link from MIT code, and MPL source files stay MPL):
    `cssparser`, `cssparser-macros`, `dtoa-short`, `selectors`, `option-ext`, `smartstring` (MPL-2.0+).
    These come in through Tauri/wry and Rhai (I).
  - `libbz2-rs-sys` is under the `bzip2-1.0.6` license (BSD-like).
  - `r-efi` is `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; take the MIT choice.
- **npm:** 81 packages. 67 MIT, plus Apache-2.0, ISC, BSD-3, 0BSD, OFL-1.1 (fonts). Two to note:
  - `lightningcss` is MPL-2.0. It is build-time only and not shipped in the bundle.
  - `graceful-fs` is BlueOak-1.0.0, a permissive license; also build-time.
- `cargo-deny`, `cargo-about` and `cargo-license` are not installed. A release-grade license file (NOTICE / third-party
  list) does not exist yet.
- RUSTSEC-2023-0071 (`rsa`, the Marvin timing attack) is accepted in `studio-crypt/Cargo.toml` with a written reason:
  decryption only runs offline on the user's own key.

## 2. What works well today (keep it)

- **Byte-exact discipline throughout (V).** SData writers re-parse their own output and refuse to write unless it
  matches (`studio-tables/src/sdata.rs`, `written()`). An unchanged file is returned as its original bytes. The mesh,
  clip and effect writers re-read with the client reader before returning. Trailing bytes after SData records are
  re-appended (`file.rs:221-228`).
- **Safe saves (V).**
  - Table files are written atomically: a temp file in the same folder, `sync_all`, then a rename.
  - Before the first write a `.bak` is made, then `.2.bak` and so on. A backup is never replaced, and it is read back
    and compared before the save continues.
  - Disk-changed detection refuses a stale save.
  - One save at a time, through the `file_save` mutex.
  - EP8 data/text pairs are written together, and the earlier file is put back if a later one fails.
  - `data.sah` saves use one of two paths:
    - append: a new index is written, read back and promoted, the old index is kept as `data.sah.before-<time>`,
      and `data.saf` is cut back on failure;
    - anew: a SHA-256 journal (`data.saf.reseal`) that finishes an interrupted save on the next open.
- **Locked files in archive saves (V).** `studio-sah` maps Windows errors 32/33/5 to plain messages ("…is open in
  another program: close it there, then save again"; `sah/edit.rs:30,510-531`, `client.rs:304-317`). Table-file saves
  do **not** (section 4).
- **Path safety on extract and patch (V).** `studio-base/src/file_name.rs:33-66` `name_problem` rejects:
  - empty and over-long names, control characters, `< > : " / | ? *`;
  - empty parts (roots, UNC paths), parts ending in `.` or a space (`..`), more than 32 folders;
  - all device names (CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM1-9, LPT1-9, including the superscript digits).

  `leads_inside` canonicalises the target and refuses symlink or junction escapes. Writes use `persist_noclobber`.
  Patches have their own equal checks, plus refusal of key-file names, encrypted entries, ZIP64 and bomb-style
  central directories.
- **Database safety (V).**
  - Every connection starts read-only. PostgreSQL uses `default_transaction_read_only=on` and verifies it; SQLite
    opens with `SQLITE_OPEN_READ_ONLY` + `query_only`.
  - Writing is a per-connection switch that is never persisted.
  - Values always travel as parameters. Identifiers are quoted per dialect, with the quote character doubled, and
    hostile-name tests exist.
  - A save is one transaction. Each UPDATE must change exactly one row and is read back; any difference rolls the
    whole save back.
  - A save needs a plan token, so the user has seen the statements first (the dry run).
  - Passwords are asked for each time, held in `Zeroizing<String>`, never written or logged, and scrubbed from
    error text.
- **Script sandbox (V).** Recipe scripts (Rhai or WebAssembly) run only in a child process started with
  `--script-host`, inside a Job Object and an AppContainer with no capabilities. The child has no network, no child
  processes, three pipe handles, a minimal environment and a memory cap. Every script is refused until isolation is
  set. In-process execution exists only under `#[cfg(test)]`.
- **Key hygiene (V).** Keys are supplied by file path, held in `Zeroizing`, and never printed. A leak guard
  (`encryption/leak.rs`) refuses a save that would write a held key or a value derived from it. The one exception is
  the official client's `data.spk` keys, built in by policy (A2).
- **Tauri surface (V).** Capabilities are `core:default` plus six window permissions; there are no fs, shell, dialog
  or opener plugins. CSP: `default-src 'self'`, `script-src 'self'`. Every process start goes through `process.rs` /
  `procs.rs` from `%SystemRoot%` paths, never from frontend strings.
- **Settings files (V).** `preferences.json` is versioned. A newer or unreadable file is never overwritten, and
  unknown fields are kept (`versioned_file.rs`). Per-client work lives in `%LOCALAPPDATA%\Data Studio\places\<id>`,
  never inside the client folder, and project folders are refused inside a client (`project.rs:112`).
- **Live-server file guard (V).** Saves into a linked server `Data` folder are refused while the `live_game_pc`
  preference is on, which is the default; an unreadable preference counts as on (`prefs.rs:254,293`,
  `legacy/server.rs:414-425`).
- **Table editing (V).**
  - Filter and sort run on the Rust side with paging (`session.rs:905`), with a cache of 8 row orders and per-row
    search text rebuilt only for edited rows (`view_cache.rs`).
  - Batch edit covers `=v`, `+n`, `-n`, `*f` and find/replace, as one undo step with a 20-change preview.
  - Undo holds up to 500 steps per table (`MAX_UNDO`, `session.rs:414`). `undo_group.rs` steps linked tables
    together. Field rules cite the client line that enforces them (`rules.rs`).
- **Frontend (V).**
  - The grid is virtualised, with rows fetched on demand from Rust. Filter chips and saved views; TSV/CSV copy and
    paste; import and export.
  - Compare views (items, monsters, two clients) and a green/red DB comparison.
  - Domain forms: Item, Monster (+ MonsterEx, drops/grade bags), Skill group and levels, NPC by role, Quest, Cash
    product, merchant goods, 3D record preview.
  - A Find palette (Ctrl+K) over screens, files and records, and a Quick Edit popover (Ctrl+E) with pins and
    most-edited tables.
  - Save All is Ctrl+Shift+S. A list of unsaved changes offers revert per change.
  - Dark and light themes, a gold accent, `tabular-nums`, `prefers-reduced-motion`. No TODO, FIXME or "coming soon"
    strings, and no empty `catch {}`.

## 3. Partial, stubbed or stale

| Item | State | Evidence |
|---|---|---|
| Format registry `SupportLevel` | **stale**: marks 3DC, 3DO, ANI, EFT and DG `ReadOnly` though byte-exact writers exist. The module doc `studio-art/src/legacy/mod.rs:5` ("Nothing here writes a file") is also stale. | `studio-formats/src/registry.rs:82-104` (V) |
| Headless CLI | only `sah-recipe` (recipe test, detect, search, open, extract, save, compare, inspect, convert, export, import, profile) | `studio-formats/src/bin/sah-recipe.rs:5-31` (V) |
| Patches | Stored-only writing; no deletions; no ZIP64. `write_new_with_keys` is documented "No part of the app calls this yet". | `studio-patch` (V) |
| `UpdateVersion.ini` | not implemented anywhere in `crates/` | grep (V) |
| `data.spk` | v3 read-only (AES-GCM + zstd, hashed names); no writer | `studio-sah/src/archive/spk.rs` (V) |
| OBJ/MTL | read only (v/vt/vn/f, g/o, usemtl, Kd, map_Kd); no writer | `studio-art/src/model/obj.rs` (V) |
| Writers missing | SMOD, VANI, 3DE, SEFF, WTR, MANI (SEFF has a format-word respell only) | (V) |
| DDS | no BC2 encoder (BC2 survives only from BC2 sources) | `studio-media/src/texture/codec.rs:132,181` (V) |
| WAV | MS-ADPCM and IMA ADPCM decode only (converted to PCM on replace) | (V) |
| GIF | first frame, read-only | (V) |
| ANI6 | a folder convention (`<race>\ANI6` when `ANIMATIONS=1`), not a separate parser; whether EP8 ANI6 bytes differ is **U** | `studio-art/src/legacy/uses.rs:250-274` (V) |
| Jobs | progress/finished events and a cancel flag that kills the child tree; no queue, no persistence | `src-tauri/src/jobs.rs` (49 lines), `state.rs:245-260` (V) |
| Inspector drawer | shown only on an old-client archive's root page; viewers have local asides | `src/App.tsx:107-109,198` (V) |
| Status line | Output/Jobs toggles and an open-document count; no client, episode, DB or lock state | `src/components/Shell.tsx:409-458` (V) |
| Swallowed promises | 45 `.catch(() => undefined)`, mostly cleanup. A few hide real failures: `App.tsx:116` (a failed project restore looks like "no project"), `App.tsx:119` (chunk-load failure). | (V) |

## 4. Bugs and safety holes found

| # | Severity | Finding | Evidence |
|---|---|---|---|
| A1 | **High, public boundary** | An owner-specific default corpus path on drive `D:` (and its private-named env var) in 9 real-data test files of the public repo (8 inside the world-editor fence; first counted as 11 by mistake): it names the owner's private capture folder. **Fixed 2026-12-19:** `SHAIYA_CORPUS_DIR`-only lookup, no fallback; the old lines are already on `origin/main` (see `PROGRESS.md`, Git history). | `studio-art/src/legacy/dungeon_write_real_tests.rs:24`, `world_write/added_boxes_real_tests.rs:23`, `world_write/box_labels_real_tests.rs:177`, `studio-tables/src/world/walk/tests.rs:117-123`, `studio-world/src/model_import_real_tests.rs:75`, `studio-worldview/src/tests.rs:1117-1188`, `src-tauri/src/commands/legacy_art_textures_tests.rs:26`, `src-tauri/src/legacy/map_edit_labels_tests.rs:173-201`, `map_edit_rows_tests.rs:394-414` (V) |
| A2 | Policy (owner, 2026-12-19) | Built-in `data.spk` v3 keys: the four keys (HEADER, INDEX, CONTENT, PATH) the official client's `data.spk` is made with, so a standard client opens with nothing set. **Policy:** official, public-client keys stay built in; a private server's keys are only ever user-supplied (a key file set under Keys, kept as a path, tried before the built-in keys) and are never bundled. | `studio-sah/src/archive/spk_keys.rs`, `SpkKeys::built_in` and `SpkKeys::read_file` (`spk.rs`), `ClientArchive::from_spk_first` (V; values not printed here) |
| A3 | Medium | Table-file saves have no handling for sharing violations (os error 32/33): the raw OS text reaches the user. The archive layer already has the right messages. | `src-tauri/src/commands/table_files.rs` via `FormatError::io`; compare `studio-sah/src/sah/edit.rs:30` (V absence, I exact text) |
| A4 | Medium | No crash recovery for unsaved table edits. Undo lives in memory only; a crash loses every unsaved edit. (The client change list and dungeon drafts do persist.) | `studio-tables/src/tables/session.rs`, `src-tauri/src/state.rs` (I, not exhaustively proven) |
| A5 | Medium | WebGL context loss is not handled in the model viewport: there is no `webglcontextlost`/`restored` listener; only `MapStage.tsx:225` has one. | `src/components/ModelViewport.tsx:133,292` (V) |
| A6 | Medium | No stale-row guard: only a document-level `revision`, no per-row version token. | `session.rs:380,605,655` (V) |
| A7 | Low | NaN floats are shown as `NaN(0x…)` to keep the bits, never rejected on input. The brief wants new NaN/Inf input rejected (existing bits kept). | `studio-tables/src/tables/cells.rs:22` (V) |
| A8 | Low | Extract: the 240-byte limit is on the entry name, not on the full target path; a file/folder name clash (`a` and `a\b`) fails at write time rather than up front; NTFS-only case-fold pairs are approximated. | `studio-sah/src/archive/extract.rs:167` (V/I) |
| A9 | Low | Free-space pre-checks exist only on the "anew" archive save and the script temp; the append save, folder writes and pair writes rely on `StorageFull` plus cut-back. | `edit_anew.rs:64-72` (V) |
| A10 | Low, portability | Unconditional `std::os::windows::fs::OpenOptionsExt` makes `studio-sah` and `studio-patch` Windows-only at compile time. | `studio-sah/src/sah/edit.rs:11`, `archive/folder_write.rs:7`, `studio-patch/src/patch/mod.rs:15` (V) |
| A11 | Info | CSP `connect-src` allows `https://d1n6dyqwf425eg.cloudfront.net`: the update check (`src/features/about/updates.ts:7`). That is fine for a single-user app, but it is the one outbound connection. It must stay user-initiated and carry no telemetry. | (V) |
| A12 | Info | Real-data tests pass vacuously when their env var is unset, unless `STUDIO_REQUIRE_REAL_DATA=1`. "Real client" claims in comments are unverified on a machine without samples. | (V) |

## 5. Gaps against the Public Edition brief

| Brief area | Today | Gap |
|---|---|---|
| Episodes | `Episode` = Ep4, Ep5, Ep6, Ep8 (`studio-tables/src/tables/episode.rs`; `project_set_episode(4/5/6/8)`). Layouts are chosen by trial parse; there is no detector with confidence. | No EP4.5/EP7/EP9 labels; no profile registry; no confidence score |
| Custom fork profiles | `LayoutStore` takes user `.bfbs` layouts for the grid. Record sizes and rules are Rust constants. | No declarative record layouts (JSON/TOML); no per-profile game-rule overrides |
| Canonical model | FlatBuffers table document; server-only fields live as named byte slots in the client record tail (`monster.rs:46-54`, `skill.rs:68-87`). Client, server and DB share column names via `server_link.rs`. | No unified row type across client, server and DB |
| Size limits | SData capped at **16 MiB** (`studio-base/src/sdata/envelope.rs:12`, not 32); raw files 32 MiB; `data.sah` index 32 MiB; 100,000 files per rebuild | The brief's ">32 MiB streaming" target maps to the 16 MiB SData cap |
| Codepages | 11: 1252, 1250, 1251, 1253, 1254, 874, 1258, EUC-KR (949), Shift_JIS (932), GBK (936), Big5 (950); exact round-trip or refusal with a `#hex` hint (`studio-document/src/tables/text.rs:11-23`) | No 1256 (Arabic); no UTF-16LE selector for tables (text files detect UTF-16LE by BOM); regional struct variants unknown |
| sysmsg / UI strings | text/ini read+write with codepage and BOM detection (`studio-worldfiles/src/config`) | No dedicated sysmsg editor |
| DB | MSSQL/PostgreSQL/SQLite, read-only default, parameterised, transactional, dry-run, full/delta dump scripts for all three dialects | Locked to the `PS_GameDefs` shape (`Items`, `Mobs`, `MobItems`, `ProductList`); no custom table/column mapping; no named player-data guard (the catalog check refuses non-game-defs DBs); no rollback-script generator; credentials not in a keychain (by design) |
| Shell | sidebar, tabs (keyboard, close and close-others, dirty dot), status line, Welcome | No tab pinning, split, drag-reorder or pop-out; no global right drawer; no Ctrl+B / Ctrl+J / `?` cheatsheet; no app-wide density |
| Onboarding | Welcome with open actions and recent items | No guided flow; no episode auto-detect step; **no demo sandbox; `npm run dev` has no mock layer** (the app needs Tauri) |
| Undo | per-table, in Rust; linked tables grouped | No named cross-file history panel; no journal |
| Quick Edit | Ctrl+K Find (screens, files, records by number or name), Ctrl+E tables popover | No prefixes, no inline edit slide-over, no macros hub, no Rust fuzzy index |
| Visual editors | Item, Monster(+Ex), Skill, NPC, Quest, Cash, Merchant goods, Grades | No dedicated SetItem, KillStatus, GuildHouse, PriestTalk or DualLayerClothes forms; no +20 enchant preview; no 6-way compare; no expected-kills simulator (U) |
| 3D | read-only viewer, effect editor, GLB export and import back to 3DC/3DO/DDS/ANI | No mesh, material or bone editing; no OBJ export; no FBX; no 3D-to-icon renderer; no context-loss recovery |
| CLI | `sah-recipe` only | No `shaiya-studio-cli` |
| Community packs | none | `.shstudio-pack` absent |
| Project file | `data-studio-project.json` v4 (name, client_root, archives, text_code_page, timestamps), refused inside clients | Profile/environment fields absent |

## 6. Decisions the existing code made that differ from the brief

These were deliberate choices, written down in the code. Changing them needs an owner decision, not a silent rewrite.

- **Database passwords are never stored** (`legacy/db/mod.rs:1-8`). The brief asks for OS keychain storage. Keeping
  "ask each time" as the default is stricter; a keychain would be an opt-in addition (ARCHITECTURE ADR-06).
- **Product name and identifier are "Data Studio" / `dev.datastudio.app`.** The brief says "Shaiya Data Studio".
  Renaming moves the settings folder (`edition.rs:6` + `tauri.conf.json`, kept in step by a test). "Shaiya" is a
  third-party trademark, which matters for a public product name (owner decision).
- **A world/map editor already ships** (0.1.2: `.svmap` + `.wld` editing, dungeon builder, 3D map view). The brief
  excludes world editor *changes*. The existing code stays as it is and is fenced off (ARCHITECTURE ADR-00).

## 7. Out-of-scope fence (do not touch)

`crates/studio-world`, `crates/studio-worldview`, `crates/studio-view`, `studio-art/src/legacy/{world,world_write,
zone,zone_write,dungeon,dungeon_write,world_extras}*`, `studio-tables/src/world/*` (writers), `src-tauri/src/
{game_view,legacy/map_edit*,commands/world_*,commands/legacy_maps*,commands/map_*,server_maps}*`, and in the frontend
`src/features/{world,servermap,gameview}/*`, `src/features/legacy/{LegacyMap*,openMap,mapSources,findMaps,portalPair}*`,
`src/components/{TerrainViewport,WorldMap2D,mapGrab}*`. The only allowed exceptions are read-only uses of `.svmap`
(already parsed by `studio-tables/src/world/svmap.rs`) for spawn backlinks, plus new read-only `map.ini` / `Obelisk.ini`
readers.

Item A1 touches test files inside this fence. Changing a test's corpus env var is a public-boundary fix, not a world
editor change, and needs the owner's yes (PROGRESS, open questions).

## 8. Real-data tests

Env vars in use: `STUDIO_LEGACY_SAMPLES` (folders `EP4`, `EP5`, `EP6`, `EP8`, each with `data.sah` + `data.saf`),
`STUDIO_REQUIRE_REAL_DATA`, `STUDIO_FOLDER_CLIENT`, `STUDIO_EP6_DATA`, one private-named capture variable (A1), `STUDIO_GLB_OUT`,
`STUDIO_MONSTER_EX`, `STUDIO_SPEED_FOLDER`, `STUDIO_SPK`, `STUDIO_SPK_NAMES`, `STUDIO_EP8_MONSTERS`, `SAH_EVIDENCE_DIR`.
`SHAIYA_CORPUS_DIR` does not exist yet. About 50 real-data `#[test]` in studio-tables, about 24 in studio-art; everything
else builds its fixtures in code (no checked-in corpus, no game files in git: V for `crates/`).

## 9. Verification baseline (run 2026-12-19 in this worktree)

| Command | Result |
|---|---|
| `npm run typecheck` | exit 0 |
| `npm run test:ui` | 1,233 tests, 1,233 pass, 0 fail (≈2.3 s) |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets -j 6` | exit 0, **0 warnings** (2 m 26 s) |
| `cargo test --workspace -j 6` | 2,748 passed, 0 failed, 65 ignored (corpus- or release-only) across 45 test binaries; whole gate ≈ 9 m 37 s on a cold `target` |
