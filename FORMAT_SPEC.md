# World file format (`.wld`) as this repository reads and edits it

This document states only what the code of this repository shows. Every statement points at the code that proves it, as `path:line` from the repository root. Addresses such as `EP6 0x56AED0` are the game client citations the code comments carry; they are copied, not checked here.

## 1. Conventions

| Rule | Proof |
|---|---|
| All integers and floats are little-endian. | `crates/studio-art/src/legacy/mod.rs:198`, `crates/studio-art/src/legacy/mod.rs:206`, `crates/studio-art/src/legacy/mod.rs:210` |
| A file larger than 64 MiB is refused. | `crates/studio-art/src/legacy/smod.rs:19` |
| A **count** is a u32. It is refused when above its maximum, or when count x record width is more than the bytes left. Written below as `count(max, width)`. | `crates/studio-art/src/legacy/smod.rs:28` |
| A **float** is an f32 that must be finite and at most 1,000,000 in magnitude. | `crates/studio-art/src/legacy/smod.rs:52` |
| A **vector** is three floats (x, y, z), 12 bytes. | `crates/studio-art/src/legacy/smod.rs:65` |
| A **text(256)** is 256 bytes, taken up to the first NUL (all 256 when there is none). A byte below 32 or equal to 127 in the taken part is refused. | `crates/studio-art/src/legacy/smod.rs:70` |
| A **placement** is three vectors: position, forward, up (36 bytes). | `crates/studio-art/src/legacy/world.rs:220` |
| A **name list** is `count(10,000, 256)` then that many text(256). | `crates/studio-art/src/legacy/world.rs:229` |
| The file is never re-encoded. An edit patches a copy, the reader reads the copy again, and the copy is kept only when the reader accepts it. | `crates/studio-art/src/legacy/world_write.rs:217` |

Offsets inside a record are INFERRED by adding the widths the reader reads in order, unless a row cites `world_write/layout.rs`, where the writer's column table gives the offset itself.

The reading rule is a parameter (`episode8: bool`): "Episode 8" or "Episodes 4 to 6". No byte of the file tells which (`crates/studio-art/src/legacy/world.rs:6`).

## 2. Header

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| signature | u32 | 4 | `0x00444C46` = field, `0x004E5544` = dungeon. Anything else is refused. INFERRED: these are the bytes `FLD\0` and `DUN\0`; the reader's own words call them FLD and DUN. | `crates/studio-art/src/legacy/world.rs:155`, `crates/studio-art/src/legacy/world.rs:117` |

A file starting with `FL2\0` is refused under the Episode 8 rule before the signature is read; the comment says Episode 8 reads it as a scrambled FLD (`EP8 004A8A6C..004A8AB0`) and the studio does not unscramble it (`crates/studio-art/src/legacy/world.rs:147`).

A field continues with section 3, a dungeon with section 4 (`crates/studio-art/src/legacy/world.rs:160`).

## 3. Field terrain (field only)

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| extent | u32 | 4 | Must be non-zero, even, at most 2048. | `crates/studio-art/src/legacy/world.rs:258` |
| heights | u16 x side x side | 2 x side^2 | `side = extent / 2 + 1`. All heights come first. | `crates/studio-art/src/legacy/world.rs:264`, `crates/studio-art/src/legacy/world.rs:270` |
| materials | u8 x side x side | side^2 | One material (layer slot) index per sample, after all heights. | `crates/studio-art/src/legacy/world.rs:266`, `crates/studio-art/src/legacy/world.rs:276` |
| layer count | count(255, 516) | 4 | Zero is refused. | `crates/studio-art/src/legacy/world.rs:277` |
| layers | layer record x count | 516 each | See below. At least one layer must have a texture. | `crates/studio-art/src/legacy/world.rs:281`, `crates/studio-art/src/legacy/world.rs:303` |
| water | text(256) | 256 | A name; when not empty it must pass the asset-name check (section 19). | `crates/studio-art/src/legacy/world.rs:306` |

Layer record (516 bytes):

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| texture | text(256) | 256 | Detail texture name. Empty = unused slot. The type's comment says it is loaded from `Terrain\detail` with its last three characters replaced by `dds`. | `crates/studio-art/src/legacy/world.rs:282`, `crates/studio-worldfiles/src/world/scene/world.rs:11` |
| tile_size | float | 4 | Must be above 0 when the texture is not empty. The type's comment: world units per detail repeat. | `crates/studio-art/src/legacy/world.rs:284`, `crates/studio-worldfiles/src/world/scene/world.rs:14` |
| associated_reference | text(256) | 256 | Must be empty when the texture is empty. The type's comment: a footstep sound name, no client reader found. | `crates/studio-art/src/legacy/world.rs:290`, `crates/studio-worldfiles/src/world/scene/world.rs:18` |

Grid facts the code states: samples are row-major, row along +z, column along +x, 2 world units per cell, and a stored height `h` stands at `0.02 * h - 200` (`crates/studio-worldfiles/src/world/scene/world.rs:333`, `crates/studio-worldfiles/src/world/scene/world.rs:348`).

## 4. Dungeon layout name (dungeon only)

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| layout | text(256) | 256 | At file offset 4. The writer treats it as the dungeon's own `.dg` file in `World\Dungeon`. | `crates/studio-art/src/legacy/world.rs:163`, `crates/studio-art/src/legacy/world_write.rs:359` |

## 5. Placement lists (seven, both kinds of file)

