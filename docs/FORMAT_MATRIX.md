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

## Archives and patches

| Format | Tier | Proof | Notes | Where |
|---|---|---|---|---|
| `data.sah` + `data.saf`, plain | T1 | S, R, RT | append save, fresh pair write (= defrag/compact), split `data.saf.NNN`; `u64` offsets, `u32` sizes; 4 GiB rule per episode | `studio-sah/src/sah/*` (`tests.rs:115`) |
| `data.sah`, encrypted (recipes) | T1 for a proven recipe + key | S, RT | JSON `sah-recipe` v1 (schema `docs/sah-recipe.schema.json`), key profiles, step inspector, user-importable; EP8 game-keyed index opens read-only | `studio-sah/src/sah/encryption/*`, `docs/SAH_RECIPES.md` |
| Extracted client folder | T1 | S | all-or-nothing writes, old versions kept, folder lock | `studio-sah/src/archive/folder*.rs` |
| `update.sah` / `update.saf` | T1 inside a patch | S | written by `studio-patch` | `studio-patch/src/patch` |
| `psNNNN.patch` (ZIP) | T2 | S | reads Stored and Deflate, writes Stored only; no deletions; ZIP64 refused | `studio-patch/src/patch/mod.rs` |
| `UpdateVersion.ini` | T5 | — | not implemented | — |
| `data.spk` v3 | T3 | S (synthetic `data.spk` files made with the built-in and with made-up keys open with the first set that fits; other keys refused), R (`#[ignore]`, `STUDIO_SPK`, optional `STUDIO_SPK_KEY`) | AES-GCM + zstd, hashed names; opens with the official client's built-in keys, or a private server's key file set under Keys (80 bytes, hex or raw; tried first) | `studio-sah/src/archive/spk.rs` |
| `data.spk`, other versions | T5 | — | refused | — |

**Why `data.spk` has no writer (ruling, 2026-12-21).** The reader uses these fields and no others: of the header,
bytes 0 to 84 and 108 to 112; of each 96-byte record, bytes 0 to 24 and 32 to 80. What bytes 84 to 108 and
112 to 128 of the header and bytes 24 to 32 and 80 to 96 of a record hold is not known: a size, a time, or a hash of
the file's bytes would each have to be written differently for a changed file, and a wrong one is a client that does
not start. No `data.spk` is on the build PC (`STUDIO_SPK` is unset), so nothing can be read back from a real one, and
no program that consumes one is run here. Until both exist the format stays read only, as `SPK_READ_ONLY` says in the
app. Evidence needed to write it: a real `data.spk` of version 3 (to see what those bytes hold for whole, split and
empty files), and one run of a copy saved by the studio in the client it belongs to.

## `.SData` tables (classic)

The SData envelope (40-byte signature, CRC32, SEED body) is T1 (`studio-base/src/sdata/envelope.rs`). The cap is
16 MiB per file. Trailing bytes are re-appended on write.

| Table | Tier | Proof | Variants recognised | Where |
|---|---|---|---|---|
| Item | T1 | S, R, RT | 81 B (EP4/5), 134 B (EP6.4/EP8 legacy), 132 B (shStudio form); EP4/5 ↔ 134 conversion | `studio-document/src/sdata/item.rs`, `studio-tables/src/tables/episode*` |
| Monster | T1 | S, R, RT | 31 B tail, 36 B with EP8 colour; server slots (`hp`, `ai`, `attacktype1-3`, `attackplus3`, `questitem`) kept in the tail | `studio-tables/.../monster.rs` |
| Skill / NpcSkill | T1 | S, R, RT | 15 levels × 138 B (EP6/8); 3 or 9 levels × 116 B (EP4/EP5); 4,096 skill cap | `skill.rs`, `skill_old.rs` |
| Skill4 / Skill5 | T1 (old-form reader) | R | named in `Kind::of_file` | `skill_old/real_tests.rs` |
| Skill6 | U | — | no evidence of a separate `Skill6.SData` file was found; EP6 uses the 15-level form | — |
| Cash | T1 | S | 16 B numbers + 24 × 5 B items + 3 texts | `cash.rs` |
| SetItem | T1 | S | 13 members + 13 bonuses | `set_item.rs` |
| KillStatus | T1 | S | 25 B records | `kill_status.rs` |
| DualLayerClothes | T1 | S | 14 B records | `plain_tables.rs` |
| GuildHouse | T1 (raw) | S | kept as the file's own bytes; no field layout | `plain_tables.rs` |
| NpcQuest | T1 | S, R | EP5/6 six-result, EP4/5 three-result (165 B quests), EP8 pair with `NpcQuestTrans` | `npc_quest_old.rs`, `episode_quest` |
| PriestTalk | T1 | S | the studio's own layout (no client reads it) | `priest_talk.rs` |
| monsterEx | T1 | S | 168 or 173 B records, never encrypted; ANSI CSV + `monster.sql` (SQL Server) | `monster_ex/*` |
| Other EP1–EP6 tables | U | — | not enumerated in this audit; to inventory in Phase 2 | — |
| Regional struct variants (e.g. Chinese Monster) | T5 | — | only the 31/36 trial parse exists; a different length is refused | — |

## EP8 tables

