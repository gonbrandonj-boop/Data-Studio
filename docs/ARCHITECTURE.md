# Architecture decisions (Public Edition)

Decisions for the Public Edition program, recorded as ADRs. The ground truth they build on is `docs/AUDIT.md`. Rule
for every ADR: **extend an existing primitive before adding a parallel one.** The code base already has one table
document, one save pipeline, one undo session, one recipe format and one process launcher, and each ADR names which
of them it extends.

Status values: **Proposed** (awaiting the owner), **Accepted**, **Superseded**.

---

## ADR-00: Scope fence and public boundary. Accepted (from the brief)

- No multi-user, networking, telemetry or cloud features. The only outbound connection today is the user-started
  update check (`src/features/about/updates.ts`, CSP `connect-src`). It stays user-initiated and sends nothing about
  the user.
- The shipped world/map editor is frozen: no changes, no refactors (fence list in `AUDIT.md` §7). New read-only
  readers for `map.ini` / `Obelisk.ini`, and read-only use of the existing `.svmap` reader, are allowed for spawn
  backlinks and diagnostics.
- Public repository rules:
  - no owner paths, private server names, private formats or keys;
  - real-data tests take their corpus only from env vars (`SHAIYA_CORPUS_DIR`, existing `STUDIO_*`), never from a
    hard-coded default path;
  - no game files in git;
  - security review before any push.

## ADR-01: Episode and custom-fork registry. Proposed

**Today:**
- `studio-tables::tables::episode::Episode` = Ep4, Ep5, Ep6, Ep8.
- Readers pick a record size by trial parse.
- `LayoutStore` (`studio-document/src/tables/document.rs`) already loads user `.bfbs` layouts by id for the grid.
- `docs/sah-recipe.schema.json` shows the pattern for user data validated against a schema (schemars-generated).

**Decision:**
1. A **profile** is data, not code: one JSON document (`profile` format, version 1), validated against a schema
   generated from the Rust types (as `sah-recipe` is). A profile holds:
   - its base episode: EP4, EP4.5, EP5, EP6, EP7, EP8 or EP9+. EP4.5, EP7 and EP9+ start as labels over the nearest
     proven layout until real files prove otherwise;
   - record-size and field-layout overrides per table;
   - id widths, level counts and caps (max enchant, default `20`; drop math, `100` or `1,000,000`; merchant caps);
   - enum and bitmask labels, the codepage, and DB table/column mapping.
2. Built-in profiles are generated from today's constants, so the constants remain the single source and the
   profile is a view of them. A user profile overrides values; it never replaces the reader.
3. **Write gate.** A table read through a user-declared layout gets T4 (read-only, hex view) until the layout passes
   the existing self-check: parse → serialize → byte-identical on the user's own file (`sdata.rs` `written()`).
   Passing unlocks writing for that file's fingerprint only. This keeps "no unverified writes" mechanical.
4. **Detection** returns candidates with a confidence score from signals the readers already compute: record-size
   fit, envelope signature, `SEALED` membership, text-pair presence. The user can always override.
5. A **migration wizard** reuses `episode.rs` conversion, which already reports "Lost" fields. It adds "defaulted"
   and "clamped" to its report before anything is written.

## ADR-02: Canonical table model. Proposed

**Today:** one FlatBuffers table document per file. Server-only fields are named slots in the client record tail.
`server_link.rs` maps client values to server columns by name, "worked out here and never typed twice".

**Decision:**
- Keep the table document as the single source of truth. Do not add a second row type.
- Add one **column catalog** per table kind, extending `server_link.rs`: client slot ↔ server `.SData` field ↔ DB
  column ↔ unit and label. Grid, forms, compare, DB diff and SQL generation all read it, and a profile (ADR-01) can
  override its DB side.
- Unknown slots stay visible in "Advanced / Raw", as today.

## ADR-03: Crash-recovery journal and named undo history. Proposed

**Today:**
- Undo lives in memory in `tables::Session`, with up to 500 steps and grouped steps.
- `undo_group.rs` steps linked tables together.
- The client change list already persists immediately (`legacy/changes.rs`, `changes.json` + copies) under
  `%LOCALAPPDATA%\Data Studio\places\<id>`.

**Decision:**
- **Journal.**
  - Each table session appends its edit operations (the same `Edit` values undo uses) to
    `places\<id>\journal\<file-key>.wal`, one JSON line per committed step.
  - The file is headed by the base file's SHA-256 and the profile id.
  - Writes are flushed per step and fsynced at most every 250 ms. That bounds loss to the last 250 ms without
    blocking typing.
