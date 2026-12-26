# Format matrix

Every format the Public Edition brief names, with its honest tier today. Baseline: Phase 0 audit, 2026-12-19, commit
`b515d54`. Update a row only together with the test that proves the new tier.

| Tier | Meaning |
|---|---|
| **T1** | Byte-exact read + write: parse → serialize gives identical bytes when unmodified, proven by a test |
| **T2** | Semantic read + write: parse → serialize → re-parse is equal; unknown and trailing bytes kept |
| **T3** | Read-only, verified against the client's own reader or real files |
| **T4** | Read-only / experimental: spec unverified, writing blocked |
| **T5** | Planned / missing |

**Proof** column: **S** = synthetic in-repo fixture test (runs everywhere), **R** = real-client test (skipped unless
its env var is set, see `AUDIT.md` §8; not re-run in this audit), **RT** = runtime self-check (the writer re-reads
its own output before anything is written), **—** = none.

## What the studio itself answers for each kind of file

Made from the code (`studio-formats/src/registry.rs`), and held to it by the test
`the_table_in_the_format_document_is_the_one_the_code_gives`: a level changed in the code and not here fails. It is the
studio's own answer when it is asked what a file is, in three levels only. The tiers and proofs of the tables below say
more, and are kept by hand.

<!-- registry:start (made by studio_formats::registry::table; do not edit by hand) -->
| Files | What the studio calls it | In the studio |
|---|---|---|
| `.sah` | Archive index (data.sah) | read, not written |
| `.saf` | Archive data (data.saf), read through its data.sah | read, not written |
| `.dds` | Texture (.dds) | read and written |
| `.tga` `.bmp` `.jpg` `.png` | Picture (.tga .bmp .jpg .png) | read and written |
| `.gif` | Picture or animation (.gif), its first frame shown | read, not written |
| `.ktx2` | Texture (.ktx2) | read, not written |
| `.wav` | Sound (.wav) | read and written |
| `.sdata` | Table (.SData) | read and written |
| `.mon` | Model list (.MON) | read and written |
| `.itm` | Weapon list (.ITM) | read and written |
| `.mlt` | Body-part list (.MLT) | read and written |
| `.alt` | Action list (.ALT) | read and written |
| `.svmap` | Server map (.svmap) | read and written |
| `.pc` | Cloak profile (.PC) | read and written |
| `.ctl` | Cloth texture list (.CTL) | read and written |
| `.dat` | Emblem list (.DAT under cloak\emblem); any other .DAT is kept as it is | read and written |
| `.mlx` | Costume set list (.MLX) | read and written |
| `.cur` | Windows cursor (.CUR) | read and written |
| `.3dc` | Character mesh or cloak cloth (.3DC) | read and written |
| `.3do` | Item mesh (.3DO) | read and written |
| `.smod` | Building mesh (.SMOD) | read, not written |
| `.vani` | Vertex animation (.VANI) | read, not written |
| `.dg` | Dungeon mesh (.DG) | read and written |
| `.ani` | Animation clip (.ANI) | read and written |
| `.eft` | Effect (.EFT) | read, not written |
| `.3de` | Effect mesh (.3DE) | read, not written |
| `.seff` | Emitter file (.SEFF) | read, not written |
| `.wld` | Map (.WLD) | read and written |
| `.zon` | Tactics zones (.ZON) | read and written |
| `.wtr` | Water (.WTR) | read and written |
| `.mani` | Moving-object motion (.MANI) | read, not written |
| `.env` | Environment (.ENV) | read and written |
| `.ini` | Settings file (.ini) | read and written |
| `.cfg` | Settings file (.cfg) | read and written |
| `.txt` | Text file (.txt) | read and written |
| `.xml` | XML file (.xml) | read and written |
| `.fx` | Shader text (.fx) | read and written |
| `.tol` `.bat` `.bin` `.db` `.dg_pv` | Tool leftover, kept as it is | kept as it is, never read |
| `.grp` `.psd` `.eps` `.zip` `.exe` | Not game data, kept as it is | kept as it is, never read |
<!-- registry:end -->

## What a test proves of each kind of file, by operation

Made from `crates/studio-formats/src/evidence.txt`, one line a proof; a test holds every line to the source (the test
is there, in that file, and runs when the line says) and holds this table to those lines. `fixture`: a test proves it
on a file the test makes, on every run. `real files`: a test proves it on a real client's files, and runs only where
its variable names them. `both`: one of each. `–`: no test was found; the studio may still do it. "Read again" is
almost always the studio reading what the studio wrote: it does not show another program, or the game, taking the
file. No cell here is the game's own answer; what the game must be seen to take is in `docs/GAME_CHECKS.md`. Each
proof, with the form of the file it is of and its test, is in `docs/FORMAT_EVIDENCE.md`.

