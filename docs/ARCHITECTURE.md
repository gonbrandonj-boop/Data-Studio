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

## ADR-03: Crash-recovery journal and named undo history. Journal accepted and built (2026-12-21, not released); named history built 2026-12-22 (ADR-14)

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
- **Told before the table is opened (2026-12-24).** Home and a client's page list the tables of the open clients that
  have a left journal with steps to bring back (`table_journals_left`: `Journals::left_seen`, `left_now`). This only
  reads: nothing is replayed, removed or judged there, and the table's own offer, made once it is opened, stays the
  authority. The rule is that the list never hides an edit. A journal that names a save can be of the bytes before
  that save or after it, and holds different steps for each (a save that told the journal and never wrote its bytes
  leaves every step to bring back); so the count is taken against the table's bytes as they are now (its staged
  copy, else the client's own), as the offer does. A number is said only where the offer would say the same one:
  bytes no journal names (a table kept as a pair of files among them), a journal that does not read, a part of an
  action over several tables (which may be cut off) and typed text that was never entered are all listed without
  a number, and never left out. Whether the steps still fit the table as it is read now (a changed code page) is
  the offer's to say. Only journals of tables of open clients are opened at all: a journal's file name starts with
  a hash of the client's path and the table's name, and the names of an open client's files are known; for a name
  a client lists twice, the later file is the one named, as the game reads it. A journal in use, this studio's
  own included, is left out, and one that went away while the list was made is skipped. Every reader of left
  journals in one studio (the list, a table's look, bringing back, giving up, typed text) opens them one at a
  time, in turn, since each opens a journal alone and would take another's hold for a second window's.
- A successful save, or an explicit discard, deletes the journal. Journals never live inside game folders.
- **Named history.**
  - Every undo step gets a label at creation (e.g. "Clone Sword → #189", "Batch ×1.25 on 40 rows",
    "Push 14 Item rows to SQL Server").
  - A history panel lists steps across tables from the existing linked-undo order.
  - Selective revert of an older step is offered only when no later step touched the same cells. Otherwise the panel
    explains why, instead of guessing.

**As built (rulings of 2026-12-21, where the code differs from the decision above):**
- **Where.** `%LOCALAPPDATA%\Data Studio\journal\<key>.<time>-<process>.wal`, not under `places\<id>`: a table is
  journaled whether or not its client has a place, and the key is taken from the client's path and the table's name.
  A running studio holds its journal open so that no other may write it; a journal that can be opened alone was left
  by a studio that stopped.
- **Format.** Binary, not JSON lines: a head (base SHA-256, schema, layout, code page), then frames of length, CRC-32
  and one record. A record is the step itself, or a note: undone, redone, saved, a save about to be written. A frame
  cut short or with a wrong sum ends the journal there; what stands before it is kept.
- **Recovery.** Offered on the table's tab, never applied by itself. Each step is checked against the values it
  expects before it is applied; the first that does not fit stops the replay and says so. Undo steps come back as
  Undo steps. A save of some changes that was interrupted is finished or taken back as a whole, by the marker written
  before its bytes.
- **An action over several tables** (a repair, numbers given to linked rows; `undo_group/together.rs`) is all of
  its tables or none after a stop too. Each table's journal gets a mark that a part follows, then the part's steps,
  then the same mark again; a step between an opening mark and no closing one is never an edit of its own. Once the
  disk holds every part, each journal gets the word that the action is whole, and only then: the disk is asked,
  and a notice that stops no step (typed text that could not be kept) holds nothing back. Where a journal was in
  trouble, the word waits and is given once every part is on the disk or in its table's saved file
  (`Journals::tell_whole_late`, asked after every command on a table and before one is closed): after Try
  again, or after the table in trouble was saved, which is what its trouble says to do. A journal goes when its
  table is saved or closed; the actions it held a whole part of are written to `whole.said` in the journals'
  folder first, and that file answers as a journal does, so the order in which tables are opened and saved
  decides nothing. Recovery brings a closed part back
  when its own journal says whole, when work that is itself brought back follows it, or when another journal
  holds such a part of the same action; the action is matched by its number, its name and its tables together,
  and the number is made from the clock, the process and a count, so it is not one an earlier run gave. Anything
  else is left out and said as cut off. A journal that is there and does not read just now decides nothing: the
  part is neither brought back nor dropped until it reads, and the journal is not removed; a folder that does not
  list counts the same. Where it never reads, the person may bring the steps back without that part (`Found.unsure`,
  the window's second button), so one unreadable file holds no other table's edits for good. A step inside a part
  that does not fit takes the part's earlier steps back with it, and the part's opening mark is never copied
  without its closing one. A part brought back is tied to its action again (`table_journal.rs` `tie_again`): once
  every table has its part back, one Undo or Redo takes the action in all of them, as before the stop; while a
  table's part is not back, a step asks before it goes in the others alone. An edit the action took as its part
  without a step of its own (a number typed, then followed in other tables) is tied the same way. Where the
  tables stand on different sides of an action (it was undone in one of them only), nothing is tied: the step is
  each table's own, and recovery says so. Each tied step carries what its journal was told (`Marks`), so a journal
  started again from the table (`Writer::restart`) writes the same marks around it.
  Known limits: a table whose journal is still in trouble when the studio stops has no part on the disk, and the
  other tables then bring theirs back only where work followed it (Undo there asks first); an edit joined to a
  follow step in one Undo step comes back as two steps, the follow one tied. Left from the third
  review, each said to the person where it shows and none losing an edit unseen: an Undo of the action that the
  stop cut between two tables counts as work after the part in the table it reached, so the action then stands in
  the other table alone and recovery says the tables are apart; another journal's word is taken without asking
  whether that journal still fits its own table; a word is followed through one other journal, not a chain of
  them; with three tables or more, one table on the other side unties those that still agree; and taking a
  part back on a stop is exact only for parts of plain steps, which is all the three actions make.
- **A journal that cannot be written** never refuses an edit: the steps wait in memory, the table says so until it is
  saved, with Try again and Save a copy (owner's decision of 2026-12-21).
- **Typed and not entered text** is no step. It is kept beside the journal on every key and, after a stop, shown to
  be copied; the studio never puts it into a table.
- **A step read from a file is never taken on its word.** Beside the value it expects, every value it would put in
  is checked against the schema all the way down (a row has its object's fields, a list whole elements of its own
  type). A change of the file a save starts from is taken only on the file it was made on, except as the first such
  step on a table opened again: that table holds no such file yet, and the step is taken. A journal larger than any
  the studio writes is named and never read.
- **When no journal can hold all of the unsaved work** (the table differs from its saved file in a way no kept step
  leads to), the table says that crash recovery is off until it is saved, and the journal there was stays where it
  is. The studio never writes a journal that holds only the end of the work.
- **A left journal is removed only after** its steps are written and flushed in the table's own journal. The old
  file of a journal that starts again is removed only after the new one is flushed.
- **Every way to a table settles its journal** before and after it runs (`with_doc`), so a save, an Undo or a Redo
  that told the journal nothing is still followed by a journal of the bytes on disk.
- **Not covered yet:** tables opened from a file outside a client, and a client's server maps.
- **Known and left open** (each needs a program running as the same Windows user, or a file placed in the profile
  folder): a crafted journal can still cost memory and time while it is decoded, before it is refused; two studios
  that bring the same left journal back in the same instant both apply it; links placed in the profile's journal
  folder are followed. Journals of a client that was moved or deleted stay on disk until removed by hand.
- Code: `crates/studio-tables/src/tables/session/journal.rs`, `src-tauri/src/table_journal.rs`,
  `src/features/table/StepsKept.tsx`. Limits and measurements: `docs/PERFORMANCE.md`.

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

## ADR-14: Dependency index, repair and named snapshots. Built 2026-12-22 (not released)

- **One source of what names what:** the reference rules of the tables (`crates/studio-tables/src/tables/relations.rs`
  over the existing link rules). Nothing else may state a dependency; `docs/DEPENDENCIES.md` is rendered from them and
  a test holds the two in step. A kind of reference without a rule is listed as not followed, never counted as none.
- **One index per open client, in memory** (`src-tauri/src/checks/graph.rs`): records, references and texts, built by
  a job that can be stopped, off the window's thread. It remembers how the client's tables stood when it was read; a
  table changed, closed, undone, listed or read in another code page since makes it late, and a late index answers
  nothing until it is read again. A table merely opened does not. Nothing is written to disk.
- **Five states, never a bare "none":** found, missing, not indexed, named only, not connected. Impact is a reverse
  walk over the same index: what would lead nowhere, and what follows through those.
- **Repair** (`checks/repair.rs`, `session/repoint.rs`) writes references only, never an identity field. A dry run
  plans every change with its value before and after; the write is every ticked change of every table or none, as
  one undo step per table tied together, refused when a table changed since the plan. A refused whole takes back
  what it wrote and gives each table its Redo steps and saved mark back, also when the table's list of Undo steps
  was full and the step pushed its oldest one off (the table then stays unsaved where it was).
- **A removal or a new number is asked about** (`checks/guard.rs`) with a token bound to the client, the table, its
  revision, the rows and the operation. A removed row takes its own references with it, and only that row: a row
  of another table that is the same record stays, and what it names is counted. A renumbered row stays, so
  a reference it holds to its old number is counted. Not asked: a snapshot put back, Revert, Undo, a by-position
  model list's last row, and references from maps.
- **Maps** (`checks/maps.rs`) are read from the client and a linked server folder. A folder of the server's data
  that could not be read, a map the change list adds and a map it deletes are each named as not looked at, and an
  answer with any of them is not called whole.
- **Named snapshots** (`src-tauri/src/table_history.rs`, `session/journal/snapshot.rs`) are files in the studio's own
  data folder, outside the client, in the journal's frame format with a checked head. A snapshot holds the SHA-256
  of the bytes its rows were read from; a table whose writer pairs a row with its file's record by place takes a
  snapshot back only onto those same bytes. Refused, changing nothing: another kind of table or layout, another
  client's table, a table whose save started from another file, texts read under another code page than when it
  was taken, a table that is not edited, and bytes that are not a whole snapshot. Putting one back is one undo step and saves nothing; the table as it was
  is kept first.
- **Search** (`legacy/find_records.rs`, `src/features/findAsk.ts`, `findRules.ts`) reads this index and supersedes
  ADR-13's trigram proposal: measured with eleven clients it answers in 7 to 30 ms without one (`docs/PERFORMANCE.md`).

## ADR-15: The code page of a client's texts: told by the texts, chosen by the user, never written into a file. Built 2026-12-22 (not released)

**Why.** A table file does not say which code page its texts were written in. Until now every table of every client
opened in the project's page, and without a project in Windows-1252: a client in another language showed its names as
wrong letters, and one page for all open clients meant two clients of two languages could not both read right.
Saving was never at risk (below), but what a user typed over a wrongly shown name was typed in the wrong page.

**Decision.** One resolver, `src-tauri/src/legacy/route/page_of.rs`, decides the page a client's tables are read in,
first to last:

1. the page chosen for a table by hand (`route/pages.rs`), kept for that table until Automatic is chosen for it (M7.2,
   below): for a client's table in that client's `setup.json` by the table's path in the client, for a table file on
   the disk in the studio's own folder, by the full path of the file its texts are in and with that file's SHA-256
   (an Episode 8 table opened by its data file or by a language file keeps one choice a language file);
2. the page chosen for its client, kept in that client's own `setup.json` and so in no other client's;
3. the project's page, when the open project has one;
4. what the table's own texts say, when they settle it (`page_fit::Advice::settled`);
5. what the texts of its client's large tables say, when they settle it (item, skill, monster, quest and mall tables,
   old and Episode 8, read once per open client and again once its change list moved or it was saved: a table
   replaced there can make it a client of another language);
6. Windows-1252, and the table says so: when its texts have letters past ASCII that Windows-1252 does not fit, or
   that two pages read as two languages (ő or õ), its header shows "Check code page".

The project's page (3) never replaces 1 or 2: a table given a page by hand keeps it, and so does every table of a
client that has a page of its own, whatever that table was last told. A reader of many tables shows each table's
names in the page that table is shown in (`page_of::TablePages`): Find's index, where-used, the checks of links,
rules, files and effects, and the names maps show; the index is read again once a table is shown in another page.
The comparison of two tables shows each side in its own table's page, and a line or a row taken over is the text
the other side shows, written in this table's page, or refused when this page has no bytes for it (M7.2, below). The
pairing with a server's file reads a client's table in the page that table opens in (`page_of::reads_in`), and the
server's copy in the same; so does the reader of drop grades.

A table tells the window where its page came from (`TableInfo.pageFrom`) and whether its texts may be shown wrong
(`pageUnsure`). A table file opened from the disk, outside any client, goes through 3, 4 and 6.

**When texts settle a page** (`crates/studio-document/src/tables/page_fit.rs`). Only one answer may be left, at least
five different texts with a letter past ASCII, five such letters that are not signs ("™" and "…" stand in one place
in many pages and are no language's), and at most one text in a hundred that does not read. A page with an
alphabet to test against (the Latin, Cyrillic, Greek and Turkish pages) needs 95% of its letters in that alphabet. A
page told by where its letters stand (Thai, Korean, Simplified and Traditional Chinese, Japanese) needs 40 letters,
85% of them among the page's common ones, a lead of 0.2 over every other page that shows the texts otherwise, and its
own sign: Thai consonants, Japanese kana. Anything less settles nothing and the page is left for the user: too few
texts, two languages in one table, bytes that are text in no page, and a page that is not offered (Hebrew, Arabic,
Baltic, the DOS and KOI8 Cyrillic pages, EUC-JP). UTF-8 is offered since M7.2 and is told by the bytes alone: at
least five different texts with a letter past ASCII, every one of them well formed UTF-8; a text cut off inside its
last letter (a name longer than its field) is let through beside five whole ones.

**No byte of a file changes because a page was told or chosen.** The readers keep every text's bytes; a page only
decides how they are shown and what a typed letter is written as. A table with unsaved edits, or with Undo or Redo
steps that would read differently, keeps its page and is named (the rule that was there before). An `.SData` whose
names were decoded as it opened is read again from the bytes it was opened with, in an archive and now on the disk
too; a file saved since it opened keeps its page until it is opened again. A client's chosen page also reads and
writes its text files; what its tables tell is not taken for them (they are other files, often left in the game's
first language) and they stay Korean (949) by default.

**Acceptance cases (automated).**

| Case | Where |
|---|---|
| Each old table that holds text (Item in both record sizes, Monster, Skill, NpcSkill, NpcQuest, Cash, SetItem), written in each of nine languages, tells its page, reads every text as written in it and saves as the same bytes | `sdata/tests/pages_detect.rs` |
| The Episode 8 data file with its text file, the same nine languages | `sdata/tests/pages_detect.rs` |
| Plain names, two texts, two languages in one table, and bytes of no page settle nothing, in every one of those tables | `sdata/tests/pages_detect.rs` |
| Every one of those files, with texts of eight languages and broken bytes at once, opened in each of the eleven pages, saves as the same bytes; a number edited changes only its own bytes; a text typed is written in the table's page with no other text touched; a letter the page cannot hold refuses the save and writes nothing | `sdata/tests/pages.rs` |
| The settling rule itself: each language, plain names among them, too little, a broken text, two languages, pages that are not offered, a few unread texts in a large table | `studio-document` `page_fit/tests.rs` |
| In the app: a client's table opens in the page its texts tell and no file changes; a small table takes what the client's large tables tell; a table nothing tells opens as before and says when it may be wrong | `route/page_of/open_tests.rs` |
| A page chosen for one client changes its open tables, is kept when it is closed and opened again, and leaves another open client as it was; Automatic gives the told page back | `route/page_of/open_tests.rs` |
| A table with edits, and a table with a page chosen by hand, keep theirs when their client's page is chosen; the project's page leaves the tables of a client with its own | `route/page_of/open_tests.rs` |
| A name typed in a told page is written in it into the change list, every other name's bytes as they were, and reads back after a reopen | `route/page_of/open_tests.rs` |
| A table file on the disk tells its page, is shown in another by hand, and is written in the page it is shown in | `route/page_of/open_tests.rs`, `route/pages/tests.rs` |
| A client's chosen page reads and writes its text files | `legacy/text_tests.rs` |
| The project's page leaves a table with a page of its own, and every table of a client with one, also one that kept its page for its edits | `route/page_of/open_tests.rs` |
| Find shows a table's names in the page the table is shown in, is late once that page is another, and read again shows them as the table does | `route/page_of/open_tests.rs` |
| What a client's large tables tell is read again once a table was replaced in its change list | `route/page_of/open_tests.rs` |
| Texts two pages read as two languages mark the table unsure; signs alone settle nothing; a table mostly of one language takes its page and an even mix takes none | `route/page_of/tests.rs`, `page_fit/tests.rs` |
| Undo of a page chosen by hand gives the table the page it had and where that had come from, in every table or none; it is refused once the client's page was chosen since | `route/pages/tests.rs`, `tests/ui/pageAdvice.test.ts` |
| Find is late once a project with a page is opened over a client, and once it is closed; the names a map shows follow the page their table is shown in | `route/page_of/open_tests.rs` |
| Texts that partly do not read in the client's page mark the table unsure | `route/page_of/tests.rs` |
| Edits kept by the crash journal under one page are offered, not brought back, in a table that opens in another, and come back whole once it is shown in that page | `table_journal_tests.rs` |

**Acceptance cases (real window, 2026-12-22).** Debug build on a scratch profile, three small clients and a table file
written by a test (`STUDIO_PAGE_CLIENTS`), of no game's files: a Chinese and a Korean client open side by side each in
its own page with no choice made; a small table takes its client's page; the client's selector changes that client's
open tables alone and Automatic gives the told page back; the table's own selector changes one table, refuses a page a
name would not read in and says so; a table nothing tells shows "Check code page", loses it when a page is chosen
and shows it again on Automatic; a table file tells its page and is shown in another without closing; a name typed in
Chinese is saved into the client, and after the studio is stopped and started again the client tells the same page,
holds the name, and each client still has its own choice; Find shows a name as its table shows it, follows a table
shown in another page by hand, and follows the Undo of that. 33 checks, all passing on the build with both reviews'
fixes; one fault found by the first run and fixed (Automatic had cleared the "Check code page" mark).

**Review.** One independent review of this change (2026-12-22): one serious finding (the project's page replaced a
page chosen by hand) and ten smaller ones. Fixed with tests: the project's page, the unsure mark with two answers, a
setup that does not read is asked again and not taken for "none chosen", what the large tables tell is read again
when the client changes, signs alone, a table that opens while a page is chosen is opened again, a client's server
map follows its client's page, readers show names in the table's own page, Undo keeps where a page came from, texts
that do not read mark the table unsure.

A second independent review of those fixes found no path that writes a text in another page than the one its table
shows, none that writes a client's file other than its own setup, and no page of one client read for another. It
found three stale caches and four smaller gaps, all fixed with tests: Find's index is late once the page its client's
tables open in is another or another's (a page chosen during a reading, a project opened or closed); the names a map
or a reference column shows are late once their table is shown in another page; an Undo of several tables changes
nothing at all when one refuses; an Undo is refused once a page was chosen for the table's client or the project
since; a table file that opens while the project's page changes is read again; texts that partly do not read in the
client's page mark the table unsure. Accepted and not changed: what a client's large tables tell is read again after
every change of its change list, also when it told nothing the time before (a reading of up to nine tables).

**Changed in M7.2 (2026-12-23, not released).** A reading of this record against the code listed eleven suspected
gaps. Each of the first ten got a test that had to fail first (made-up files only); nine failed and were fixed, one
(the reported mall names) passed as it was and stays as a regression test; the eleventh was this record.

- **A page chosen by hand is kept, and Automatic takes it away.** The choice is kept as resolver step 1 says and
  comes before the client's and the project's page. `table_reset_pages` gives open tables back to Automatic;
  `legacy_table_page_set` chooses or gives back the page of one table of a client by its entry, open or not, which is
  how the texts sheet sets the page of one language's file. Every reader of a client's table asks
  `page_of::of_table`: the open table, the texts sheet, Find, the translations report, the pairing with a server's
  file and the drop grades (the import of a language file from the disk asks for that file's own choice). A choice that
  could not be written down is said (`PageChange.notKept`); the table still has the page. A file on the disk with
  other bytes than when the page was chosen opens as if nothing was chosen; a save by the studio keeps the choice.
- **A late answer never replaces a choice.** A client's or a project's page that arrives while a table is read, or
  after the tables to change were picked, leaves a table whose page was chosen by hand meanwhile.
- **A row added in one language** reaches the other language files as text: the same bytes where the pages are the
  same or the text is plain, written in the other file's page where that page has the letters, and refused, naming
  the row, the column and both pages, where it has not. Bytes typed that read in no page are copied as bytes.
- **The advice shows the table's own texts** as each answer reads them, up to three and the same texts in every
  answer, so two answers are told apart by reading (`PageFit.samples`).
- **Rows left in another language.** A table mostly in one language keeps that page, is marked unsure, and the advice
  counts the texts that look written in another page (`PageAdvice.mixed`). A short text cannot be told, so a count of
  none does not say there is none.
- **A mall name longer than the game's 50 bytes** is refused with the row, the field and the limit, and nothing is
  written.

| Case (automated, M7.2) | Where |
|---|---|
| A made-up mall file with the reported names reads right on the first open, from an archive and from the disk | `route/page_of/report_tests.rs` |
| The sheet reads each language file in its own page, in a page chosen for it by hand, and a page set for one language leaves the others | `route/page_of/report_tests.rs` |
| A row added in one language is not put into another in the wrong page; its texts reach a file of another page as text or not at all | `route/page_of/report_tests.rs`, `sdata/tests/other_languages.rs` |
| A comparison shows the other client's texts in the page that client tells; a line taken is the text that client shows; a file read in another page gives its texts as it shows them | `route/page_of/report_tests.rs`, `session/changes/compare_tests.rs` |
| Find, the translations report and the import read each language file in its own page | `route/page_of/report_tests.rs` |
| A page chosen by hand is given back to Automatic, and is kept when the table is closed and opened again | `route/page_of/report_tests.rs` |
| A made-up table in UTF-8 is read in a page that is offered; one with a row in another page says its texts may be wrong; a mall name that is too long is refused by row, field and length | `route/page_of/report_tests.rs`, `page_fit/tests.rs` |
| A late client page does not replace a choice by hand, while the table is read and after the tables were picked; 200 rounds of both at once leave the choice | `route/pages/tests.rs` |
| The advice shows a real name in each page that fits | `route/pages/tests.rs` |
| Steps kept by the crash journal under a page chosen by hand fit at once when the table opens again, since it opens in that page; given back to Automatic they are offered as before | `table_journal_tests.rs` |
| The words and the seams of the window: Automatic on a table, for ticked tables with Undo and Redo, for one language of the sheet | `tests/ui/pageAdvice.test.ts` |

**Real window, M7.2.** `m9p.mjs` on made-up clients (disposable copies of the three small clients and the table
file above, and a made-up client of three languages): results in `ACCEPTANCE.md`.

**Not covered.** No client in a language other than plain Latin was at hand: the sample clients' tables hold no text
past ASCII, so every case above runs on files the tests make, and the rule that counts rows left in another language
has never met real data. One real file has been opened: a copy of the Cash.SData the report was about, by itself and
outside its client, found as Simplified Chinese from its own texts (`docs/ACCEPTANCE.md`, "M7.2"); the first run on a
real client of another language is the owner's. A setup file that cannot be read chooses no page and is only written to
the log. A text that reads the same on both sides of a comparison in two pages is not listed as a difference; the
other way round, two texts of the same bytes that read differently in the two sides' pages are not listed either
(the comparison takes equal bytes as equal before it looks at pages: found by the M7.2 review, left open). Automatic
is refused for a table when a text that reads now would not read in the page Automatic gives. An imported language
file is read in the page chosen for it by hand, else in what its own texts settle, else in the open table's page, and
then the preview says that page is a guess; no client or project page is asked for a file that is in no client. A
save that adds a row to another language's file whose page is a guess warns of it and still saves. The file that
keeps the choices for tables on the disk is held by one studio at a time only inside that studio: two studios can
overwrite each other's choices there, and a choice whose file could not be stamped after a save is dropped at the
next open, with a line in the log only. A page the studio does not offer cannot be chosen.

**After the M7.2 review (2026-12-23).** Fixed with a test each: the pairing and the drop-grade reader used the
client's page; a hand choice made again by Redo for the page a table already shows was not kept; a table opened by
its language file kept its choice under another name than it was looked up by; the import took its page from the
file's bytes alone; a choice the setup could not keep was an error though the open table had changed; another open
table of the same text file did not follow; a client's or project's page replaced a document whose file has a kept
choice; two choices for one table at once could leave the table and the kept choice disagreeing; "never translated"
compared bytes across pages; one cut name hid UTF-8; a table kept for drawing stayed in its old page.

**After the second and third review rounds (2026-12-23).** Fixed with a test each. A save warns of a guessed page
before anything else it says. Another open table of the same text file that keeps its page, or whose choice was not
kept, is named. A pair says its page and whether it is a guess (`PairState.codePage`, `pageUnsure`); a pair open
when its page changes is read again, or with edits is told to be read again, and a save after a page change is
refused. A file of kept choices that cannot be read leaves the tables alone and marks a table file opened then as
unsure. An import whose page is a guess says so in its preview, also when a page chosen by hand is contradicted by
the texts. A value taken from the other side of a pair is that side's text as read then: when the pair's page
changes before the save, such a value with letters past ASCII is held back and named, never written in the new
page. A file the studio itself writes anew outside a table's save (a backup put back, a paired save into the
server's file, the Undo of one) keeps the page chosen for it by hand (`file_pages::written`).

Left open by those rounds: a kept choice whose stamp could not be renewed after a save is said only in the log;
Undo and Redo in the page window can miss a table of the same text file opened since; an import reads kept choices
that cannot be read as none; a project's page is set in memory before the project file is saved; a page change that
lands between the check and the mark of another choice for the same table can leave the two disagreeing.

**After M7.3 (2026-12-24).** The file of choices for tables on the disk (`table-pages.json`) is read, changed and
written under a lock on its folder, so two studios of this build no longer overwrite each other's choices. A choice
is the file's by the stamp of its bytes; a save changes the bytes, so three rules keep the choice with its file
across a save, whichever studio looks when (`route/file_pages.rs`):

1. Before a studio writes a file it says the stamp of the bytes it is about to write (`writing`, kept as `next`
   beside the choice). A studio that opens the file after the write and before the stamp was renewed finds its
   bytes named, and takes nothing away.
2. A choice found for other bytes is taken away only as it was found (`outdated`, with the stamps seen): one that
   another studio renewed or announced meanwhile stays.
3. A save that is about to be refused, because the file changed on disk, says nothing: it would replace what the
   other studio said for the write that changed the file.

What could not be kept is said in the window where the change was made, and Undo and Redo of a page change say it
too. Left open: a table that was opened before another studio saved its file, and whose page is then chosen by
hand, stamps the choice with the old bytes, so it is dropped at the next open; a build before this one takes no
lock and writes the file without `next`; a write that fails after it was announced leaves `next` behind, which
matches nothing but the bytes that were not written.

## ADR-16: A model, its picture and a clip are documents with steps; the game file is written from them. Built 2026-12-23 (M7.1, not released)

**Why.** M7 is thirteen stages of modelling, painting, rigging and animation (`docs/M7_ROADMAP.md`). The game's own
files hold far less than an editor does: one mesh, three bones a point, one picture, keys per bone. If each tool
wrote the game file directly, every later stage would have to undo that, and nothing a user did could be taken back
after a restart.

**Decision.**

1. **One document per game file** (`src-tauri/src/legacy/mesh_doc.rs`, `paint_doc.rs`, `clip_doc.rs`): the bytes it
   began on, and steps that can be written down. What is shown, staged or saved is made from the first file and the
   steps in effect, through the same checked writers as before. Every view of the file holds the same document; a
   tab that closes lets go of it.
2. **A step is data** (`crates/studio-art/src/edit/*`): points, edges and faces are named by ids that stay the same
   through every step, so a selection, an undo and a later stage's modifier all mean the same thing. A step that
   would give a file the game does not read (over its counts, a fourth bone, a key the clip format has no place
   for) is refused in words and changes nothing.
3. **Three ways out, none of them silent:** the client's change list (one Replace, written by Save on the client's
   page), a new file that is never inside a client, and for a mesh a source project (`.shmodel`) that holds the
   first file and every step. A document says when the change list holds another file than the one its steps were
   made on, and then offers only a new file or starting over.
4. **Steps are kept as they are made** (`mesh_doc_keep.rs`, `step_keep.rs`) in the studio's own data folder, never
   in a client: a studio that stops loses none. After a restart they are offered and brought back only when asked,
   by making each step again on the file it began on. A write that fails never refuses a step; the document says
   that its steps are not kept.
5. **The view only draws and asks** (`src/features/legacy/edit3d/*`): a drag is previewed in the page and sent as
   one step when it ends. A lost graphics context makes the view anew.

**What later stages add without changing this:** new kinds of step and of document (a scene of several objects, a
modifier stack, layers of paint, a skeleton), each kept in the source project and baked into the game file on the
way out. What the game file cannot hold stays in the project and is said in the export's review.

**Checked.** `docs/M7_CAPABILITIES.md` names, row by row, what is tested and what was run in the real window.
Nothing is game-verified: the game checks are the owner's.

**Not done.** The lock on the open documents is held while a step is written to disk, so a very large stroke holds
other picture commands for that moment. A document that fails to look at the change list when it opens logs it and
goes on. Both are listed for M7.2.

**M7.3: what a project's log promises (2026-12-24).** A scene's project file is its steps, made again when it opens
(`crates/studio-art/src/scene/history.rs`, `project.rs`; layout 3, layouts 1 and 2 read for good and never
written). Four rules follow from that, each with tests:

1. **Numbers are the numbers.** Steps are text; `serde_json` is built with `float_roundtrip`, so a number reads
   back to the bit, and one a file cannot hold is refused before the document changes.
2. **A number names one thing for good.** Undo takes the scene back, not the numbering: the history keeps the
   highest numbers ever given and writes them into the log (record `F`, `Entry::Floor`) when steps are taken back
   and before a step made above them. A log read to a stop keeps a numbering at its end.
3. **A step is made again as it was made then.** A rule added later is either a refusal asked only of new steps
   (`scene::ops::asked`), or it is switched on by a field the step carries, absent in older files
   (`SceneOp::Origin.stays`, `Op::Weld.mixed`). The two places that take a new step set those fields
   (`as_asked_now`, called by `History::step` and by a model document's `edit`), so the page cannot forget them.
   The layout 2 fixtures in `crates/studio-art/tests/fixtures/shmodel-v2/` hold what M7.2 wrote, with the bytes
   it exported.
4. **A log that stops is not the end of the file.** Four kinds of stop are told apart; the original is never
   written; what stood before the stop opens as a recovered copy that saves only to a new file.

A modifier is a step like any other and is evaluated from the source mesh by one function for the view and for
the export (`scene/stack.rs`, `built(scene, object, For::View | For::Export)`), so the two cannot differ, and a
bake is that function's result written as a step. Each scene has a lock of its own.