- **Recovery.** On open, a journal whose base hash matches the file on disk is offered as "Recover N unsaved
  changes". Replay goes through the normal validated edit path, so a refused step stops the replay and is reported.
  A journal whose base hash differs is kept aside, never applied.
- A successful save, or an explicit discard, deletes the journal. Journals never live inside game folders.
- **Named history.**
  - Every undo step gets a label at creation (e.g. "Clone Sword → #189", "Batch ×1.25 on 40 rows",
    "Push 14 Item rows to SQL Server").
  - A history panel lists steps across tables from the existing linked-undo order.
  - Selective revert of an older step is offered only when no later step touched the same cells. Otherwise the panel
    explains why, instead of guessing.

## ADR-04: Stale-row guard. Proposed

Each row in a `Session` carries a version counter that is bumped on every change to it. Commands from the UI carry
`(row key, version)`. A mismatch refuses the change and returns the row's current values, while the UI keeps the
typed draft and shows a diff with Retry. This extends the document-level `revision` rather than replacing it.

## ADR-05: 3D: canonical model in Rust, Three.js as the view. Proposed

**Today:** Rust decodes meshes, clips and effects, and the frontend gets buffers. The writers (`mesh_write`,
`ani_write`, `effect_write`) re-read their output with the client reader.

**Decision:**
- Mesh, material, bone and weight edits are **commands applied in Rust** to the decoded model, with their own undo
  stack. The writers stay the only path to bytes.
- Three.js only renders the buffers Rust returns, plus gizmo previews. A lost WebGL context is rebuilt from Rust
  state, so no edit lives only in the GPU or in JS.
- Context loss: every viewport listens for `webglcontextlost` / `webglcontextrestored`, shows a banner and rebuilds.
  `MapStage.tsx:225` is the existing pattern.

## ADR-06: Database credentials. Accepted 2026-12-19

**Today:** passwords are asked for on every connect, held in `Zeroizing<String>`, and never stored, logged or sent
to the frontend after entry.

**Decision:**
- Keep that as the default: it is stricter than the brief.
- Optionally, per connection, "Remember in Windows Credential Manager". The Win32 credential API needs FFI, so this
  goes either:
  - (a) into a small isolated crate with `unsafe_code = "deny"` and one allowed module, like `studio-drag`; or
  - (b) through the `keyring` crate.

  Both are new dependency surface and need the owner's approval (`CLAUDE.local.md` rule 5).
- Never store credentials in prefs, project files, logs or frontend state.

**Owner decision (2026-12-19):** ask every time stays the default. Credential Manager storage is only ever an
optional, per-connection "Remember password" toggle, if it is added; the (a)/(b) route is asked then.

## ADR-07: FBX boundary. Accepted 2026-12-19 (option b)

**Constraint:** core crates keep `unsafe_code = "forbid"`. GLB (hand-written, no `gltf` crate) stays the canonical
interchange: it already carries meshes, skeletons, weights, clips and textures both ways.

| Option | What it gives | Cost |
|---|---|---|
| (a) Pure-Rust binary FBX reader (`fbxcel` or equivalent) | Import of binary FBX 7.4/7.5 nodes. Geometry, skin and animation must still be interpreted by us. No ASCII FBX, no writer. | A new dependency; a large interpretation layer; import only |
| (b) Detected local Blender as a bridge | FBX ↔ GLB both ways, through Blender's own importers and exporters, run headless with a bundled conversion script. Skeletons and animation included. | Only works when the user has Blender. Runs an external program through the existing `process.rs` (user-configured path, never a frontend string). Output is validated by our GLB importer. |
| (c) `ufbx` sidecar executable | Full FBX read; `ufbx_write` is young | C code, built and shipped outside the workspace; a second toolchain; distribution and signing |

**Recommendation:**
- Ship (b) first, as an optional feature that is hidden until Blender is found or configured. It needs no new crate
  and no `unsafe`, and gives real 3ds Max round-trips through FBX.
- Revisit (a) for import without Blender only if users ask.
- **Owner conditions:**
  - Blender is found locally and started with an argv list, never a shell string;
  - zero `unsafe` in core crates;
  - a clear status message when Blender is not installed.
- GLB stays hand-written. A `gltf` crate is added only for a concrete defect.
- Preflight checks (bone caps, weights per vertex, UV range, texture sizes) run on the GLB side, so they cover every
  path.

## ADR-08: Database sync contract. Proposed