<!-- evidence:start (made by studio_formats::evidence::matrix; do not edit by hand) -->
| Files | Read | Saved unchanged | Edited | Made new | Converted | Into a client | Out to a file | Read again | Refused when unsafe | Code page |
|---|---|---|---|---|---|---|---|---|---|---|
| `.sah` | fixture | fixture | – | fixture | – | – | – | fixture | fixture | – |
| `.saf` | – | – | fixture | fixture | – | fixture | fixture | fixture | fixture | fixture |
| `.dds` | – | real files | fixture | fixture | fixture | fixture | fixture | fixture | – | – |
| `.tga` `.bmp` `.jpg` `.png` | – | both | fixture | fixture | fixture | fixture | fixture | – | fixture | – |
| `.gif` | fixture | – | – | – | – | – | – | – | – | – |
| `.ktx2` | fixture | – | – | – | – | – | – | – | fixture | – |
| `.wav` | fixture | both | fixture | – | fixture | fixture | – | – | fixture | – |
| `.sdata` | fixture | both | both | fixture | both | fixture | fixture | – | fixture | – |
| `.mon` | fixture | both | fixture | – | both | fixture | – | fixture | fixture | – |
| `.itm` | fixture | both | fixture | – | both | fixture | – | fixture | fixture | – |
| `.mlt` | fixture | both | fixture | – | – | – | – | fixture | both | – |
| `.alt` | fixture | both | fixture | – | – | – | – | fixture | both | – |
| `.svmap` | – | fixture | fixture | fixture | – | fixture | – | – | – | – |
| `.pc` | fixture | both | real files | – | – | – | – | – | – | – |
| `.ctl` | fixture | both | both | – | – | – | – | – | – | – |
| `.dat` | fixture | both | both | – | – | – | – | – | – | – |
| `.mlx` | fixture | fixture | fixture | fixture | – | – | – | – | fixture | – |
| `.cur` | fixture | both | both | fixture | – | fixture | – | – | fixture | – |
| `.3dc` | fixture | both | – | – | fixture | – | fixture | fixture | fixture | – |
| `.3do` | fixture | both | fixture | – | fixture | fixture | fixture | fixture | fixture | – |
| `.smod` | fixture | fixture | fixture | – | – | – | – | – | fixture | – |
| `.vani` | fixture | fixture | fixture | – | – | – | – | – | fixture | – |
| `.dg` | fixture | both | fixture | – | – | fixture | – | – | fixture | – |
| `.ani` | fixture | fixture | – | – | fixture | – | – | – | fixture | – |
| `.eft` | fixture | fixture | fixture | – | fixture | – | – | – | fixture | – |
| `.3de` | fixture | – | – | – | – | – | – | – | – | – |
| `.seff` | fixture | – | – | – | fixture | – | – | – | – | – |
| `.wld` | fixture | fixture | fixture | fixture | fixture | fixture | fixture | fixture | fixture | – |
| `.zon` | fixture | – | fixture | – | – | – | – | – | – | – |
| `.wtr` | fixture | fixture | fixture | fixture | – | fixture | – | – | fixture | – |
| `.mani` | fixture | fixture | fixture | fixture | – | – | – | – | fixture | – |
| `.env` | fixture | – | fixture | – | – | fixture | – | fixture | – | – |
| `.ini` | – | fixture | fixture | – | – | – | – | – | fixture | fixture |
| `.cfg` | – | fixture | fixture | – | – | – | – | – | fixture | fixture |
| `.txt` | – | fixture | fixture | – | – | fixture | – | fixture | fixture | fixture |
| `.xml` | – | fixture | fixture | – | – | – | – | – | fixture | fixture |
| `.fx` | – | fixture | fixture | – | – | – | – | – | fixture | fixture |
| `.tol` `.bat` `.bin` `.db` `.dg_pv` | – | – | – | – | – | – | – | – | – | – |
| `.grp` `.psd` `.eps` `.zip` `.exe` | – | – | – | – | – | – | – | – | – | – |
| `.glb` | – | – | – | – | fixture | fixture | fixture | fixture | – | – |
| `.fbx` | – | – | fixture | – | fixture | fixture | fixture | fixture | fixture | – |
| `.obj` | – | – | – | – | fixture | fixture | – | – | – | – |
<!-- evidence:end -->

### The same by episode profile

A row is an episode profile and a kind of file; a cell counts only the tests that say which episode's form of the
file they are of (the eighth field of a line of `evidence.txt`). A test of no one episode, such as a picture's or an
archive's, is in the table above and not here. The profiles are the studio's built-in ones (`docs/EPISODE_PROFILES.md`),
Episode 4.5, and a profile of your own. Episode 4.5 has no reader of its own and no built-in profile: its row is empty
on purpose, and a proof of Episode 4 or of Episode 5 is not counted for it. Episode 4 stays a profile of its own. A
custom client is proven only as far as its profile is checked against its tables; its files are read and written as
the episode forms they are in. None of this is the game taking a file (`docs/GAME_CHECKS.md`).