| Table | Tier | Proof | Notes |
|---|---|---|---|
| `DBItemData` + `DBItemText_<lang>` | T1 | S, R | 8-byte cells, columns by name; only changed cells touched (`ep8.rs`, `ep8_columns/tests.rs:154`) |
| `DBMonsterData` + Text | T1 | S, R | `episode_monster/db_tests.rs` |
| `DBSkillData` + Text, `DBNpcSkillData` + Text | T1 | S, R | `episode_skill/db_tests.rs` |
| `DBSetItemData` + Text, `DBItemSellData` + Text | T1 | S | `episode_small/tests.rs:537` |
| `DBDualLayerClothesData`, `DBTransformModelData`, `DBTransformWeaponModelData`, `DBSigilData`, `DBSigilEffectData`, `DBWeaponSkinData` | T1 | S, R | no text pair in the code today. The brief lists `DBSigilText`, `DBSigilEffectText` and `DBWeaponSkinText`: existence unverified (U) |
| Auto-discovered unknown `DB*.SData` | T5 | — | today only the named list (`ep8_file.rs:23-34`) |
| EP8 `BinarySData` encryption | T1 for `DB*` (`open_db` envelope, CRC at 44, padded length at 48) | S | newer-client CRC mismatches are tolerated when the counts end in the padding |

## Text and strings

| Format | Tier | Proof | Notes |
|---|---|---|---|
| `.ini .txt .cfg .xml .fx .lua` | T1 or read-only | S | BOM detection (UTF-8, UTF-16LE), codepage via `encoding_rs`; the file turns read-only if its text cannot round-trip (`studio-worldfiles/src/config`) |
| `sysmsg` / `sysmsg-uni.txt` | T1 as a text file | S | no dedicated editor (T5 for one) |
| Table codepages | T1 for 1252/1250/1251/1253/1254/874/1258/949/932/936/950 | S | exact round-trip or refusal with a `#hex` hint. T5: 1256, UTF-16LE tables |
| `.json .sql .dat` (other) | T3/T1 via raw file | S | raw files capped at 32 MiB |

## 3D, lookups, animation, VFX

| Format | Tier | Proof | Notes | Where |
|---|---|---|---|---|
| `.3DC` (character mesh, cloak cloth) | T1 | S, R, RT | 333/444 vertex layouts, convert and scale | `studio-art/src/legacy/mesh*.rs`, `convert.rs` |
| `.3DO` (item mesh) | T1 | S, R, RT | | `mesh_write.rs` |
| `.SMOD` | T3 | S | EP8 vs older collision rule | `smod.rs` |
| `.VANI` | T3 | S | one frame shown | `vani.rs` |
| `.ANI` | T1 | S, R, RT | unsigned and `ANI_V2`; `ANI_V8` refused in words | `ani.rs`, `ani_write.rs` |
| ANI6 / `ANIMATIONS=1` | T3 (path rule) | S | folder routing only; separate byte format U | `uses.rs:250-274` |
| `.MAni` | T3 | — | read with the world extras | `world_extras.rs` |
| `.EFT` (EFT, EF2, EF3) | T1 | S, R, RT | NaN and -0 bits kept; convert between forms | `effect/eft.rs`, `effect_write.rs` |
| `.3DE` | T3 | S | preview geometry | `effect/three_de.rs` |
| `.SEFF` | T3 (+ format-word respell) | S | | `effect/seff.rs`, `respell.rs:167` |
| `.MLX` (MLX1, MLX2) | T1 | S | layout measured from files | `mlx.rs` |
| `.ITM`, `.MON`, `.MLT`, `.ALT` | T2 (registry: editable) | U | row files in `studio-tables` (`mon_file.rs`, `legacy_lists.rs`); round-trip tests not audited | |
| `.CTL`, cloak emblem `.DAT`, `.PC`, `.CUR` | T2 (registry: editable) | U for CTL/DAT/PC; S for CUR | | |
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
| DDS BC4/5/7 | T3 in client files; T1 inside the studio's own KTX2 | S | |
| BC6H | T5 | — | |
| `_M.dds` dye masks | T3 as DDS | S | no dye-tint preview |
| TGA (types 2, 10), BMP (24/32), PNG, JPG | T1 for headers and trailing bytes; pixels on replace | S | |
| KTX2 | T1 (the studio's own container) | S | |
| GIF | T3 (first frame) | S | |
| CUR | T1 | S | |
| WAV PCM 8/16 | T1 (chunks kept: JUNK/bext/LIST/cue) | S, R (trim and level: 4,526 sounds of the four samples, `sound/shape_tests.rs`) | cut and levelled by a recipe; `cue ` and `smpl` kept as they are (the game's reader skips them, `sound/wave.rs`) |
| WAV PCM 24/32, MS-ADPCM, IMA ADPCM | T3 (decode; replace converts to PCM) | S | |
| Icon sprite atlases | T5 | — | |

## Server cross-references (read-only by brief)

| Format | Tier | Notes |
|---|---|---|
| `.svmap` | T1 in code (`studio-tables/src/world/svmap.rs`, runtime-checked) | **Writing belongs to the fenced world editor.** The Public Edition uses it read-only (spawn backlinks) |
| `map.ini` | T5 | only mentioned in messages |
| `Obelisk.ini` | T5 | not parsed |
| Server `Data` folder (2011 layout) | T2 | linked to a client; saves refused while `live_game_pc` is on |
| Server CSVs (`Items.csv`, `ProductList.csv`, …) | T2 (I) | `server_tables.rs` with a `ps_gamedefs` migration |

## Databases

| Engine | Tier | Notes |
|---|---|---|
| SQL Server (tiberius) | T2 for the `PS_GameDefs` shape | read-only default, parameterised, one-transaction saves with read-back, dry-run token, full/delta dump |
| PostgreSQL | T2 for the same shape | `default_transaction_read_only` verified on connect |
| SQLite | T2 for the same shape | `SQLITE_OPEN_READ_ONLY` + `query_only`; full-copy export to a SQLite file |
| Custom schema mapping | T5 | |
| `PS_GameData` / `PS_UserData` / `PS_Billing` | refused (the catalog check requires game-defs tables) | no explicit player-data unlock (by design today) |