Keep the existing contract:
- read-only connect;
- a per-connection write switch;
- parameterised values and quoted identifiers;
- a plan token from the dry run;
- one transaction, with every UPDATE changing exactly one row and read back;
- full rollback on any difference.

Additions:
- Mapping comes from the column catalog (ADR-02), overridable per profile. The fixed `PS_GameDefs` shape becomes the
  built-in mapping.
- A **rollback script** is generated from the read-back pre-images of the same transaction, and saved next to the
  existing per-save script.
- Generated migration scripts for MSSQL, PostgreSQL and SQLite are dialect-tested on SQLite in CI-less local runs.
  MSSQL and PostgreSQL scripts are tested by text snapshot, plus a live run when the owner points a test at a server
  (env var).
- **Player-data databases** (`PS_GameData`, `PS_UserData`, `PS_Billing`) stay refused by default, as today through
  the catalog check. Reading them would need a separate, explicit, per-session unlock; writing them is not planned.
- After a push, a restart checklist names the server process each changed table needs (`ps_game`, `ps_dbAgent`,
  `ps_session`, `ps_login`), from a table in the column catalog.

## ADR-09: `.shstudio-pack` community packs. Proposed

- A pack is a ZIP holding only JSON documents of known kinds: profiles (ADR-01), recipes (`sah-recipe`), enum
  labels, saved filter views, and declarative edit recipes. Plus a manifest with name, version, author and the list
  of entries.
- Reading reuses the patch reader's ZIP checks (`studio-patch`), which already refuse:
  - path traversal, drives and device names;
  - encrypted entries, ZIP64 and bomb-style directories;
  - key-file names.
- Added caps: pack ≤ 8 MiB, ≤ 256 entries, entry ≤ 2 MiB.
- Every entry is validated against its schema; unknown fields are refused (as `RecipeDoc` does).
- **Zero code execution.** A recipe in a pack that carries script layers is imported with scripts **off**. Turning
  them on is the same per-recipe owner action as today, and they run only in the jailed host.
- A field that could hold key bytes is refused (as `profile.rs` does). Keys never travel in packs.

## ADR-10: Headless CLI. Proposed

- A new crate `crates/studio-cli`, a binary over `studio-formats`, so it shares every reader, writer and check with
  the app.
- Subcommands: `inspect`, `validate`, `unpack`, `repack`, `decrypt`, `encrypt`, `export`, `import`, `diff`,
  `migrate`, `sql-gen`, `patch-build`, `patch-apply`, `bench`.
- The existing `sah-recipe` binary keeps working; its subcommands move under `… sah` with the old binary kept as an
  alias.
- The binary name (`shaiya-studio-cli` per the brief) waits on the naming decision (AUDIT §6).

## ADR-11: Demo sandbox and synthetic corpus. Proposed

- Today's synthetic fixture builders (`items()`, `monsters()`, `skills()` in `studio-tables` tests, `mini_client` in
  `studio-sah`) move into a `fixtures` module behind a cargo feature. The tests and the demo then share one
  generator.
- "Open demo workspace" writes a generated client (a `data.sah`/`data.saf` with synthetic tables, plain textures and
  meshes made in code) under `%LOCALAPPDATA%\Data Studio\demo`. The client is marked as a demo in the status bar and
  can be reset in one click. It contains no game assets.
- `SHAIYA_CORPUS_DIR` becomes the one documented variable for real-client tests. The existing `STUDIO_*` variables
  stay as aliases, so nothing breaks.

## ADR-12: Project and environment file. Proposed

- Extend the existing `data-studio-project.json` (manifest v4 → v5) instead of creating a parallel `.shstudio-proj`.
  v5 adds:
  - environments (`Dev Local`, `Staging`, `Live Prod`), each with client, server `Data` folder, DB connections
    (without passwords), profile id, codepage and a live lock;
  - pinned records and saved views.
- The `.shstudio-proj` extension can be an alias of the same manifest if the owner wants the name.
- A **live** environment turns the existing `live_game_pc` guard on for its targets and adds a framed UI state. It
  starts locked.

## ADR-13: Quick Edit index. Proposed

- The per-row search text already cached by `view_cache.rs` becomes the input to one Rust-side index per open
  client: a trigram index across tables, records, files and commands.
- The index is updated incrementally from the same edit notifications that refresh the cache.
- Target: under 100 ms for a query over 100k rows, measured by a `bench` test before and after.
- The palette (`FindLayer.tsx`, `findRules.ts`) keeps its UI and gains prefixes (`>`, `@`, `#`, `:`, `/`, `?`) that
  scope the query.