Seven times in a row: a name list, then `count(100,000, 40)` rows (`crates/studio-art/src/legacy/world.rs:165`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| index | u32 | 4 | Index into this list's own names. | `crates/studio-art/src/legacy/world.rs:171`, `crates/studio-art/src/legacy/world_write/layout.rs:114` |
| placement | placement | 36 | Position, forward, up. | `crates/studio-art/src/legacy/world.rs:172` |

List order and the client folder each list's names are joined to (`crates/studio-worldfiles/src/world/scene/world.rs:203`): 0 buildings `Entity\Building`, 1 shapes `Entity\Shape`, 2 trees `Entity\Tree`, 3 grass `Entity\Grass`, 4 animated models `Entity\VAni`, 5 animated models (second list) `Entity\VAni`, 6 dungeon parts `World\Dungeon`.

The reader does not check a row's index against its name list. The writer's edit of a row's file does (`crates/studio-art/src/legacy/world_write.rs:280`).

## 6. Moving buildings (MANI)

A name list, then `count(100,000, 44)` rows. Comment: `004240E0` (`crates/studio-art/src/legacy/world.rs:387`). The writer gives the names the folder `Entity\MAni` (`crates/studio-art/src/legacy/world_write/layout.rs:397`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| building | i32 | 4 | Index into placement list 0's names. | `crates/studio-art/src/legacy/world.rs:390`, `crates/studio-worldfiles/src/world/scene/world.rs:37` |
| animation | i32 | 4 | Index into the MANI names. | `crates/studio-art/src/legacy/world.rs:390`, `crates/studio-worldfiles/src/world/scene/world.rs:37` |
| placement | placement | 36 | | `crates/studio-art/src/legacy/world.rs:391` |

## 7. Effects

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| effect file | text(256) | 256 | One name for the whole map (the type's comment: the map's EFT). | `crates/studio-art/src/legacy/world.rs:398`, `crates/studio-worldfiles/src/world/scene/world.rs:46` |
| row count | count(100,000, 40) | 4 | | `crates/studio-art/src/legacy/world.rs:399` |
| row: placement | placement | 36 | | `crates/studio-art/src/legacy/world.rs:400` |
| row: sequence | i32 | 4 | A sequence of the effect file. Row offset 36. | `crates/studio-art/src/legacy/world.rs:409`, `crates/studio-art/src/legacy/world_write/layout.rs:124` |

## 8. The block that differs by rule

| Rule | What is read | Proof |
|---|---|---|
| Episodes 4 to 6 | 12 bytes, passed over unread. | `crates/studio-art/src/legacy/world.rs:416` |
| Episode 8 | Three lists, all passed over unread: u32 count (at most 10,000) of 256-byte names; u32 count (at most 100,000) of 76-byte records; u32 count (at most 100,000) of 152-byte records. Each count must fit the bytes left. | `crates/studio-art/src/legacy/world.rs:334`, `crates/studio-art/src/legacy/world.rs:325` |

The writer's walk keeps the offsets of the Episode 8 names as "doors", `Entity\Object` files, read and not edited (`crates/studio-art/src/legacy/world_write/layout.rs:265`, `crates/studio-art/src/legacy/world_write/layout.rs:401`).

## 9. Objects

A name list, then `count(100,000, 40)` rows. Comment: `00568E00` (`crates/studio-art/src/legacy/world.rs:463`). Folder: `Entity\Object` (`crates/studio-art/src/legacy/world_write/layout.rs:414`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| model | i32 | 4 | Index into the object names. A row whose index is outside the list stays in the file and is passed over (`00568F43`); the reader records its row number. | `crates/studio-art/src/legacy/world.rs:467`, `crates/studio-art/src/legacy/world.rs:469` |
| placement | placement | 36 | | `crates/studio-art/src/legacy/world.rs:468` |

## 10. Music

A name list, then `count(100,000, 36)` music zones (`crates/studio-art/src/legacy/world.rs:485`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| minimum | vector | 12 | Box corner. | `crates/studio-art/src/legacy/world.rs:488` |
| maximum | vector | 12 | Box corner. | `crates/studio-art/src/legacy/world.rs:489` |
| angle | float | 4 | The type's comment: radians, the box turns around its minimum corner. | `crates/studio-art/src/legacy/world.rs:490`, `crates/studio-worldfiles/src/world/scene/world.rs:64` |
| asset | u32 | 4 | Index into the music names, or `0xFFFFFFFF` for no music. Any other index outside the list is refused. Row offset 28. | `crates/studio-art/src/legacy/world.rs:491`, `crates/studio-art/src/legacy/world.rs:495`, `crates/studio-art/src/legacy/world_write/layout.rs:132` |
| original_value | i32 | 4 | Meaning not given. Row offset 32. | `crates/studio-art/src/legacy/world.rs:492`, `crates/studio-art/src/legacy/world_write/layout.rs:127` |

## 11. Sound names, sound zones, ambient sounds

Read in this order: a name list (sounds); `count(100,000, 28)` sound zones; `count(100,000, 20)` ambient sounds (`crates/studio-art/src/legacy/world.rs:500`).

Sound zone (variable length):

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| minimum, maximum | vector x 2 | 24 | Box. | `crates/studio-art/src/legacy/world.rs:502` |
| sound count | count(100,000, 4) | 4 | | `crates/studio-art/src/legacy/world.rs:503` |
| sounds | i32 x count | 4 each | The type's comment: sound-name indices picked at random. The reader does not check them against the names. | `crates/studio-art/src/legacy/world.rs:504`, `crates/studio-worldfiles/src/world/scene/world.rs:77` |

Ambient sound (20 bytes):

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| asset | u32 | 4 | Index into the sound names; outside the list is refused. | `crates/studio-art/src/legacy/world.rs:514`, `crates/studio-art/src/legacy/world.rs:518` |
| center | vector | 12 | | `crates/studio-art/src/legacy/world.rs:515` |
| radius | float | 4 | The type's comment: audible while `radius * 20` exceeds the distance. | `crates/studio-art/src/legacy/world.rs:516`, `crates/studio-worldfiles/src/world/scene/world.rs:86` |

## 12. 28-byte records

`count(100,000, 28)` then that many 28-byte records, passed over unread (`crates/studio-art/src/legacy/world.rs:421`, `crates/studio-art/src/legacy/world.rs:375`). The writer's walk passes them over too and lists no columns (`crates/studio-art/src/legacy/world_write/layout.rs:431`).

## 13. Portals

`count(100,000, 556)` records of 556 bytes (`crates/studio-art/src/legacy/world.rs:422`). The reader and the writer's column table describe bytes 28 to 543 differently; both are given.

As the reader reads a record:

| Field | Type | Bytes | Row offset | Meaning | Proof |
|---|---|---|---|---|---|
| minimum, maximum | vector x 2 | 24 | 0 | Trigger box. | `crates/studio-art/src/legacy/world.rs:423` |
| radius | float | 4 | 24 | The writer labels it "Turn (radians)": the turn its effect stands at; the box is never turned (`ps0032 0x5A25C0 and 0x5A1B60, EP5 0x538DB2, EP6 0x56AB46`). | `crates/studio-art/src/legacy/world.rs:423`, `crates/studio-art/src/legacy/world_write/layout.rs:149` |
| (passed over) | bytes | 512 | 28 | Unread. | `crates/studio-art/src/legacy/world.rs:424` |
| destination_map | u8 | 1 | 540 | | `crates/studio-art/src/legacy/world.rs:425` |
| faction | u16 | 2 | 541 | | `crates/studio-art/src/legacy/world.rs:426` |
| (passed over) | byte | 1 | 543 | Unread. | `crates/studio-art/src/legacy/world.rs:427` |
| destination | vector | 12 | 544 | | `crates/studio-art/src/legacy/world.rs:434` |

As the writer's column table has it (comment: one layout in every episode, `EP4 0x51B7F0-0x51B89D, EP5 0x538C93-0x538D2D, EP6 0x56AA63-0x56AAFD, ps0032`):

| Field | Type | Row offset | Meaning | Proof |
|---|---|---|---|---|
| two texts | 256 + 248 bytes | 28 (INFERRED: 28..284 and 284..532) | Not columns. A new row holds zeros there. | `crates/studio-art/src/legacy/world_write/layout.rs:150`, `crates/studio-art/src/legacy/world_write/rows.rs:27` |
| faction | i32 | 532 | | `crates/studio-art/src/legacy/world_write/layout.rs:157` |
| minLevel | u16 | 536 | Lowest level. | `crates/studio-art/src/legacy/world_write/layout.rs:158` |
| maxLevel | u16 | 538 | Highest level. | `crates/studio-art/src/legacy/world_write/layout.rs:159` |
| map | i32 | 540 | Destination map as 32 bits. | `crates/studio-art/src/legacy/world_write/layout.rs:160` |
| toX, toY, toZ | f32 x 3 | 544 | Destination. | `crates/studio-art/src/legacy/world_write/layout.rs:161` |

The append code states the link: the reader's map byte (540) and faction (541-542) are parts of the i32 map, and byte 543 is its high byte (`crates/studio-art/src/legacy/world_write/rows.rs:25`, `crates/studio-art/src/legacy/world_write/rows.rs:107`).

## 14. Spawn records

Comment: one layout in every episode, `EP4 0x51BC0C-0x51BCE3, EP5 0x53909C-0x53916D, EP6 0x56AED0-0x56AF1E, Episode 8 ps0032` (`crates/studio-art/src/legacy/world.rs:344`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| total | u32 | 4 | At most 100,000, and total x 36 must fit the bytes left. | `crates/studio-art/src/legacy/world.rs:348` |
| group count | u32 | 4 | Read again and again until `total` records are read. A value that is zero or negative as i32 reads no records. A group that does not fit the bytes left is refused. | `crates/studio-art/src/legacy/world.rs:353`, `crates/studio-art/src/legacy/world.rs:358`, `crates/studio-art/src/legacy/world.rs:361` |
| records | 36 bytes x group count | 36 each | Passed over unread by the reader. The writer shows each as nine u32 words whose meaning the client source does not give. | `crates/studio-art/src/legacy/world.rs:368`, `crates/studio-art/src/legacy/world_write/layout.rs:166`, `crates/studio-art/src/legacy/world_write/layout.rs:192` |

The loop ends when the records read reach or pass `total`; the reader does not refuse a last group that passes it (`crates/studio-art/src/legacy/world.rs:353`, `crates/studio-art/src/legacy/world.rs:369`).

## 15. Named boxes

`count(100,000, 548)` records of 548 bytes. Comment: `0057C280` (`crates/studio-art/src/legacy/world.rs:528`).

| Field | Type | Bytes | Row offset | Meaning | Proof |
|---|---|---|---|---|---|
| minimum, maximum | vector x 2 | 24 | 0 | Box. | `crates/studio-art/src/legacy/world.rs:531` |
| angle | float | 4 | 24 | The type's comment: turns the box around its minimum corner. | `crates/studio-art/src/legacy/world.rs:531`, `crates/studio-worldfiles/src/world/scene/world.rs:109` |
| name | 256 bytes | 256 | 28 | Bytes up to the first NUL, not checked for control characters. The type's comment: code-page bytes. | `crates/studio-art/src/legacy/world.rs:533`, `crates/studio-art/src/legacy/world_write/layout.rs:174`, `crates/studio-worldfiles/src/world/scene/world.rs:117` |
| (passed over) | bytes | 256 | 284 | Unread. | `crates/studio-art/src/legacy/world.rs:542` |
| kind (type) | u32 | 4 | 540 | The type's comment: only 0 is hover-picked and renamed by label files. | `crates/studio-art/src/legacy/world.rs:543`, `crates/studio-art/src/legacy/world_write/layout.rs:175`, `crates/studio-worldfiles/src/world/scene/world.rs:119` |
| (passed over) | bytes | 4 | 544 | Unread. | `crates/studio-art/src/legacy/world.rs:544` |

## 16. NPCs

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| header | count(100,000, 1) | 4 | Counts the NPCs and all their patrol points together. | `crates/studio-art/src/legacy/world.rs:556` |
| kind (type) | u32 | 4 | Row offset 0. | `crates/studio-art/src/legacy/world.rs:560`, `crates/studio-art/src/legacy/world_write/layout.rs:180` |
| id | u32 | 4 | Row offset 4. | `crates/studio-art/src/legacy/world.rs:560`, `crates/studio-art/src/legacy/world_write/layout.rs:181` |
| position | vector | 12 | Row offset 8. | `crates/studio-art/src/legacy/world.rs:560` |
| (passed over) | bytes | 4 | Row offset 20. Unread by the reader. The writer's comment calls it the NPC's facing angle and writes an f32 there for a new NPC. | `crates/studio-art/src/legacy/world.rs:561`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:1`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:67` |
| patrol count | count(100,000, 12) | 4 | Refused when not below the header's remaining value. | `crates/studio-art/src/legacy/world.rs:563` |
| patrol points | 12 bytes x count | 12 each | Passed over unread. The writer's comment: x/y/z. | `crates/studio-art/src/legacy/world.rs:569`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:19` |

Rows repeat while the remaining value is above 0; each row takes `patrol count + 1` from it (`crates/studio-art/src/legacy/world.rs:559`, `crates/studio-art/src/legacy/world.rs:570`).

## 17. Sky, colours, fog (end of file)

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| sky names (field) | text(256) x 3 | 768 | Read here only for a field. The writer labels them dome, lower cloud, upper cloud. | `crates/studio-art/src/legacy/world.rs:444`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:75` |
| colours | vector x 3 | 36 | Three colours. No reader says what the game does with them. | `crates/studio-art/src/legacy/world.rs:447`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:6` |
| fog_start | float | 4 | The writer's comment: where fog starts, in world units. | `crates/studio-art/src/legacy/world.rs:448`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:29` |
| fog_end | float | 4 | The writer's comment: where fog hides everything. | `crates/studio-art/src/legacy/world.rs:449` |
| sky names (dungeon) | text(256) x 3 | 768 | Read here for a dungeon, and only when bytes are left. | `crates/studio-art/src/legacy/world.rs:450` |

Any byte after this is refused (`crates/studio-art/src/legacy/world.rs:453`).

## 18. Differences between the two rules

| Point | Episodes 4 to 6 | Episode 8 | Proof |
|---|---|---|---|
| `FL2\0` signature | Not handled specially. INFERRED: it fails the signature check. | Refused by name before reading. | `crates/studio-art/src/legacy/world.rs:149`, `crates/studio-art/src/legacy/world.rs:156` |
| After the effect rows | 12 bytes passed over. | Three counted lists passed over (section 8). | `crates/studio-art/src/legacy/world.rs:413` |
| Spawn total and group words | Read by the common count and u32. | Read by Episode 8's own count and dword. Same limits (100,000, 36 bytes), other refusal words. | `crates/studio-art/src/legacy/world.rs:348`, `crates/studio-art/src/legacy/world.rs:363` |
| Model files the map names | No doors. | The names of section 8's first list count as `Entity\Object` files. | `crates/studio-art/src/legacy/world_write.rs:358` |

Everything else is read the same way under both rules (`crates/studio-art/src/legacy/world.rs:412`).

How a rule is chosen:
- `read_wld` reads by one rule and tries nothing else (`crates/studio-art/src/legacy/world.rs:136`).
- Opening a file for viewing tries the given rule, then the other and notes it, then a last fallback (`crates/studio-art/src/legacy/world.rs:98`).
- The fallback reads by the Episodes 4 to 6 rule with section 14 replaced by `count(100,000, 40)` 40-byte records passed over. It is for a map whose spawn counts an older studio broke. The writer never uses it (`crates/studio-art/src/legacy/world.rs:110`, `crates/studio-art/src/legacy/world.rs:437`, `crates/studio-art/src/legacy/world_write.rs:63`).
- For editing, `rule_for` takes the client's known rule and refuses the file when that rule refuses it, even when the other reads it. With the episode unknown it takes the one rule that reads the file, and refuses when both do (`crates/studio-art/src/legacy/world_write.rs:73`).

## 19. Limits the reader enforces

| Limit | Value | Proof |
|---|---|---|
| File size | at most 64 MiB | `crates/studio-art/src/legacy/smod.rs:19` |
| Extent | even, 2 to 2048 | `crates/studio-art/src/legacy/world.rs:259` |
| Terrain layers | 1 to 255, at least one with a texture | `crates/studio-art/src/legacy/world.rs:277`, `crates/studio-art/src/legacy/world.rs:303` |
| Names in a name list | at most 10,000 | `crates/studio-art/src/legacy/world.rs:230` |
| Name bytes | 256-byte slot; no byte below 32 or equal to 127 before the first NUL (not applied to a named box's name) | `crates/studio-art/src/legacy/smod.rs:73`, `crates/studio-art/src/legacy/world.rs:528` |
| Asset-name check (layer texture, layer associated reference, water; only when not empty) | relative path, no `:`; no component that is empty, `.`, `..`, ends in `.` or space, or holds `< > " \| ? *` | `crates/studio-art/src/legacy/world.rs:249`, `crates/studio-worldfiles/src/world/scene/checks.rs:9` |
| Rows in every counted list (placements per list, MANI, effects, objects, music zones, sound zones, sounds of one zone, ambient sounds, 28-byte records, portals, named boxes) | at most 100,000 each | `crates/studio-art/src/legacy/world.rs:167`, `crates/studio-art/src/legacy/world.rs:389`, `crates/studio-art/src/legacy/world.rs:399`, `crates/studio-art/src/legacy/world.rs:466`, `crates/studio-art/src/legacy/world.rs:486`, `crates/studio-art/src/legacy/world.rs:501`, `crates/studio-art/src/legacy/world.rs:503`, `crates/studio-art/src/legacy/world.rs:512`, `crates/studio-art/src/legacy/world.rs:376`, `crates/studio-art/src/legacy/world.rs:422`, `crates/studio-art/src/legacy/world.rs:530` |
| Spawn total | at most 100,000 | `crates/studio-art/src/legacy/world.rs:348` |
| NPC header; patrol points of one NPC | at most 100,000; below the header's remaining value | `crates/studio-art/src/legacy/world.rs:558`, `crates/studio-art/src/legacy/world.rs:564` |
| Episode 8 lists | 10,000 names; 100,000 records; 100,000 records | `crates/studio-art/src/legacy/world.rs:337` |
| Floats | finite, magnitude at most 1,000,000 (every float and vector in sections 3 to 17) | `crates/studio-art/src/legacy/smod.rs:54` |
| Music zone asset; ambient sound asset | inside its name list (music also allows `0xFFFFFFFF`) | `crates/studio-art/src/legacy/world.rs:495`, `crates/studio-art/src/legacy/world.rs:518` |
| Trailing bytes | none allowed | `crates/studio-art/src/legacy/world.rs:453` |

## 20. What the writer can change and what it refuses

Every edit below runs on a copy. The copy replaces the file only when it differs and the reader still reads it by the same rule (`crates/studio-art/src/legacy/world_write.rs:217`). `map` first runs the reader, then walks the file to find each list, row and name slot (`crates/studio-art/src/legacy/world_write.rs:99`, `crates/studio-art/src/legacy/world_write/layout.rs:368`).

Values set in place (`set_cells`, several values of one row as one edit, a value named twice refused; `crates/studio-art/src/legacy/world_write.rs:244`). The columns are those of the writer's tables (`crates/studio-art/src/legacy/world_write/layout.rs:113`): placement rows, MANI rows, effect rows, object rows, music zones, a sound zone's box, ambient sounds, portals (box, turn, faction, levels, map, destination), the nine words of a spawn record, named boxes (box, angle, name, type), NPCs (type, id, position), and fog start and end (`crates/studio-art/src/legacy/world_write/atmosphere.rs:30`). `cell` reads a value the same way (`crates/studio-art/src/legacy/world_write.rs:126`).

| Edit | What it does | Refuses | Proof |
|---|---|---|---|
| `set_cells` | Writes only the bytes of the named columns. A text with the same content keeps its slot bytes, including what lies after its NUL. | A number outside its type's range or not finite; a text over 255 bytes or holding NUL; a placement row whose file index is outside its names; a placement the scene loader would throw on. | `crates/studio-art/src/legacy/world_write.rs:143`, `crates/studio-art/src/legacy/world_write.rs:296`, `crates/studio-art/src/legacy/world_write.rs:280`, `crates/studio-art/src/legacy/world_write.rs:322` |
| `rename` | Overwrites one 256-byte name slot (name then zeros). Lists: the seven placement name lists, MANI, objects, music, sounds, sky. | Over 255 bytes; a control character; for a list with a folder, an empty name or one failing the asset-name check. | `crates/studio-art/src/legacy/world_write.rs:383`, `crates/studio-art/src/legacy/world_write.rs:178` |
| `add_place`, `add_places` | Inserts a 40-byte row after the list's last row (placement lists and objects only). A new name goes after the list's last name. Counts are raised. | A list at 10,000 names; 100,000 places summed over the seven placement lists; for objects, a new name whose index a passed-over row already names; a placement the scene loader would throw on (`add_places`: any non-finite or degenerate placement). | `crates/studio-art/src/legacy/world_write.rs:422`, `crates/studio-art/src/legacy/world_write.rs:438`, `crates/studio-art/src/legacy/world_write.rs:450`, `crates/studio-art/src/legacy/world_write.rs:458`, `crates/studio-art/src/legacy/world_write/ground.rs:217` |
| `delete_file` | Cuts every row naming the file (for list 0 also MANI rows whose building is that index). Cuts the name slot only when it is the list's last; otherwise the name stays, unused. | A list that is not a placement list or objects; an index outside the names. | `crates/studio-art/src/legacy/world_write.rs:500` |
| `remove_place` | Cuts one 40-byte row; the name stays. | Lists other than placement lists and objects. | `crates/studio-art/src/legacy/world_write.rs:567` |
| `add_row` | Appends an effect row (40), a music zone (36) or an ambient sound (20), optionally copying another row's other values. A new music or sound name goes after the last name. | Other lists; non-finite place; an effect sequence that is not a number from 0 up; an empty or control-character name. | `crates/studio-art/src/legacy/world_write/added.rs:35` |
| `add_sound_zone`, `add_named_box`, `remove_box` | Appends a sound zone (box, count, i32 indices) or a 548-byte named box (angle 0, bytes 284..540 and 544..548 zero). Removes a sound zone or a named box from any row. | A minimum above its maximum; a sound zone with 0 or more than 4 sounds; an empty name; a control character. | `crates/studio-art/src/legacy/world_write/added_boxes.rs:35`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:100`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:132`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:14` |
| `append_portal`, `remove_last_portal` | Appends a 556-byte row after the last, or cuts the last. No middle remove exists. | Non-finite values; lowest level above highest; a faction outside i32. | `crates/studio-art/src/legacy/world_write/rows.rs:52`, `crates/studio-art/src/legacy/world_write/rows.rs:82`, `crates/studio-art/src/legacy/world_write/rows.rs:131` |
| `append_npc`, `append_npc_row`, `remove_last_npc` | Appends an NPC (24 bytes plus a patrol count of 0, or a whole row with its points) after the last and raises the header by 1 + points; cuts the last. A middle remove (`remove_npc_at`) is written but, by its comment, not offered. | A non-finite angle; a row whose length does not match its patrol count; a header above 100,000. | `crates/studio-art/src/legacy/world_write/rows_npc.rs:50`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:77`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:104`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:122`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:133` |
| `set_heights`, `set_heights_in` | Overwrites u16 heights, all or a box of samples. | A dungeon; a wrong number of heights; a box outside the grid. | `crates/studio-art/src/legacy/world_write/heights.rs:25`, `crates/studio-art/src/legacy/world_write/ground.rs:91` |
| `set_slots_in` | Overwrites material bytes in a box of samples. | A slot whose layer has no texture or does not exist. | `crates/studio-art/src/legacy/world_write/ground.rs:112` |
| `lift_places` | Rewrites the `y` of rows of the placement lists, MANI, effects and objects standing over changed ground. | A dungeon. | `crates/studio-art/src/legacy/world_write/ground.rs:160` |

No edit exists in the files read for: the signature, the extent, the layer count and layer records, the water name, the dungeon layout name, the effect file name, section 8's bytes, the 28-byte records, a sound zone's sound indices (shown, not edited: `crates/studio-art/src/legacy/world_write/layout.rs:139`), an NPC's bytes 20..24 and patrol points after it is added (`crates/studio-art/src/legacy/world_write/layout.rs:178`), the three colours (`crates/studio-art/src/legacy/world_write/atmosphere.rs:5`), spawn group counts (`crates/studio-art/src/legacy/world_write/layout.rs:166`), adding or removing MANI rows other than through `delete_file`, and removing effects, music zones or ambient sounds.

## 21. Other formats

### `.wtr` water layout

Reader: `crates/studio-art/src/legacy/world_extras.rs:21`. A short file is refused.

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| tile | f32 | 4 | Must be finite and not 0. | `crates/studio-art/src/legacy/world_extras.rs:23` |
| color | u32 | 4 | | `crates/studio-art/src/legacy/world_extras.rs:23` |
| interval | i32 | 4 | | `crates/studio-art/src/legacy/world_extras.rs:23` |
| count | i32 | 4 | 0 to 0x10000. | `crates/studio-art/src/legacy/world_extras.rs:24` |
| names | 256 bytes x count | 256 each | Taken to the first NUL. In the value read, a name of three or more bytes has its last three bytes replaced by `dds`. An empty name keeps its place. | `crates/studio-art/src/legacy/world_extras.rs:29` |

Bytes after the last name are not read (`crates/studio-art/src/legacy/world_extras.rs:19`).

### `TacticsZone.zon` zones

Reader: `crates/studio-art/src/legacy/zone.rs:19`. Header: version u32, count i32 (a count below 1 reads no zone) (`crates/studio-art/src/legacy/zone.rs:22`).

| Field | Type | Bytes | Present | Proof |
|---|---|---|---|---|
| kind (type) | u8 | 1 | always | `crates/studio-art/src/legacy/zone.rs:29` |
| restricted | u8 | 1 | always | `crates/studio-art/src/legacy/zone.rs:30` |
| flag | u8 | 1 | version above 2 (`0044202E / 004420A6`) | `crates/studio-art/src/legacy/zone.rs:37` |
| corners 1 and 2 | 3 x f32 each, unchecked | 24 | always | `crates/studio-art/src/legacy/zone.rs:41` |
| corners 3 and 4, low, high | 3 x f32 each, f32, f32 | 32 | version above 2 | `crates/studio-art/src/legacy/zone.rs:43` |
| map | u16 | 2 | always | `crates/studio-art/src/legacy/zone.rs:49` |
| tail | u32 size, then that many bytes | 4 + size | always; read and discarded by the client (`00442142..00442161`) | `crates/studio-art/src/legacy/zone.rs:50` |

After reading, kind 0 gets low -100 and high 500, and low and high are put in order (`crates/studio-art/src/legacy/zone.rs:53`). The writer's column offsets for both versions are in `crates/studio-art/src/legacy/zone_write.rs:21` and `crates/studio-art/src/legacy/zone_write.rs:47`. It edits values in place and the tail, whose new length is at most 256 bytes or its current length (`crates/studio-art/src/legacy/zone_write.rs:109`, `crates/studio-art/src/legacy/zone_write.rs:113`). Zones keep their count and order (`crates/studio-art/src/legacy/zone_write.rs:3`).

### `.env` environment timeline (Episode 8)

Reader: `crates/studio-art/src/legacy/world_extras.rs:137`. At least 6 bytes; bytes 0-1 are `V2`; a u32 record count at offset 2, 1 to 64; trailing bytes refused (`crates/studio-art/src/legacy/world_extras.rs:139`, `crates/studio-art/src/legacy/world_extras.rs:145`, `crates/studio-art/src/legacy/world_extras.rs:151`).

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| start, end | i32 x 2 | 8 | Time as HHMM; hours 0-23, minutes 0-59. | `crates/studio-art/src/legacy/world_extras.rs:83`, `crates/studio-art/src/legacy/world_extras.rs:94` |
| colours | i32 x 9 | 36 | Each 0 to 255. The writer names the first three light, the next three fog; the third colour is named unused. | `crates/studio-art/src/legacy/world_extras.rs:97`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:33`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:8` |
| sky names | 4 x (u32 length, bytes) | variable | Each length at most 4096. | `crates/studio-art/src/legacy/world_extras.rs:105` |
| lighting | f32 x 6 | 24 | Each finite, 0 to 100. The writer names the fourth the world light divisor and the fifth the character light divisor; the others are named unused. | `crates/studio-art/src/legacy/world_extras.rs:114`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:45`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:8` |
| weather | u8 | 1 | Non-zero = set. | `crates/studio-art/src/legacy/world_extras.rs:122` |
| transition | i32 | 4 | Milliseconds; negative refused. | `crates/studio-art/src/legacy/world_extras.rs:123` |

The writer edits start, end, light and fog colours, the two divisors, weather and blend time in place; the sky names are not edited because each is stored after its length (`crates/studio-art/src/legacy/world_write/atmosphere.rs:5`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:99`).

### `.mani` motion

Reader: `crates/studio-art/src/legacy/world_extras.rs:50`. One 108-byte record; bytes after it are not read. Fields in file order, with the reader's names only (no meaning is stated beyond the names):

| Fields | Type | Proof |
|---|---|---|
| interval, swing | i32, i32 | `crates/studio-art/src/legacy/world_extras.rs:55` |
| swing_axis | 3 x f32 | `crates/studio-art/src/legacy/world_extras.rs:57` |
| swing_limit, swing_step, unused_11c | f32 x 3 | `crates/studio-art/src/legacy/world_extras.rs:58` |
| swing_pause, orbit | i32, i32 | `crates/studio-art/src/legacy/world_extras.rs:61` |
| orbit_axis | 3 x f32 | `crates/studio-art/src/legacy/world_extras.rs:63` |
| orbit_step, orbit_radius | f32, f32 | `crates/studio-art/src/legacy/world_extras.rs:64` |
| spin | i32 | `crates/studio-art/src/legacy/world_extras.rs:66` |
| spin_axis | 3 x f32 | `crates/studio-art/src/legacy/world_extras.rs:67` |
| spin_step | f32 | `crates/studio-art/src/legacy/world_extras.rs:68` |
| move_enabled, move_pause | u16, u16 | `crates/studio-art/src/legacy/world_extras.rs:69` |
| move_direction | 3 x f32 | `crates/studio-art/src/legacy/world_extras.rs:71` |
| move_speed, move_acceleration, move_distance | f32 x 3 | `crates/studio-art/src/legacy/world_extras.rs:72` |

### Label files (`<map>.txt`, `<map>_<language>.txt` beside the `.wld`)

Text, one label per line: the named box's row number, a TAB, the name shown (`crates/studio-art/src/legacy/world_write/box_labels.rs:1`). Encoding is detected: UTF-16 with a `FF FE` or `FE FF` mark, UTF-8 with an `EF BB BF` mark, UTF-16 without a mark by counting zero bytes, otherwise one byte per unit (`crates/studio-art/src/legacy/world_write/box_labels.rs:49`). The row is the leading digits of a line, or the digits just before its first TAB (`crates/studio-art/src/legacy/world_write/box_labels.rs:129`). When a named box is taken out, each line's row is re-pointed and the lines of the removed box are dropped; the file is written back in its own encoding (`crates/studio-art/src/legacy/world_write/box_labels.rs:155`).

### `.svmap` server map

Reader and writer: `crates/studio-tables/src/world/svmap.rs:122`, `crates/studio-tables/src/world/svmap.rs:265`. Unlike a `.wld`, this file is written whole from its read value; every float is kept by its bits, so writing what was read gives the same bytes (`crates/studio-tables/src/world/svmap.rs:3`). Integers are little-endian (`crates/studio-base/src/binary.rs:65`). A list count is a u32 read as i32: negative, above 0x1000000, or not fitting the bytes left is refused (`crates/studio-tables/src/world/svmap.rs:98`). Bytes left after the last list are refused (`crates/studio-tables/src/world/svmap.rs:234`).

| Part, in file order | Layout | Proof |
|---|---|---|
| size | u32, not 0 | `crates/studio-tables/src/world/svmap.rs:124` |
| walls | `ceil(size * size / 8)` bytes; cell (x, z) is bit `x + z * size`, lowest bit first, set = blocked | `crates/studio-tables/src/world/svmap.rs:128`, `crates/studio-tables/src/world/svmap.rs:20` |
| cell objects | count; each 3 x f32, u32 `c`, u32 `d` (20 bytes) | `crates/studio-tables/src/world/svmap.rs:142` |
| ladders | count; each 3 x f32 (12 bytes). Comment: the server's "unread list A" | `crates/studio-tables/src/world/svmap.rs:152`, `crates/studio-tables/src/world/svmap.rs:23` |
| monster areas | count; each 6 x f32 corners (x0 y0 z0 x1 y1 z1), a count, then pairs of i32 mob id and u32 count | `crates/studio-tables/src/world/svmap.rs:158` |
| NPCs | count; each u32 kind, u32 id, a count, then points of 4 x f32 (x, y, z, angle in radians) | `crates/studio-tables/src/world/svmap.rs:170`, `crates/studio-tables/src/world/svmap.rs:51` |
| portals | count; each 3 x f32 position, u32 faction, u16 min level, u16 max level, u32 map, 3 x f32 destination (36 bytes) | `crates/studio-tables/src/world/svmap.rs:184` |
| respawn areas | count; each a box count, u32 faction, u32 stored and never read by the server, then boxes of 6 x f32 | `crates/studio-tables/src/world/svmap.rs:197`, `crates/studio-tables/src/world/svmap.rs:69` |
| named areas | count; each 6 x f32 corners, u32 `name`, u8 `b1`, u8 `b2`, u16 `w` (32 bytes). Comment: the server's "unread list B" | `crates/studio-tables/src/world/svmap.rs:222`, `crates/studio-tables/src/world/svmap.rs:74` |

Links to the `.wld` that the code states: a new client NPC's bytes 20..24 take the angle of the server NPC's first point (`crates/studio-art/src/legacy/world_write/rows_npc.rs:47`); a client portal's row number is the server's portal request index (`crates/studio-worldfiles/src/world/scene/world.rs:96`). A test-only module pairs client and server portals by row, ladders with object rows by position, and NPCs by type and id; its own header says it decides nothing for the studio (`crates/studio-art/src/legacy/world_facts.rs:1`).

### `.dg` dungeon layout

Named by a dungeon `.wld` (section 4). The world reader does not open it. A separate reader exists at `crates/studio-art/src/legacy/dungeon.rs:1`; its layout is not transcribed here.

## 22. Unknown or kept as read

Bytes the reader passes over without reading, kept as they are in the file:
- Episodes 4 to 6: the 12 bytes after the effect rows (`crates/studio-art/src/legacy/world.rs:416`). Meaning not established.
- Episode 8: the 76-byte and 152-byte records of section 8, and its names beyond being listed as door files (`crates/studio-art/src/legacy/world.rs:334`). Record contents not established.
- The 28-byte records before the portals (`crates/studio-art/src/legacy/world.rs:421`). Meaning not established.
- Portal bytes 28..540 and byte 543 (`crates/studio-art/src/legacy/world.rs:424`, `crates/studio-art/src/legacy/world.rs:427`). The writer's table names 532..544 (section 13); the content of the two texts at 28..532 is not established.
- Every 36-byte spawn record: nine words of unknown meaning (`crates/studio-art/src/legacy/world_write/layout.rs:192`).
- Named box bytes 284..540 and 544..548 (`crates/studio-art/src/legacy/world.rs:542`, `crates/studio-art/src/legacy/world.rs:544`). Meaning not established.
- NPC bytes 20..24 and patrol points (`crates/studio-art/src/legacy/world.rs:561`, `crates/studio-art/src/legacy/world.rs:569`). Only the writer's comments name them (facing angle; x/y/z).
- Whatever follows the first NUL inside any 256-byte text slot (`crates/studio-art/src/legacy/smod.rs:72`).

Values read but with no established meaning or check:
- A music zone's `original_value` (`crates/studio-art/src/legacy/world_write/layout.rs:127`).
- The three colours at the end of the file (`crates/studio-art/src/legacy/world_write/atmosphere.rs:6`).
- A terrain layer's associated reference: "no client reader was found" (`crates/studio-worldfiles/src/world/scene/world.rs:18`).
- The water name: the reader keeps it as a checked name; the files read do not show which file it refers to (`crates/studio-art/src/legacy/world.rs:306`).
- Material indices are not checked against the layer count; placement, MANI and sound-zone indices are not checked against their name lists (`crates/studio-art/src/legacy/world.rs:276`, `crates/studio-art/src/legacy/world.rs:171`, `crates/studio-art/src/legacy/world.rs:390`, `crates/studio-art/src/legacy/world.rs:504`).
- `.wtr`: `color` and `interval` have names only; `.mani`: every field has a name only; `.svmap`: `c`, `d`, `name`, `b1`, `b2`, `w` and the ladders' three floats have names only (section 21).
- `FL2\0` fields are not read at all (`crates/studio-art/src/legacy/world.rs:149`).

Places where the reader and the writer describe the same bytes differently:
- Portal bytes 532..544: the reader passes over 28..540 and reads a u8 map at 540 and a u16 "faction" at 541 (`crates/studio-art/src/legacy/world.rs:424`); the writer's table has an i32 faction at 532, u16 levels at 536 and 538 and an i32 map at 540 (`crates/studio-art/src/legacy/world_write/layout.rs:157`). The test-only facts module calls the 532..544 fields Episode 8 only (`crates/studio-art/src/legacy/world_facts.rs:22`, `crates/studio-art/src/legacy/world_facts.rs:55`), while the writer's comments say every episode's game reads them (`crates/studio-art/src/legacy/world_write/layout.rs:151`, `crates/studio-art/src/legacy/world_write.rs:365`).
- Placement budget: the reader allows 100,000 rows in each of the seven lists (`crates/studio-art/src/legacy/world.rs:167`); the writer refuses a new place once the seven lists together hold 100,000 (`crates/studio-art/src/legacy/world_write.rs:450`).
- Sounds of a sound zone: the reader allows up to 100,000 (`crates/studio-art/src/legacy/world.rs:503`); the writer adds 1 to 4 (`crates/studio-art/src/legacy/world_write/added_boxes.rs:44`).
- Names: the reader accepts a 256-byte name with no NUL and does not run the asset-name check on placement, MANI or object names (`crates/studio-art/src/legacy/smod.rs:72`, `crates/studio-art/src/legacy/world.rs:229`); the writer takes at most 255 bytes and, for lists with a folder, requires a valid non-empty asset name (`crates/studio-art/src/legacy/world_write.rs:178`).
- A named box's name: the reader and `set_cells` accept any bytes up to the first NUL (`crates/studio-art/src/legacy/world.rs:528`, `crates/studio-art/src/legacy/world_write.rs:296`); `add_named_box` refuses a control character or an empty name (`crates/studio-art/src/legacy/world_write/added_boxes.rs:110`).