<!-- profiles:start (made by studio_formats::evidence::by_profile; do not edit by hand) -->
| Profile | Files | Read | Saved unchanged | Edited | Made new | Converted | Into a client | Out to a file | Read again | Refused when unsafe | Code page |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Episode 4 | `.sdata` | fixture | both | both | fixture | real files | – | – | – | – | – |
| Episode 4 | `.mon` | – | real files | – | – | real files | – | – | – | – | – |
| Episode 4 | `.mlt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 4 | `.alt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 4 | `.pc` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 4 | `.ctl` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 4 | `.dat` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 4 | `.cur` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 4 | `.smod` | fixture | – | – | – | – | – | – | – | – | – |
| Episode 4.5 | no proof | – | – | – | – | – | – | – | – | – | – |
| Episode 5 | `.dds` | – | real files | – | – | – | – | – | – | – | – |
| Episode 5 | `.sdata` | fixture | both | both | fixture | real files | fixture | – | – | – | – |
| Episode 5 | `.mon` | – | real files | – | – | real files | – | – | – | – | – |
| Episode 5 | `.mlt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 5 | `.alt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 5 | `.pc` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 5 | `.ctl` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 5 | `.dat` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 5 | `.cur` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 5 | `.smod` | fixture | – | – | – | – | – | – | – | – | – |
| Episode 6 | `.sdata` | fixture | both | – | – | both | – | – | – | – | – |
| Episode 6 | `.mon` | – | real files | – | – | real files | – | – | – | – | – |
| Episode 6 | `.itm` | – | both | – | – | both | – | – | – | – | – |
| Episode 6 | `.mlt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 6 | `.alt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 6 | `.pc` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 6 | `.ctl` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 6 | `.dat` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 6 | `.cur` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 6 | `.smod` | fixture | – | – | – | – | – | – | – | – | – |
| Episode 8 | `.sah` | fixture | – | – | – | – | – | – | – | – | – |
| Episode 8 | `.sdata` | fixture | both | both | fixture | fixture | fixture | – | – | fixture | – |
| Episode 8 | `.mon` | – | real files | – | – | real files | – | – | – | – | – |
| Episode 8 | `.itm` | – | both | – | – | both | – | – | – | – | – |
| Episode 8 | `.mlt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 8 | `.alt` | – | real files | – | – | – | – | – | – | real files | – |
| Episode 8 | `.pc` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 8 | `.ctl` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 8 | `.dat` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 8 | `.cur` | – | real files | real files | – | – | – | – | – | – | – |
| Episode 8 | `.smod` | fixture | – | – | – | – | – | – | – | – | – |
| A profile of your own | `.sdata` | fixture | – | – | – | – | – | – | – | – | – |
<!-- profiles:end -->

### The same by how a text is held

A row is a code page, UTF-16, or Episode 8's several languages of one table, and a kind of file. A text file is saved
in the encoding it was read in; other code pages than the two here are read and written by the same code and have no
test of their own. "Kept in step" means a row added to or removed from a table is added to or removed from every
language's text file.

<!-- texts:start (made by studio_formats::evidence::by_text; do not edit by hand) -->
| Text | Files | Read | Saved unchanged | Edited | Made new | Converted | Into a client | Out to a file | Read again | Refused when unsafe | Code page |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Code page 949 | `.ini` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 949 | `.cfg` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 949 | `.txt` | – | – | fixture | – | – | fixture | – | fixture | – | fixture |
| Code page 949 | `.xml` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 949 | `.fx` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 1252 | `.ini` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 1252 | `.cfg` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 1252 | `.txt` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 1252 | `.xml` | – | – | – | – | – | – | – | – | – | fixture |
| Code page 1252 | `.fx` | – | – | – | – | – | – | – | – | – | fixture |
| UTF-16 | `.ini` | – | fixture | – | – | – | – | – | – | – | fixture |
| UTF-16 | `.cfg` | – | fixture | – | – | – | – | – | – | – | fixture |
| UTF-16 | `.txt` | – | fixture | – | – | – | – | – | – | – | fixture |
| UTF-16 | `.xml` | – | fixture | – | – | – | – | – | – | – | fixture |
| UTF-16 | `.fx` | – | fixture | – | – | – | – | – | – | – | fixture |
| Episode 8's other languages kept in step | `.sdata` | – | – | – | – | fixture | – | – | – | – | – |
<!-- texts:end -->

## Archives and patches

| Format | Tier | Proof | Notes | Where |
|---|---|---|---|---|
| `data.sah` + `data.saf`, plain | T1 | S, R, RT | append save, fresh pair write (= defrag/compact), split `data.saf.NNN`; `u64` offsets, `u32` sizes; 4 GiB rule per episode | `studio-sah/src/sah/*` (`tests.rs:115`) |
| `data.sah`, encrypted (recipes) | T1 for a proven recipe + key | S, RT | JSON `sah-recipe` v1 (schema `docs/sah-recipe.schema.json`), key profiles, step inspector, user-importable; EP8 game-keyed index opens read-only | `studio-sah/src/sah/encryption/*`, `docs/SAH_RECIPES.md` |
| Extracted client folder | T1 | S | all-or-nothing writes, old versions kept, folder lock | `studio-sah/src/archive/folder*.rs` |
| `update.sah` / `update.saf` | T1 inside a patch | S | written by `studio-patch` | `studio-patch/src/patch` |
| `psNNNN.patch` (ZIP) | T2 | S | reads Stored and Deflate, writes Stored only; no deletions; ZIP64 refused | `studio-patch/src/patch/mod.rs` |
| `UpdateVersion.ini` | T5 | — | not implemented | — |
| `data.spk` v3 | T3 for reading; the changed copy is experimental (no copy has run in the game) | S (synthetic `data.spk` files in a real one's layout, made with the built-in and with made-up keys: open with the first set that fits, other keys refused; a changed copy reads back, keeps every other byte, and is refused when it would be a guess), R (`#[ignore]`, `STUDIO_SPK`, optional `STUDIO_SPK_KEY`: every file reads; the layout facts below hold; a changed copy reads back file for file) | AES-GCM + zstd, hashed names; opens with the official client's built-in keys, or a private server's key file set under Keys (80 bytes, hex or raw; tried first). Never written in place: "Save a changed copy" writes a new file | `studio-sah/src/archive/spk.rs`, `spk/write.rs` |
| `data.spk`, other versions | T5 | — | refused | — |

**What a real `data.spk` holds (read on 2026-12-21: 51,975 records, 7,267 pieces, 3.6 GB; test
`a_real_spk_is_laid_out_as_a_copy_writes_it`).** Beside what the reader uses:

- Header: bytes 100 to 108 are the piece table's place, 112 to 128 are zero. Bytes 84 to 100 are **not explained**
  (see below).
- Record (96 bytes): bytes 24 to 32 repeat the packed size; 80 to 96 are zero. A whole file has first piece
  `0xFFFFFFFF` and no pieces; a file in pieces has no nonce and no tag of its own. Records are in the order of
  their name hashes.
- Piece (32 bytes): place, size, the size again, tag.
- A file is kept whole when it packs to the piece size (262,144 bytes) or less, and in pieces above it: every piece
  but the last is full. The files lie one after another from byte 128 to the piece table, with nothing between.
- The file ends with 64 bytes after the index: a magic (`21 8E A5 47`), the version, eight zero bytes,
  HMAC-SHA256(header key, every byte before these 64), sixteen zero bytes.
- The packer is zstd: level 3 for a file, level 19 for the index. The studio's zstd gives the packed bytes back
  byte for byte (1,258 of 1,258 whole files sampled, 67 of 67 files in pieces, and the index).

**Not known, and what was tried.** (1) The header's bytes 84 to 100. Not a digest the studio can make: SHA-256,
SHA-512, HMAC-SHA256 and HMAC-SHA512 under each of the four keys, and AES-GCM tags, over the header's parts in
every order, the piece table, the index (sealed, packed, plain), the records' hashes, nonces and tags, the whole
file and every file's bytes: about 37,000 digests, none fits. (2) How the game finds the nonce of a piece: it is
not stored (the studio finds it back from the piece's tag, which only works for reading). Not a digest of the
header's 16 bytes, the file's name hash, the piece's number in the file or in the table, its place or its size,
under any of the keys: about 86,000 tried, none fits.

**Ruling (2026-12-21, replaces the one that kept `data.spk` read only).** A `data.spk` is never written in place.
"Save a changed copy" writes a new file that keeps the source's sealed bytes where they lie (so every record of a
file left alone, the piece table and the header's unexplained bytes are the source's own), appends each changed or
new file as a whole file packed as the packer packs it, and writes the index, the header's places and MAC and the
trailer again. It never makes pieces, because of (2): a changed file that packs above the piece size is kept
whole, only when the user agrees, and that is the part no real file shows. Refused, with nothing written: a source
whose own MAC does not fit its bytes, one not laid out as above, a copy onto its source. A copy is read back before
it gets its name (its MAC from the disk, its index, every changed file). **Not verified:** that the game accepts a
copy: no program that consumes one is run here. Until a copy has run in the client it belongs to, the app says so
on the dialog and in the result.

## `.SData` tables (classic)

The SData envelope (40-byte signature, CRC32, SEED body) is T1 (`studio-base/src/sdata/envelope.rs`). The cap is
16 MiB per file, and it is the game's (see "Size limits" at the end). Trailing bytes are re-appended on write.

| Table | Tier | Proof | Variants recognised | Where |
|---|---|---|---|---|
| Item | T1 | S, R, RT | 81 B (EP4/5), 134 B (EP6.4/EP8 legacy), 132 B (shStudio form); EP4/5 ↔ 134 conversion | `studio-document/src/sdata/item.rs`, `studio-tables/src/sdata/episode*` |
| Monster | T1 | S, R, RT | 31 B tail, 36 B with EP8 colour; server slots (`hp`, `ai`, `attacktype1-3`, `attackplus3`, `questitem`) kept in the tail | `studio-tables/.../monster.rs` |
| Skill / NpcSkill | T1 | S, R, RT | 15 levels × 138 B (EP6/8); 3 or 9 levels × 116 B (EP4/EP5); 4,096 skill cap | `skill.rs`, `skill_old.rs` |
| Skill4 / Skill5 | T1 (old-form reader) | R | named in `Kind::of_file` | `skill_old/real_tests.rs` |
| Skill6 | U | — | no evidence of a separate `Skill6.SData` file was found; EP6 uses the 15-level form | — |
| Cash | T1 | S | 16 B numbers + 24 × 5 B items + 3 texts | `cash.rs` |
| SetItem | T1 | S | 13 members + 13 bonuses | `set_item.rs` |
| KillStatus | T1 | S | 25 B records | `kill_status.rs` |
| DualLayerClothes | T1 | S | 14 B records | `plain_tables.rs` |
| GuildHouse | T1 (fields from a public library, not the game's reader) | S, R (the same bytes back: `episode_small/real_tests.rs`, `legacy_layout/real_tests.rs`) | 648 B: 3 numbers, 36 × 15 B service levels, 24 NPC ids, as the public Parsec library reads it; a shorter file is kept as its bytes, a tail after 648 is kept | `plain_tables.rs` |
| NpcQuest | T1 | S, R | EP5/6 six-result, EP4/5 three-result (165 B quests), EP8 pair with `NpcQuestTrans`. The client of 2026 reads the pair from `data/NPC` (0x14011B0C6) and fails the load when a list's count differs between the two files (0x1400C9F40); the `BinarySData` copy whose text files are three rows short is not read by it | `npc_quest_old.rs`, `episode_quest` |
| PriestTalk | T1 | S | the studio's own layout (no client reads it) | `priest_talk.rs` |
| monsterEx | T1 | S | 168 or 173 B records, never encrypted; ANSI CSV + `monster.sql` (SQL Server) | `monster_ex/*` |
| Other EP1–EP6 tables | none found | R (2026-12-22: every `.SData` of an Episode 4, 5, 6 and 8 client was opened in the app: each is one of the tables above) | a file by another name that is no Episode 8 table of named columns is refused with the names the studio knows and with what its bytes read as (`sdata/unknown.rs`: size, envelope, a count and equal records); no layout can be given to it yet | `sdata/file.rs:65` |
| Regional struct variants (e.g. Chinese Monster) | T5 | — | only the 31/36 trial parse exists; a different length is refused | — |

## EP8 tables

| Table | Tier | Proof | Notes |
|---|---|---|---|
| `DBItemData` + `DBItemText_<lang>` | T1 | S, R | 8-byte cells, columns by name; only changed cells touched (`ep8.rs`, `ep8_columns/tests.rs:154`) |
| `DBMonsterData` + Text | T1 | S, R | `episode_monster/db_tests.rs` |
| `DBSkillData` + Text, `DBNpcSkillData` + Text | T1 | S, R | `episode_skill/db_tests.rs` |
| `DBSetItemData` + Text, `DBItemSellData` + Text | T1 | S | `episode_small/tests.rs:537` |
| `DBDualLayerClothesData`, `DBTransformModelData`, `DBTransformWeaponModelData`, `DBSigilData`, `DBSigilEffectData`, `DBWeaponSkinData` | T1 | S, R | no text pair in the code today. The brief lists `DBSigilText`, `DBSigilEffectText` and `DBWeaponSkinText`: existence unverified (U) |
| Auto-discovered unknown `DB*.SData` | T1 | S (`sdata/ep8_own_tests.rs`: unchanged byte for byte, plain and in Episode 8's envelope, whose own reader takes the saved file; one cell changes 8 bytes; rows added and removed; 600 columns. `legacy/tables_own_columns_tests.rs`, `table_files/own_columns_tests.rs`: in a client with Undo, and on the disk) | a file no table goes by that names its own columns opens by them (`sdata/ep8_own.rs`, `Ep8Format::of_bytes`), each cell a whole 8-byte number. Nothing is known of what a column means or how the game keys the rows, so only "a whole number" is checked and the table says so. Not opened by columns, and refused with the reason: a `ProductCode` text column, a column named twice in any case, the older tables' envelope (its size and checksum are at other places than a save writes), more bytes after the rows than padding. No sample client has such a file, so none was tried on real data; no other episode's format, no 3D, no links to other tables |
| EP8 `BinarySData` encryption | T1 for `DB*` (`open_db` envelope, CRC at 44, padded length at 48) | S | newer-client CRC mismatches are tolerated when the counts end in the padding |

## Visual editors, table by table

What a double-click on a row opens. "Form" is the record editor with each value under its name and its choices; a
named editor is a view built for that table on top of the form. Every value stays reachable in the grid.

`tests/ui/formCoverage.test.ts` holds the forms to the layout (`tables/legacy_layout.rs`): each form is of a row type the
layout has and names only fields that row has; every field of a row has a place, in its form or under its own name
after it ("Other values"); and it lists the one row type without a form (the row of a table opened by its own columns;
the nine short inner lists have small forms since M7.3) and the fields no form
names (ten types, 28 fields), so a new table, field or form changes those lists on purpose. A field gets a name in a
form only from the game's own code. Named that way from the client of 2026: a monster's four colour columns
(`0x14004F2D0` reads them, `0x1401AC060` dyes a monster whose `colortype` is not 0 with them) and a skill's `effect`
and `sound` columns (`0x140050FE0`; the effect is looked up at `0x1401FD830`, no reader of the sound was found, and the
form says so). Read and left unnamed, with the reason in the test: an item's `record_a8` (the tooltip's critical
damage percent, `0x14013D5C0`, which no item file holds: the game takes it from `ItemAddOptionData.xml`) and
`cast_time` (Episode 8's `casttime`, no reader found); a monster's `dyeing_size` (`FunctionalPetSize.xml`,
`0x1400E3590`) and `classification`, which no monster file holds. Not read yet: the fields of `NpcQuest.SData`'s
NPCs, quests and quest results.

| Table | Editor | What is not there |
|---|---|---|
| Item | item form by kind, game tooltip, worn preview, compare | |
| Monster, monsterEx | form, model with clips, the server's values and drops | |
| Skill, NpcSkill | form, all levels beside each other | |
| NpcQuest (NPCs, merchants, quests) | form, portrait, merchant's goods from the item list, quest form with the quest's flow: its stages, each text where the game shows it, each reward beside the others, and the links that do not meet (`questFlow.ts`, `session/quest_flow.rs`) | a text's colour codes are marked, not drawn in the game's colours (which colour each number is was not read from the game); an NPC's greeting is not part of a flow |
| Cash | storefront card, items with counts from the item list, code and goods id checked against the other products (`Storefront.tsx`, `cashProduct.ts`) | discount and duration: the file has neither. The server's collation is not read: a code that differs only in capitals is always said |
| SetItem | set builder: pieces with icons from the item list, a bonus for each count of pieces, a server's numbers in boxes (`SetBuilder.tsx`, `setItem.ts`) | which stat each of a server's numbers is, and whether a server adds the places up: no code was read for either, so no number is named. Place n as "n pieces worn" is from the sets' own texts, not from the game's code |
| KillStatus | ladder of the levels over the table of all values, the other faction beside it (`BlessingLadder.tsx`, `killStatus.ts`) | |
| DualLayerClothes | form: the six parts by their names, drawn together on any character, draft and all (`legacy/looks.rs` `wanted`); a part row past the end of that character's list is said; of two rows with one costume number the row the game takes is drawn (the first in the older file, the last in Episode 8's table: the client of 2026, 0x140057560; the file check and the clone go by the same row). Episode 8's fifth column is said, not drawn: its game keeps the character's own face (0x140074700) | a costume has no name here: it is named after its item only in the item table |
| TransformModel | form: the six parts by their names, drawn together on any character, draft and all (`legacy/looks.rs` `wanted`, `ItemLook::Transform`). Read in the client of 2026: 0x140074CC0 (each 0 is no part), 0x1400750E0 (every list is the transformed character's own: race, sex, build) | what the game leaves on the character where Upper or Feet is 0 is said, not drawn; for a race other than Human the game takes the head's row from the helmet list while the character wears a helmet and shows helmets (its VIDEO/HELMET setting, 0x14017E800) or wears a costume, and from the hair list otherwise: the helmet list is the one drawn, and the preview says so |
| Sigil, SigilEffect (Episode 8) | form by the client's own loader's rules; a sigil effect by its kind (`forms8.ts`) | a sigil has no model: the game shows only its icon |
| WeaponSkin (Episode 8) | form by the client's own loader's rules; the row's model drawn in 3D for either faction, draft and all (`legacy/looks.rs` `skin_row`, `Wanted::Sided`), by the rules a skin item's row is read with (`skinned`); a skin item's form draws it too and picks the model | drawn alone, not in a character's hand; a faction whose model is 0 keeps the weapon's own, which the row cannot show; F6 opens the Alliance of Light's model only, and says so of a row whose Alliance model is 0 |
| TransformWeaponModel (Episode 8) | form by the client's own loader's rules; the row's model drawn in 3D for either faction, draft and all (`legacy/looks.rs` `transform_weapon`, `Wanted::Sided`). Read in the client of 2026: the row is found by the weapon's base type (0x140074E50), and the weapon is built again from its own type's list with the row's number (0x14014D2E0) | drawn alone, not in a transformed character's hand; F6 opens the Alliance of Light's model, the switch is on the record page; a type other than 1 to 15, 19 and 34 is refused in words, since the game never asks for it |
| PriestTalk | form: both factions' texts | no reader of the file is known; the names are the studio's |
| GuildHouse | form for each of its three lists: prices, the 36 service levels, the 24 NPCs (`guildHouse.ts`) | the names are the public Parsec library's; the game's own reader (ps0032 0x57A500) was not read for them, so what a rate does is not said. Only merchants (type 1) and gate keepers (type 2) are named, from the server's GuildHouse.ini |

## Text and strings

| Format | Tier | Proof | Notes |
|---|---|---|---|
| `.ini .txt .cfg .xml .fx .lua` | T1 or read-only | S | BOM detection (UTF-8, UTF-16LE), codepage via `encoding_rs`; the file turns read-only if its text cannot round-trip (`studio-worldfiles/src/config`) |
| `data\ExcelXml\*.xml` (Excel 2003 XML workbooks) | T1 as text, with a table view | S (`tests/ui/workbook.test.ts`) | Read as the game's reader takes it (the client of 2026: `0x140107F70` opens the file and takes sheet 1, `0x140107E80` takes a sheet by its place and its `ss:ExpandedColumnCount` / `ss:ExpandedRowCount`, `0x1401076C0` wants the workbook's `xmlns:x`, reads that many `Row`s in order, moves a `Cell` right by its `ss:Index` and takes the text of its child named `Data`, then names the columns from row 2 with spaces dropped and small letters, ending at the first empty one; `0x140106AC0` gives a number by row and column name). The text is the file: the view changes it by splices and re-reads the result before giving it back, refusing when anything but what was asked came out different (`features/legacy/workbook.ts`). Refused, to be changed as text: rows 1 and 2, a cell with formatted text (`ss:Data`), a new cell beside `ss:MergeAcross` or under `ss:MergeDown`, rows added or removed where a sheet has `ss:MergeDown` or a formula with cell references. Not read from the code: how the game's XML parser trims white space inside `Data`. Not table documents: no search across tables, dependencies or CSV; a paste goes into rows that exist. T5: an `.xml` with another root (`MonsterDropRate.xml`) is text only |
| `sysmsg` / `sysmsg-uni.txt` | T1 as a text file | S | no dedicated editor (T5 for one) |
| Table codepages | T1 for 1252/1250/1251/1253/1254/874/1258/949/932/936/950 | S | exact round-trip or refusal with a `#hex` hint. T5: 1256, UTF-16LE tables |
| `.json .sql .dat` (other) | T3/T1 via raw file | S | raw files capped at 32 MiB |

## 3D, lookups, animation, VFX

| Format | Tier | Proof | Notes | Where |
|---|---|---|---|---|
| `.3DC` (character mesh, cloak cloth) | T1 | S, R, RT | 333/444 vertex layouts, convert and scale; a character mesh is edited as a document like an item mesh (points, edges, faces, UVs, up to three bones a point; `docs/M7_CAPABILITIES.md`), a cloak's cloth is not | `studio-art/src/legacy/mesh*.rs`, `convert.rs` |
| `.3DO` (item mesh) | T1 | S, R, RT | edited in the studio as one document for every view of the file (points, edges and faces moved, turned, scaled, extruded, cut, welded, flipped, deleted; UVs; its picture painted; undo, preview, change list, new file, source project; steps kept through a stop) | `mesh_write.rs`, `reshape.rs`, `src-tauri/src/legacy/mesh_doc.rs` |
| `.SMOD` | T3 in the studio; the crate's writer is T1 by its tests | S | EP8 vs older collision rule. A writer is tested in the crate (unchanged gives the same bytes; the sphere and each box change their own bytes alone); no command of the application was found to reach it (a search, not a proof) | `smod.rs`, `smod_write_tests.rs` |
| `.VANI` | T3 in the studio; the crate's writer is T1 by its tests | S | one frame shown. A writer is tested in the crate (unchanged gives the same bytes; the frame time changes its four bytes alone); no command of the application was found to reach it (a search, not a proof) | `vani.rs`, `vani_write_tests.rs` |
| `.ANI` | T1 | S, R, RT | unsigned and `ANI_V2`; `ANI_V8` refused in words. Edited as a document: trimmed, retimed, one bone keyed at one frame; an unsigned clip keeps its keys two frames apart or more, and what that costs is said | `ani.rs`, `ani_write.rs` |
| ANI6 / `ANIMATIONS=1` | T3 (path rule) | S | folder routing only; separate byte format U | `uses.rs:250-274` |
| `.MAni` | T3 in the studio; the crate's writer is T1 by its tests | S | read with the world extras. A writer is tested in the crate (unchanged gives the same bytes; each field alone; a file made from a motion) | `world_extras.rs`, `mani_write_tests.rs` |
| `.EFT` (EFT, EF2, EF3) | T1 | S, R, RT | NaN and -0 bits kept; convert between forms | `effect/eft.rs`, `effect_write.rs` |
| `.3DE` | T3 | S | preview geometry | `effect/three_de.rs` |
| `.SEFF` | T3 (+ format-word respell) | S | | `effect/seff.rs`, `respell.rs:167` |
| `.MLX` (MLX1, MLX2) | T1 | S | layout measured from files | `mlx.rs` |
| `.ITM`, `.MON`, `.MLT`, `.ALT` | T2 (registry: editable) | S for each: opened, saved unchanged byte for byte, one row edited with only its own bytes changed, read again, and a value the client would not read refused; S for `.ITM` and `.MON` converted between their forms and saved from a client. R (the four sample clients) for the conversions and for every `.MLT` and `.ALT` saved unchanged: those tests need all four samples, and on 2026-12-22 the Episode 8 sample had no `data.saf`, so they were not run that day | row files in `studio-tables` (`raw_file.rs`, `mon_file.rs`). No test edits a row of a real file of these kinds; no game check yet (see `docs/GAME_CHECKS.md`) | `raw_file/list_edit_tests.rs`, `raw_file/format_tests.rs`, `raw_file/format_real_tests.rs`, `raw_switch_tests.rs` |
| `.CTL`, cloak emblem `.DAT`, `.PC`, `.CUR` | T2 (registry: editable) | S, R | each opens and saves unchanged on a made file and on the four clients' own; a name, an emblem count, a hotspot and a pixel change their own bytes alone; a thousand damaged files of each never panic | `legacy_lists/tests.rs`, `legacy_lists/real_tests.rs`, `cursor/tests.rs` |
| GLB / glTF 2.0 export | T2 | S, R, RT | meshes (Z-mirrored), embedded PNG, skeleton, skins, clips at 30 fps; re-decodes its output | `model/glb/write.rs` |
| GLB import → 3DC/3DO/DDS/ANI | T2 | S | meshes, skeleton, weights, clips; external `uri` refused; caps on joints (256), vertices, keys | `model/glb/*`, `to_original.rs` |
| `.gltf` (JSON + external buffers) | T5 | — | external URIs refused by design | |
| OBJ/MTL import | T3 | S | v/vt/vn/f, g/o, usemtl, Kd, map_Kd | `model/obj.rs` |
| OBJ/MTL export | T5 | — | | |
| FBX | T5 | — | see ARCHITECTURE ADR-07 | |

## Media and audio

| Format | Tier | Proof | Notes |
|---|---|---|---|
| DDS DXT1/3/5 + uncompressed | T1 (header kept byte for byte; pixels re-encoded on replace, PSNR ≥ 38 dB) | S, R | mip count kept, client box filter. No BC2 encoder |
| DDS BC4/5/7 | T3 in client files | S | shown; not written |
| BC6H | T5 | — | |
| `_M.dds` dye masks | T3 as DDS | S | no dye-tint preview |
| TGA (types 2, 10), BMP (24/32), PNG, JPG | T1 for headers and trailing bytes; pixels on replace | S | |
| KTX2 | T3 (read to look at; Save as… another kind) | S (`texture/ktx2_file_tests.rs`, files built by the Khronos layout) | one flat picture in RGBA8, BGRA8, BC1-5 or BC7, not supercompressed; Basis, Zstandard, cube maps, arrays and BC6H are refused by name. Never written. No old client holds one |
| GIF | T3 (first frame; its frames and colours counted) | S | never written: writing the one frame read would drop the rest of an animation (`legacy_write::writable`) |
| CUR | T1 | S | |
| WAV PCM 8/16 | T1 (chunks kept: JUNK/bext/LIST/cue) | S, R (trim and level: 4,526 sounds of the four samples, `sound/shape_tests.rs`) | cut and levelled by a recipe; `cue ` and `smpl` kept as they are (the game's reader skips them, `sound/wave.rs`) |
| WAV PCM 24/32, MS-ADPCM, IMA ADPCM | T3 (decode; replace converts to PCM) | S | |
| Icon sheets (`interface\icon\*.dds`, `.tga`) | T2: one icon replaced in its sheet, or saved as a PNG | S, R (every sheet of the four samples took an icon: 0 refused, 0 pixels changed outside it, `texture/region_tests.rs`); one sheet saved into a copy of an Episode 4 client and read back | DXT1/3/5: only the 4x4 blocks under the icon are packed again, in every stored level, the file's length kept. Uncompressed DDS: only the icon's pixels. TGA, BMP, PNG: written whole, refused when a pixel outside the icon would read differently. JPG and cursors refused. Not tried in a running game |

**How many icons a sheet holds (ruling, 2026-12-21).** The client's icon code names every sheet as 16 rows of icons
(`studio-tables`, `tables/icons.rs`). That holds for the sheets 512 pixels high. The sample clients also hold others:
Episode 4's numbered sheets are 128x256 with 32-pixel icons 4 across and 8 down (its 255 one-handed swords all use
icons 1 to 32), and a few sheets of every episode are 128x128. In every sheet looked at an icon is as high as it is
wide, so the studio counts a sheet's rows from the sheet (`Rect::icon` in `texture/region.rs`, `sheetRows` in the
page) and no longer shows or writes half icons for the shorter ones; an icon number past the sheet's last one shows as
"no icon there". No Episode 4 client code was read for this. Known and not changed: Episode 8's `22.dds` and `40.dds`
are 256 pixels wide with 32-pixel icons 8 across, while the grid names 4 across for those item types, so their icons
still draw from 64-pixel cells; which icon numbers its client maps there is not known here.

## Server cross-references (read-only by brief)

| Format | Tier | Notes |
|---|---|---|
| `.svmap` | T1 in code (`studio-tables/src/world/svmap.rs`, runtime-checked) | **Writing belongs to the fenced world editor.** The Public Edition uses it read-only (spawn backlinks) |
| `map.ini` | T5 | only mentioned in messages |
| `Obelisk.ini` | T5 | not parsed |
| Server `Data` folder (2011 layout) | T2 | linked to a client; saves refused while `live_game_pc` is on |
| Server CSVs (`Items.csv`, `ProductList.csv`, …) | T2 (I) | `server_tables.rs` with a `ps_gamedefs` migration |

### The server's numbers in a client's files

A monster's and a skill's record carry numbers the old server takes from its own database. What a value is to each
file, in the words the editor uses:

- **The server's own (authoritative):** the old server loads its monsters and skills from its database, never from a
  client's file. A change in a client's file changes nothing on a server.
- **A copy (mirrored):** the client's record holds the same number at its full width.
- **Low byte:** the client's record holds one byte of a number the server keeps in two. Beside a database the editor
  says so where the two differ and their low bytes agree, and never offers to type the wider number into the file.
- **Whole in Episode 8's list:** `DBMonsterData.SData` keeps the number whole in its own cell; the 31-byte record
  made from it still holds one byte.
- **Not there (absent):** a table in a layout without these fields does not keep them: a row made new has 0 in each,
  and the save says so (the first five by name, the rest counted). A server's other values (experience, money, drops, resistances) are in no old
  client's file: the editor shows them from a database or a `monsterEx.SData`.
- **Not known:** what the game does with its copy. Only a monster's HP has a known reader (the Episode 4 client
  draws it); for the others nothing here proves a use, and the editor says that.

| Value (Episode 8's column) | Old record: byte, width | Server's file (`monsterEx`) width | What the client's is |
|---|---|---|---|
| Monster `ai` | 4, 1 | 1 | copy; whole in Episode 8's list (official files reach 288) |
| Monster `hp` | 5, 4 | 4 | copy |
| Monster `attacktype1` to `3` | 22, 24, 26; 1 each | 2 | low byte; whole in Episode 8's list |
| Monster `attackplus3` | 28, 1 | 2 | low byte; whole in Episode 8's list |
| Monster `questitem` (the server's `QuestItemID`) | 29, 2 | 2 | copy |
| Skill `damagetype`, `timedamagetype` | 68, 75; 1 each | read from the database's column | copy |
| Skill `damage1` to `3`, `timedamage1` to `3`, `adddamage1` to `3` (the server's `DamageHP`, `SP`, `MP` and so on) | 69 to 74, 76 to 81, 82 to 87; 2 each | read from the database's column | copy |
| Skill `heal1` to `3`, `timeheal1` to `3` | 118 to 129, 2 each | read from the database's column | copy |
| Skill `defencetype`, `defencevalue`, `limithp` | 130, 131, 132; 1 each | read from the database's column | copy |

One test holds these lists together (`sdata/tests/server_numbers.rs`
`every_list_says_the_same_of_each_server_number`): the old record's places (`monster.rs` and `skill.rs`
`SERVER_SLOTS`), Episode 8's record and its wider cells (`ep8_tables.rs`), the columns a save says a table lacks, the
server file's widths (`monster_ex.rs`) and the pairing with a database (`server_link/old.rs`). The names in the editor
are in `record/clientCopies.ts`.

## Databases

| Engine | Tier | Notes |
|---|---|---|
| SQL Server (tiberius) | T2 for the `PS_GameDefs` shape | read-only default, parameterised, one-transaction saves with read-back, dry-run token, full/delta dump |
| PostgreSQL | T2 for the same shape | `default_transaction_read_only` verified on connect |
| SQLite | T2 for the same shape | `SQLITE_OPEN_READ_ONLY` + `query_only`; full-copy export to a SQLite file |
| Custom schema mapping | T5 | |
| `PS_GameData` / `PS_UserData` / `PS_Billing` | refused (the catalog check requires game-defs tables) | no explicit player-data unlock (by design today) |

## Size limits: the game's and the studio's

A limit of the game is kept on everything written for it: a file past it is one the client would not read. A limit
of the studio is only how much it holds in memory at once, and its refusal says so. Each is tested just below, at
and above its boundary where a test is named.

| Limit | Whose | Where | Boundary test |
|---|---|---|---|
| Legacy `.SData` file: 16 MiB (`MAX_FILE`); the longest body sealed is 80 bytes less (`MAX_BODY`) | the game's: `DecodeLegacySData` refuses a larger file, plain or sealed | `studio-base/src/sdata/envelope.rs:14` | `the_games_16_mib_is_kept_at_its_boundary_on_reading_and_on_sealing` |
| Episode 8's own envelope (`DBItemData`, `DBMonsterData`, `DBSkillData`, `DBNpcSkillData`) and its tables read raw | none of the game's: `DecodeEnvelope` has no bound (the sample `DBItemData` is 16,227,760 bytes); the header's length is a u32, so 4 GiB | `envelope.rs` `open_db`, `sdata/file.rs` `sealed_as` | `an_episode_8_table_over_16_mib_opens_by_its_own_envelope` |
| Import of an `.SData` into a client | legacy names: the game's 16 MiB; Episode 8's own and raw names: the studio's 2 GiB held at once | `src-tauri/src/legacy/import.rs:59`, `:316` | `mb_the_size_bound_follows_the_episode_s_reader` |
| The SData tool (encrypt, decrypt): 256 MiB | the studio's: file, other form and the re-sealed copy are in memory together; a legacy file is still refused past the game's 16 MiB by its envelope. Until 2026-12-21 this was 32 MiB with the words "no SData is larger", which Episode 8's tables can be | `src-tauri/src/legacy/sdata_tool.rs:22` | `an_episode_8_table_is_limited_by_the_studios_memory_limit_alone`, `the_legacy_envelopes_16_mib_is_the_games_and_is_kept_at_its_boundary` |
| Character lists (`.ITM .MLT .ALT`): 32 MiB | the studio's: the lists are kilobytes; every count is checked against the bytes left | `studio-tables/src/tables/raw_file.rs:18` | `a_character_file_is_refused_for_its_size_only_past_the_studios_32_mib` |
| A file a command reads whole from disk, and a table import file: 64 MiB | the studio's | `src-tauri/src/file_io.rs:12`, `commands/tables.rs:2071` | none at the boundary |
| Text and hex view of a file in a client, and naming a file by reading it whole: 16 MiB | the studio's | `src-tauri/src/legacy/text.rs:35`, `legacy/exact.rs:30` | `exact_tests.rs` (above only) |
| `data.sah` index: 32 MiB, 100,000 files on a rebuild | the game's, as `sah/build.rs:229` records it | `studio-sah/src/sah/read.rs:16`, `sah/build.rs:26` | not re-checked here |
| `.ANI` and mesh files: 32 MiB | not established: the code says "Character asset exceeds 32 MiB" without naming a reader | `studio-art/src/legacy/ani.rs:22`, `legacy/mesh.rs:11` | not re-checked here |

Not built: a table is still read and parsed whole. There is no streaming or chunked parse, no on-disk index and no
cancel of a table read, so a table past the studio's limits is refused, not paged. For the legacy tables the game's
own 16 MiB makes that moot; for Episode 8's tables the largest sample is 16 MiB against a limit of 2 GiB.
