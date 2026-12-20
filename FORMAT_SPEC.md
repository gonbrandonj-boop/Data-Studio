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

The signature is read before the file's name: a file whose first four bytes are `FLD\0`, `FL2\0` or `DUN\0` is a
map whatever it is called (`world.rs`, `signature` and `kind_by`; the format list names it "known by its first
bytes", `crates/studio-formats/src/registry.rs`). Only a file without one of the three is taken by its name. The
smallest real map is `Login2.wld`: 688 bytes, a dungeon naming `DUN_LOGIN_N.dg`, with every count 0 (all four
clients; `world/real_tests.rs`, `world/tests.rs`).

## 3. Field terrain (field only)

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| extent | u32 | 4 | Must be non-zero, even, at most 2048. | `crates/studio-art/src/legacy/world.rs:258` |
| heights | u16 x side x side | 2 x side^2 | `side = extent / 2 + 1`. All heights come first. | `crates/studio-art/src/legacy/world.rs:264`, `crates/studio-art/src/legacy/world.rs:270` |
| materials | u8 x side x side | side^2 | One material (layer slot) index per sample, after all heights. | `crates/studio-art/src/legacy/world.rs:266`, `crates/studio-art/src/legacy/world.rs:276` |
| layer count | count(255, 516) | 4 | Zero is refused. | `crates/studio-art/src/legacy/world.rs:277` |
| layers | layer record x count | 516 each | See below. At least one layer must have a texture. | `crates/studio-art/src/legacy/world.rs:281`, `crates/studio-art/src/legacy/world.rs:303` |
| water | text(256) | 256 | A name; when not empty it must pass the asset-name check (section 19). The game reads the water layout `data/entity/water/<name>` (section 21, `.wtr`); a dungeon's file holds no such name. The writer can change it (section 20). | `crates/studio-art/src/legacy/world.rs:306`, `crates/studio-art/src/legacy/world_write/layout.rs:374`; Episode 6 `Game.exe` 0x45b3ce, 0x5d728e |

Layer record (516 bytes):

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| texture | text(256) | 256 | Detail texture name. Empty = unused slot. The type's comment says it is loaded from `Terrain\detail` with its last three characters replaced by `dds`. | `crates/studio-art/src/legacy/world.rs:282`, `crates/studio-worldfiles/src/world/scene/world.rs:11` |
| tile_size | float | 4 | Must be above 0 when the texture is not empty. The type's comment: world units per detail repeat. | `crates/studio-art/src/legacy/world.rs:284`, `crates/studio-worldfiles/src/world/scene/world.rs:14` |
| associated_reference | text(256) | 256 | Must be empty when the texture is empty. The type's comment: a footstep sound name, no client reader found. | `crates/studio-art/src/legacy/world.rs:290`, `crates/studio-worldfiles/src/world/scene/world.rs:18` |

What the writer stores for a level (`world_write/ground.rs`, `raw_height`): the step `round((y + 200) / 0.02)`,
for a finite `y` from -200 to 1110.7 (steps 0 to 65,535); any other level is refused, not clamped. Steps 0,
10,000 and 15,000 are -200, 0 and 100.

A material above 7 is not written (`world_write/ground.rs`, `DRAWN_SLOTS`): Episode 6's game draws a patch's
slots below 8 and nothing for a higher value (`sub_5DB590` 0x5db5d0, section 21), which leaves a hole in the
ground. One a file already holds is kept as it is. The other episodes' games were not read for this.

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

What Episode 6's `Game.exe` does with these rows (read with a disassembler; the other episodes' games were not read):
LoadWorld reads them at `0x45b5d0`-`0x45b65f` and starts each at once through `0x459350`. A row whose sequence is
past the file's last plays the last; a negative one plays nothing. The rows are not kept: each running effect goes
into a list and a grid of 100-unit cells by its position, so no other part of the file names an effect row by its
place, and a row can be taken out from anywhere (`crates/studio-art/src/legacy/world_write/added.rs:17`). A placed
effect plays once: a system is deleted when its update says it is done (`0x45dd29`-`0x45ddfa`), and goes on only
while its emitters' "goes on after it" is set. On the four test clients, every map's effect rows name a sequence
inside their file and no row is negative (`crates/studio-art/src/legacy/world_write/effects_real_tests.rs`).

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
| angle | f32 | 4 | Row offset 20. The game passes these four bytes over; the studio shows them as the facing it writes there for a new NPC (an f32), and never changes them in a row a file holds. An edit of the row is tied to them all the same: its hash is of the row's whole bytes. | `crates/studio-art/src/legacy/world.rs:561`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:1`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:67` |
| patrol count | count(100,000, 12) | 4 | Refused when not below the header's remaining value. | `crates/studio-art/src/legacy/world.rs:563` |
| patrol points | 12 bytes x count | 12 each | Each a vector (x, y, z), read and shown (`world.rs`, `npcs`). Of Episode 6's map 18, 23 of 54 NPCs hold some. | `crates/studio-art/src/legacy/world.rs:569`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:19` |

Rows repeat while the remaining value is above 0; each row takes `patrol count + 1` from it (`crates/studio-art/src/legacy/world.rs:559`, `crates/studio-art/src/legacy/world.rs:570`).

## 17. Sky, colours, fog (end of file)

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| sky names (field) | text(256) x 3 | 768 | Read here only for a field. Dome, lower cloud sheet, upper cloud sheet: the game loads each from `data/sky/<name>`, draws the first as the dome and the other two as sheets at heights 1000 and 1100 reaching 10,000 each way with the texture repeated 4 times. | `crates/studio-art/src/legacy/world.rs:444`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:88`; Episode 6 `Game.exe` 0x57e133, 0x57e913, 0x57e30c, 0x57e458 |
| colours | vector x 3 | 36 | Three colours, each three floats from 0 to 1 (red, green, blue). The third is the map's fog colour: the game hands it to the fog. The first two are read, and nothing the game draws was found to use them (inferred: no use was found, which is not proof of none). | `crates/studio-art/src/legacy/world.rs:447`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:38`; Episode 6 `Game.exe` 0x45b9cc, 0x57f894 |
| fog_start | float | 4 | Named for where fog starts, in world units. Episode 6's game reads these four bytes into a scratch buffer and never uses them: its fog distances are the player's own option, 150 to 200, 200 to 300 or 200 to 400, linear. Other episodes' games were not read. | `crates/studio-art/src/legacy/world.rs:448`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:112`; Episode 6 `Game.exe` 0x45ba29, 0x40600b |
| fog_end | float | 4 | Named for where fog hides everything. Read into the same scratch buffer as fog_start, and not used. | `crates/studio-art/src/legacy/world.rs:449`; Episode 6 `Game.exe` 0x45ba39 |
| sky names (dungeon) | text(256) x 3 | 768 | Read here for a dungeon, and only when bytes are left: a dungeon's file ends after its fog or holds all three. Of the Episode 6 client's 64 dungeons, 11 hold them and 53 do not. The writer never adds them to a file that has none. A dungeon draws a sky only when the first name is not empty. | `crates/studio-art/src/legacy/world.rs:450`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:98`, `src-tauri/src/legacy/map_edit_water.rs` (`sky_names`) |

Any byte after this is refused by the game's own reading (`world.rs`, `read_wld`: "Unsupported trailing world
environment data"). The studio opens such a file to look at, with the count of bytes left said, and never edits
it (`world.rs`, `loosely`, `read_only`, `trailing`): what the game does with the bytes is not known, and no map is
written whose every byte is not accounted for. For a dungeon, bytes after the fog that do not read as its three
sky names are the tail.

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

Values set in place (`set_cells`, several values of one row as one edit, a value named twice refused; `crates/studio-art/src/legacy/world_write.rs:244`). The columns are those of the writer's tables (`crates/studio-art/src/legacy/world_write/layout.rs:113`): placement rows, MANI rows, effect rows, object rows, music zones, a sound zone's box, ambient sounds, portals (box, turn, faction, levels, map, destination), the nine words of a spawn record, named boxes (box, angle, name, type), NPCs (type, id, position), fog start and end, and the fog colour (the third colour's three floats; `crates/studio-art/src/legacy/world_write/atmosphere.rs:38`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:112`). `cell` reads a value the same way (`crates/studio-art/src/legacy/world_write.rs:126`).

| Edit | What it does | Refuses | Proof |
|---|---|---|---|
| `set_cells` | Writes only the bytes of the named columns. A text with the same content keeps its slot bytes, including what lies after its NUL. | A number outside its type's range or not finite; a text over 255 bytes or holding NUL; a placement row whose file index is outside its names; a placement the scene loader would throw on. | `crates/studio-art/src/legacy/world_write.rs:143`, `crates/studio-art/src/legacy/world_write.rs:296`, `crates/studio-art/src/legacy/world_write.rs:280`, `crates/studio-art/src/legacy/world_write.rs:322` |
| `rename` | Overwrites one 256-byte name slot (name then zeros). Lists: the seven placement name lists, MANI, objects, music, sounds, sky, and a field's water layout name (`crates/studio-art/src/legacy/world_write/layout.rs:237`). | Over 255 bytes; a control character; for a list with a folder, an empty name or one failing the asset-name check. | `crates/studio-art/src/legacy/world_write.rs:383`, `crates/studio-art/src/legacy/world_write.rs:178` |
| `add_place`, `add_places` | Inserts a 40-byte row after the list's last row (placement lists and objects only). A new name goes after the list's last name. Counts are raised. | A list at 10,000 names; 100,000 places summed over the seven placement lists; for objects, a new name whose index a passed-over row already names; a placement the scene loader would throw on (`add_places`: any non-finite or degenerate placement). | `crates/studio-art/src/legacy/world_write.rs:422`, `crates/studio-art/src/legacy/world_write.rs:438`, `crates/studio-art/src/legacy/world_write.rs:450`, `crates/studio-art/src/legacy/world_write.rs:458`, `crates/studio-art/src/legacy/world_write/ground.rs:217` |
| `delete_file` | Cuts every row naming the file (for list 0 also MANI rows whose building is that index). Cuts the name slot only when it is the list's last; otherwise the name stays, unused. | A list that is not a placement list or objects; an index outside the names. | `crates/studio-art/src/legacy/world_write.rs:500` |
| `remove_place` | Cuts one 40-byte row; the name stays. | Lists other than placement lists and objects. | `crates/studio-art/src/legacy/world_write.rs:567` |
| `add_row` | Appends an effect row (40), a music zone (36) or an ambient sound (20), optionally copying another row's other values. A new music or sound name goes after the last name. | Other lists; non-finite place; an effect sequence that is not a number from 0 up; an empty or control-character name. | `crates/studio-art/src/legacy/world_write/added.rs:35` |
| `add_sound_zone`, `add_named_box`, `remove_box` | Appends a sound zone (box, count, i32 indices) or a 548-byte named box (angle 0, bytes 284..540 and 544..548 zero). Removes a sound zone or a named box from any row. | A minimum above its maximum; a sound zone with 0 or more than 4 sounds; an empty name; a control character. | `crates/studio-art/src/legacy/world_write/added_boxes.rs:35`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:100`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:132`, `crates/studio-art/src/legacy/world_write/added_boxes.rs:14` |
| `append_portal`, `remove_last_portal` | Appends a 556-byte row after the last, or cuts the last. No middle remove exists. | Non-finite values; lowest level above highest; a faction outside i32. | `crates/studio-art/src/legacy/world_write/rows.rs:52`, `crates/studio-art/src/legacy/world_write/rows.rs:82`, `crates/studio-art/src/legacy/world_write/rows.rs:131` |
| `append_npc`, `append_npc_row`, `remove_last_npc` | Appends an NPC (24 bytes plus a patrol count of 0, or a whole row with its points) after the last and raises the header by 1 + points; cuts the last. A middle remove (`remove_npc_at`) cuts the row with its points and lowers the header by 1 + points, so every later NPC moves up a row; it is offered only for an edit that names the server map's NPC of the same type and id taken out in the same step (`src-tauri/src/legacy/map_edit_rows.rs`, `remove`), and the page holds the save while the server's map still holds that NPC. | A non-finite angle; a row whose length does not match its patrol count; a header above 100,000. | `crates/studio-art/src/legacy/world_write/rows_npc.rs:50`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:77`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:104`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:122`, `crates/studio-art/src/legacy/world_write/rows_npc.rs:133` |
| `set_heights`, `set_heights_in` | Overwrites u16 heights, all or a box of samples. | A dungeon; a wrong number of heights; a box outside the grid. | `crates/studio-art/src/legacy/world_write/heights.rs:25`, `crates/studio-art/src/legacy/world_write/ground.rs:91` |
| `set_slots_in` | Overwrites material bytes in a box of samples. | A slot whose layer has no texture or does not exist. | `crates/studio-art/src/legacy/world_write/ground.rs:112` |
| `lift_places` | Rewrites the `y` of rows of the placement lists, MANI, effects and objects standing over changed ground. | A dungeon. | `crates/studio-art/src/legacy/world_write/ground.rs:160` |

No edit exists in the files read for: the signature, the extent, the layer count and layer records, the dungeon layout name, the effect file name, section 8's bytes, the 28-byte records, a sound zone's sound indices (shown, not edited: `crates/studio-art/src/legacy/world_write/layout.rs:139`), an NPC's bytes 20..24 and patrol points after it is added (`crates/studio-art/src/legacy/world_write/layout.rs:178`), the first two colours (`crates/studio-art/src/legacy/world_write/atmosphere.rs:6`), spawn group counts (`crates/studio-art/src/legacy/world_write/layout.rs:166`), adding or removing MANI rows other than through `delete_file`, and removing effects, music zones or ambient sounds.

## 21. Other formats

### `.wtr` water layout

Reader: `crates/studio-art/src/legacy/world_extras.rs:21`. A short file is refused. Writer:
`crates/studio-art/src/legacy/water_write.rs` (`with_tile`, `with_color`, `with_interval`, `with_name`,
`with_frame_added`, `without_last_frame`). What the game does with each field is Episode 6 `Game.exe`'s; the
other episodes' games were not read.

| Field | Type | Bytes | Meaning | Proof |
|---|---|---|---|---|
| tile | f32, little-endian | 4 | The size of one repeat of the water's texture. Must be finite and not 0. The game divides three times the map's size by it for the texture coordinate at the water's far corner. | `crates/studio-art/src/legacy/world_extras.rs:23`; `Game.exe` 0x5d706f |
| color | u32 | 4 | The water's colour as 0xAARRGGBB, set on each corner of the quad; the water is blended by its alpha. | `crates/studio-art/src/legacy/world_extras.rs:23`; `Game.exe` 0x5d70e2, 0x5d0688 |
| interval | i32 | 4 | A frame lasts half of this, in milliseconds. | `crates/studio-art/src/legacy/world_extras.rs:23`; `Game.exe` 0x5d71e7, 0x456bd8 |
| count | i32 | 4 | The number of frames. 0 to 0x10000. | `crates/studio-art/src/legacy/world_extras.rs:24` |
| names | 256 bytes x count | 256 each | A frame's texture, taken to the first NUL and loaded from the layout's own folder. The game writes `dds` over a name's last three bytes; so does the value read. An empty name keeps its place. | `crates/studio-art/src/legacy/world_extras.rs:29`; `Game.exe` 0x5d7411, 0x5d6a73 |

Nothing follows the last name: the game reads no more (`Game.exe` 0x5d731a to 0x5d73ee), and none of the 19 layouts
of the four clients read holds another byte (`crates/studio-art/src/legacy/water_write_real_tests.rs`). The reader
does not look past the last name (`crates/studio-art/src/legacy/world_extras.rs:19`); the writer keeps bytes after
it as they are, and checks of every copy it makes that only the bytes of what was set differ (`water_write.rs`,
`kept`).

Where it is: `data/entity/water/<name>`, the name being the field's water name (section 3); in the clients read,
`Entity\Water\` (Episode 8: under `data\`). A layout is often shared: of the 19 layouts, 10 are named by more
than one map, one by 23; 134 fields name a layout and 10 name none.

How the game draws it: one flat quad at height 0, from -2048 to three times the map's size on x and on z
(`Game.exe` 0x5d9d34, 0x5d6fcc, 0x451880), with fog switched off (0x456abe), and not at all in a dungeon. The file
holds no height. The game's shader path for water (its `WATER` video option) was not read.

What the writer changes, each alone and every other byte as it was (`water_write.rs`; run on the 19 layouts of
the four clients, `water_write_real_tests.rs`):

| Change | Bytes | Refuses |
|---|---|---|
| `with_tile` | 0 to 3 | A size that is not finite or lies outside 0.01 to 100,000 (the editor's own bounds: the game checks none). |
| `with_color` | 4 to 7 | Nothing: every u32 is a colour. |
| `with_interval` | 8 to 11 | Nothing in the writer. The map tab refuses 0 and less: what the game does with one is not known. |
| `with_name` | One frame's 256 | A NUL in the name, more than 256 bytes, a frame the layout does not have. The name is written and the rest of its place set to 0; a frame that holds the name already keeps its 256 bytes, with what lies after its NUL. The map tab also leaves a frame alone whose name reads as the one asked for (the game reads the last three characters as `dds`: the real layouts hold `.jpg` names), and refuses a name of all 256 bytes, which leaves no NUL: what the game does with one is not known, and no file holds one. |
| `with_frame_added` | The count, and 256 bytes after the last name | More than 65,536 frames. Bytes after the last name stay after the new one. |
| `without_last_frame` | The count, and the last name's 256 bytes cut | A layout with no frame. |

A file the reader refuses is refused by each. The map tab writes them into a map's own copy of a layout (section
14 of the specification), never into a layout another map names.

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
| colours | i32 x 9 | 36 | Each 0 to 255. The writer names the first three light, the next three fog; the third colour is named unused. | `crates/studio-art/src/legacy/world_extras.rs:97`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:47`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:8` |
| sky names | 4 x (u32 length, bytes) | variable | Each length at most 4096. | `crates/studio-art/src/legacy/world_extras.rs:105` |
| lighting | f32 x 6 | 24 | Each finite, 0 to 100. The writer names the fourth the world light divisor and the fifth the character light divisor; the others are named unused. | `crates/studio-art/src/legacy/world_extras.rs:114`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:59`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:8` |
| weather | u8 | 1 | Non-zero = set. | `crates/studio-art/src/legacy/world_extras.rs:122` |
| transition | i32 | 4 | Milliseconds; negative refused. | `crates/studio-art/src/legacy/world_extras.rs:123` |

The writer edits start, end, light and fog colours, the two divisors, weather and blend time in place; the sky names are not edited because each is stored after its length (`crates/studio-art/src/legacy/world_write/atmosphere.rs:5`, `crates/studio-art/src/legacy/world_write/atmosphere.rs:99`).

### `.mani` motion

Reader: `crates/studio-art/src/legacy/world_extras.rs:50`. One 108-byte record; bytes after it are not read. Fields in file order, with the reader's names; what Episode 6's game does with each is under the table:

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

What Episode 6's `Game.exe` does with a `.mani` (read with a disassembler on 2026-12-19; the other episodes' games
were not read). The loader is `0x5D3030` (20 reads, no counts). A `.wld` MANI row is read at `0x4240E0`; a row whose
building or motion index is -1 is skipped. Every field is used except `unused_11c`, which nothing reads between
`0x5CC690` and `0x5CF000`.

- Time: each frame `dt = ftol(seconds of the frame * 1000 * scale)` milliseconds (`0x454FB7`-`0x454FD3`), handed to
  every moving building, seen or not (`0x423A20`, step `0x5CCF80`). The step adds `dt` to a timer; once the timer
  reaches `interval` it runs exactly one step and sets the timer to 0 (what is over is dropped). Nothing is random.
  So how fast a building moves depends on the frame rate.
- Start (`0x5CC690`, when a motion is given to a row; read again on 2026-12-19, which corrects "every state starts at
  0"): the timer, the three angles and the two pauses are 0; the move's speed is `move_speed`; the swing's step in
  use is `swing_step`; the move's near end is `(0, 0, 0)` and its far end `move_direction * move_distance`, the
  direction as the file has it, not made a unit one.
- Swing: while its pause is over 0 it counts down by `dt`, on step frames only; otherwise the angle grows by the step
  in use, and once `swing_limit <= |angle|` (`0x5CD023`) the step in use changes its sign (it is set from
  `swing_step` again) and the swing waits `swing_pause`.
- Orbit and spin: the angle grows by its step and goes back to 0 once it reaches 360.0 (`0x74EF58`), although the
  angles are used as radians (`fsin`/`fcos`).
- Move: while its pause is over 0 it counts down; otherwise the offset moves by `(far - near) / |far - near| * speed`,
  then `speed *= move_acceleration`. Once `|offset - near| > |far - near|` the offset is put on the far end, the two
  ends change places, the speed goes back to `move_speed` and it waits `move_pause`. It goes to and fro between 0
  and `direction * move_distance`. The division is a plain one: a move switched on with a distance or a direction of
  0 gives no number (NaN) for the offset. The studio draws nothing for such a row and says why this is its own
  choice (below).
- Picture (`0x5CC800`): a rotation is the quaternion `(axis * sin(a/2), cos(a/2))` (`0x5FD0E0`, the half at
  `0x748068`), axis not made a unit one; its matrix (`0x5FCFD0`, the 2 at `0x748428`) has the rows
  `[1-2(yy+zz), 2(xy-wz), 2(xz+wy)]`, `[2(xy+wz), 1-2(xx+zz), 2(yz-wx)]`, `[2(xz-wy), 2(yz+wx), 1-2(xx+yy)]`, the
  transpose of Direct3D's, so with row vectors it turns by `-a`. Swing times spin (`0x578620`, on the identity the
  caller gives at `0x5CD2B0`) turn the model about its own origin. The orbit's offset is `(0, 0, 1)` (`0x7B2C68`)
  turned by the orbit's rotation (`0x5C8960`, a row vector times the matrix: the matrix's last row) times
  `orbit_radius`, plus the move offset when `move_enabled` is not 0; it is added to the row's position before its
  placement matrix is built (`0x567AB0`). The world matrix is the turn times that placement.
- The motion files are read from the folder named by the text `data/entity/mani` in `Game.exe`.
- There is no windmill, waterwheel or flag code and no name is compared: such things are buildings with a MANI row,
  or VANI meshes.

The Episode 6 test client's `Entity\MAni` holds 61 files, all with `interval` 33: 35 spin, 13 move, 9 swing, 5 orbit,
8 none; 3 have an axis that is not a unit one (for example a swing axis of length 1.414).

The studio's preview of it (the 3D map page, "Play animations"): the rule above is `src/features/servermap/anim/maniMotion.ts`
(`started`, `stepped`, `posed`, in 32-bit floats as the game's), one state per MANI row in `anim/moving.ts`, stepped by
the page's frames in whole milliseconds (`anim/frames.ts`, `WholeMs`: the part of a millisecond is owed to the next
frame). In three.js space (z negated) a row's matrix is the placement of position + offset times `Z * turn^T * Z`.
What is the studio's own and not the game's: a frame is never counted longer than 100 ms; nothing moves while the page
is hidden or the Game picture is shown; a row whose motion gives no number is not drawn; a row keeps its state through
an edit while it names the same motion file. The page lists these under "What moves on this map".

### `.vani` and `.ani` playback (Episode 6 `Game.exe`)

- VANI (loader `0x5D4E70`; lists 4 and 5 through `0x451280`, folder `data/entity/vani`): each update adds `dt` to a
  timer; once it reaches the file's frame milliseconds the frame goes on by one (back to 0 after the last) and the
  timer goes to 0. One frame at most per update, no blending between frames. The updates are run for the objects a
  container query returns (`0x5CDE30`): that those off the screen stand still is inferred, not proven.
- ANI (loader `0x5855E0`): the frame grows by `seconds of the frame * 30.0` (`0x439390`, `0x7480D0`); a speed byte
  of the creature picks 15 to 45 instead (where it comes from was not found). A creature's model has 9 clip slots;
  standing still plays slot 6 (`0x43AC3A`), slots 0, 1 and 6 loop (table `0x4396B8`), and after 5 seconds standing,
  half the time, slot 8 plays once. A clip change blends over about a sixth of a second (`0x438760`).

The studio's preview of them on the 3D map page: a vertex model's frames come at once from `legacy_model_frames`
(`src-tauri/src/commands/legacy_models.rs`: little-endian `u32` frames, `i32` milliseconds a frame, `u32` meshes, a
`u32` vertex count for each mesh, then for each frame and mesh the positions and the normals as `f32`; refused for
a file without a mesh, over 4,096 frames, over 96 MiB of answer, or when its frames times its size are over 256 MiB
of reading; a map keeps at most 256 MiB of frames, and a model read after that stands on its first frame and is
listed), counted by `vaniStepped` (`anim/frames.ts`) with one clock for each file, so every copy shows the same frame.
A standing creature's clip comes from `legacy_model_clip_poses` (`src-tauri/src/commands/legacy_stage.rs`: `u32`
poses, `u32` last frame, `u32` frames from one pose to the next, `u32` meshes, the vertex counts, then the poses the
same way; at most 48 poses of a look, fewer for a body of so many vertices that 48 would be over 24 MiB; a map
keeps at most 256 MiB of them and leaves the other looks standing), shown by `poseAt` at 30 frames a second with one
time for all who share a look.

### `.eft` effects (what Episode 6's `Game.exe` does)

Loader `0x58B9B0`. An emitter whose file has no size keys gives every picture the size 0.3 (`0x748344` holds
`9A 99 99 3E`; `0x5906a5`-`0x5906ad`, and the same for meshes at `0x591551`); a picture is drawn half its size to each
side of its middle (`0x58d9b2`). Of the 1,049 `.eft` in the Episode 6 test client's `Effect` folder (18,356
emitters), 35 emitters in 19 files have no size keys. Keys are read at `0x58fd6e`-`0x58fe7e`; emission at
`0x59035x`-`0x59047f` (update `0x591750`, at most 200 pictures an emitter); a random number between a and b is
`a + |b - a| * rand() / 32767` (`0x407F10`); a colour without keys fades with a slope of 1 / lifetime (`0x59072c`);
blends come from the table at `0x75AF2C` (`SRCBLEND` `0x58f1c4`, `DESTBLEND` `0x58f206`). The field the studio calls
`unknown44` is only copied. The studio's preview uses the 0.3 (`crates/studio-worldview/src/effects.rs:28`,
`src/features/effectMath.ts`).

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

What the game itself reads of this file, from Episode 6's `Game.exe` (the other episodes' games and the server's
program were not read). The game opens `Data/World/%d.svmap` for the map it loads (the name's string at 0x74a618, used
at 0x437a20) in the function at 0x4379c0, called from 0x45d9f9, and reads, in file order:

| The game reads | What it does with it | `Game.exe` |
|---|---|---|
| 4 bytes: the size | kept, to step over the walls | 0x437a7e |
| `ceil(size * size / 8)` bytes | stepped over, not looked at | 0x437a96 to 0x437aaa |
| a count, then 12 + 4 + 4 bytes a record | stepped over (the "cell objects") | 0x437af6, 0x437b01, 0x437b0c |
| a count, then 12 bytes a record | stepped over (the "ladders") | 0x437b46 |
| a count of areas | kept | 0x437b59 |
| each area: six floats x0 y0 z0 x1 y1 z1 | kept as a middle and a half size along x and along z, in whole numbers (half of `x1 - x0`, by the float 0.5 at 0x748160); the two heights are read and not used | 0x437bdc |
| each area: a count, then that many records of 4 + 4 bytes | the first 4 bytes of each record are kept in a list of the area, the second 4 are stepped over | 0x437bed, 0x437cc1, 0x437ccc |

It reads nothing after the last area: the NPCs, portals, respawn areas and named areas are not the game's to read.
The object it fills is kept at the world's `+0x14045C` and freed with the map; no code of the game was found that
looks at the kept list afterwards, so this reading proves the file's layout up to the end of the monster areas and
the width of each field in them, and it does not prove what the two numbers of a record mean. What says that the
first is a monster's number and the second a count is measured, not read: of the 1,622 different first numbers in
the 56 server maps of an Episode 6 client 1,620 are rows of that client's monster table, and of the 1,593 in the 98
of an Episode 8 client 1,591 are (`src-tauri/src/legacy/client_map_real_tests.rs:113`, which prints the counts). The
layout of the four lists after the areas rests on the files alone: all 154 read to their last byte with nothing left
over and are written back byte for byte. The file holds no respawn time and no record of a restricted, safe or
fighting zone, and the studio adds none.

Of the same 154 files: 11,828 of the 14,197 monster areas of the first client and 12,998 of the 15,794 of the second
are exactly 2 high (`y1 - y0`), most of the others 7.35 or 2 to the last places, and 133 of the second client's are 0
high; a new area the studio draws is as high as most of its map's (`src/features/servermap/tools/serverRows.ts:80`).

A file to save is let through only when it reads as a server map and is, byte for byte, what the edited map writes
(`crates/studio-tables/src/tables/server_map.rs:483`): one cut short, one with bytes after its last list and one with a byte changed are refused before
anything is written.

Links to the `.wld` that the code states: a new client NPC's bytes 20..24 take the angle of the server NPC's first point (`crates/studio-art/src/legacy/world_write/rows_npc.rs:47`); a client portal's row number is the server's portal request index (`crates/studio-worldfiles/src/world/scene/world.rs:96`). A test-only module pairs client and server portals by row, ladders with object rows by position, and NPCs by type and id; its own header says it decides nothing for the studio (`crates/studio-art/src/legacy/world_facts.rs:1`).

### `.dg` dungeon layout

Named by a dungeon `.wld` (section 4). The world reader does not open it. A separate reader exists at `crates/studio-art/src/legacy/dungeon.rs:1`; its layout is not transcribed here.

Which way its triangles face, measured on the 234 `.DG` of the clients of four episodes and kept as a test (`crates/studio-art/src/legacy/dungeon_floor_real_tests.rs:168`):

- A triangle `a, b, c`, drawn or collision, faces `(b - a) × (c - a)` (`crates/studio-art/src/legacy/dungeon_floor.rs:58`).
- Drawn triangles wind as their stored vertex normals say 7,264,048 times against 43,211.
- Collision that faces up lies on drawn floor (area 12,666,554, against 911 on a drawn ceiling only); collision that faces down lies on drawn ceilings (2,606,178, against 15,023 on a drawn floor only).
- 224 files have collision that can be stood on; the other 10 have none, and their floors can be taken only from what is drawn.

Not known: the game's own limit for a slope that can be walked, and whether it stands a player on collision alone. Neither was read from Game.exe.

### A field's coverage and light textures, and how the game draws its ground

Read from an Episode 6 `Game.exe` (sha256 `59837bdf49f13ad10f371cca0e70f0dc0027cb56f693995a3a3c311a3eb03d3f`, image
base 0x400000, class `SRoamScene`) on 2026-12-19, and from the files of that client. Each line names the function it
was read in; "seen in the files" is a count over the client's archive. Only the draw used on a card with three or
more textures at once (`sub_5D8180`) was read; the two-texture one (`sub_5D89F0`) was not.

**The files.** Beside the map, in the client: `world\Field\<map>\<map>_<rowZ><colX>_A<slot>.dds` and
`world\Field\<map>\<map>_<rowZ><colX>_L.dds`.

| Fact | Proof |
|---|---|
| The tile name is `"%s_%.1d%.1d"`: the map's name, then the outer loop's index and the inner one's. The outer index is the row along z, the inner the column along x (the tile's origin is `x0 = 2 * 512 * col`, `z0 = 2 * 512 * row`). | `sub_5C9300` 0x5c93c0, 0x5c9520 |
| `"%s_L.dds"` is the tile's light texture; `"%s_A%d.dds"` its coverage for slot 0 to 7 (the loop ends at 8 layers). | `sub_5DAB30` 0x5dab5d, 0x5dabb2, 0x5dab96 |
| A coverage file is asked for only when the layer's detail texture loaded; one that is not there is passed over. A light texture that is not there fails the map's load, with a message box. | `sub_5DAB30` 0x5daba4, 0x5dabce, 0x5dab7e; `sub_5C9300` 0x5c944e |
| Tiles a side: the map's extent / 1024. A tile is 513 samples a side (512 cells of 2 units). | `sub_5C9700` 0x5c9722; `sub_5D5B30` |
| Seen in the files: 34 maps of the Episode 6 client have these folders. Read by the coverage reader on the clients of four episodes (4, 5, 6 and 8): every coverage file is 256 by 256, with its smaller levels (87,536 bytes) or without (65,664), in one of two forms, four bits of alpha a texel (284 files of the Episode 6 client) or the interpolated one (254); a file written again with its own alpha is the same bytes. Every slot with a texture has a coverage file on every tile of its field, and the files read as laid out (no flip) agree with the map's slot grid. In the program: a paint at x 1607, z 252 of a 2 by 2 field changed tile `01` (row 0, column 1). A light texture is 1024 by 1024, half a byte a pixel with levels (699,192 bytes) or one byte a pixel without (1,048,704). Maps of extent 1024 have tile `00`; of 2048, `00 01 10 11`. | the client's archive; `coverage_real_tests.rs`; `TEST_RESULTS.md`, 2026-12-19 |

**Which layers a patch draws.** A tile is 32 by 32 patches of 16 cells (32 units).

| Fact | Proof |
|---|---|
| A patch reads the map's material grid at its even samples only (8 by 8 of them: 0, 2, … 14 each way). A value below 8 marks that slot as drawn in the patch; 8 and above mark nothing. | `sub_5DB590` 0x5db5d0 |
| A slot not marked is marked as a fringe when it is found in the two even samples nearest the patch in any of the eight patches around it, across tiles too. A fringe is drawn only while a value of the patch's node is below 200 (what the value is was not read). | `sub_5DB590` 0x5db5fa to 0x5db852; `sub_5DC300` 0x5dc5d9 |
| At load, every material value whose layer has no detail texture is replaced in memory by the first slot that has one. The look-up has 8 entries and is read with the raw value: a value of 8 or more reads past it. | `sub_5C9300` 0x5c9403, 0x5c9481 |

**The draw** (`sub_5D8180`), a tile at a time:

| Fact | Proof |
|---|---|
| Slots are drawn in rising order, 0 to 7, each one that has triangles in the tile and a detail texture. | 0x5d870b to 0x5d8854 |
| The first slot drawn in the tile is opaque (no blend, no alpha test). Every later one is blended by its alpha (source alpha, one less source alpha) and not drawn where its alpha is below 8 of 255. | 0x5d8759, 0x5d87fb, 0x5d83a8 |
| Three textures: 0 the slot's coverage (clamped), 1 the layer's detail texture (repeating), 2 the tile's light texture (clamped). | 0x5d8785, 0x5d87a6, 0x5d85d3 |
| The alpha is the coverage's alpha alone. The colour is (detail + coverage − 0.5) × light: the coverage's own colour is added in (ADDSIGNED), so mid grey (0x80) leaves the detail texture as it is. The switch for this is set to 1 where the scene is made, and nothing else writes it. | 0x5d84c3, 0x5d854e, 0x5d85f6; `sub_5D5A90` 0x5d5aa4 |
| Coverage and light: `u = sample x / 512`, `v = sample z / 512` over the tile, with no flip. Detail: `u = x / tile_size`, `v = z / tile_size` in world units from the tile's own origin. | `sub_5DAC10` 0x5d79f7, 0x5d7a25, 0x5d7a54; `sub_5D9690` 0x5d983e |
| A coverage texture that is not there is drawn as no texture at all. | `STexture::Set` `sub_5D6910` 0x5d6913 |

What follows from these and was not read as such: a texel of a 256 coverage covers two cells (4 units), its middle on an
odd sample; the lowest slot a patch draws must have alpha 255 all over that patch wherever it is not also the
tile's first slot, or the ground has holes there; a writer must never store a material value above 7; a repaint of
coverage must keep its colour blocks, since they tint the ground.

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
- The first two colours at the end of the file: Episode 6's game reads them and no use of them was found (section 17; `crates/studio-art/src/legacy/world_write/atmosphere.rs:6`).
- A terrain layer's associated reference: "no client reader was found" (`crates/studio-worldfiles/src/world/scene/world.rs:18`).
- Material indices are not checked against the layer count; placement, MANI and sound-zone indices are not checked against their name lists (`crates/studio-art/src/legacy/world.rs:276`, `crates/studio-art/src/legacy/world.rs:171`, `crates/studio-art/src/legacy/world.rs:390`, `crates/studio-art/src/legacy/world.rs:504`).
- `.mani`: every field has a name only; `.svmap`: `c`, `d`, `name`, `b1`, `b2`, `w` and the ladders' three floats have names only (section 21).
- `.wld` fog start and end: the Episode 6 game does not use them; whether another episode's game does was not read (section 17).
- The sky: the dome's shape, how the cloud sheets are blended, and whether they move with the eye were not read from the game; the hard-coded sky of four dungeons (maps 39, 40, 60, 81) was reported by one reading and not checked again.
- `FL2\0` fields are not read at all (`crates/studio-art/src/legacy/world.rs:149`).

Places where the reader and the writer describe the same bytes differently:
- Portal bytes 532..544: the reader passes over 28..540 and reads a u8 map at 540 and a u16 "faction" at 541 (`crates/studio-art/src/legacy/world.rs:424`); the writer's table has an i32 faction at 532, u16 levels at 536 and 538 and an i32 map at 540 (`crates/studio-art/src/legacy/world_write/layout.rs:157`). The test-only facts module calls the 532..544 fields Episode 8 only (`crates/studio-art/src/legacy/world_facts.rs:22`, `crates/studio-art/src/legacy/world_facts.rs:55`), while the writer's comments say every episode's game reads them (`crates/studio-art/src/legacy/world_write/layout.rs:151`, `crates/studio-art/src/legacy/world_write.rs:365`).
- Placement budget: the reader allows 100,000 rows in each of the seven lists (`crates/studio-art/src/legacy/world.rs:167`); the writer refuses a new place once the seven lists together hold 100,000 (`crates/studio-art/src/legacy/world_write.rs:450`).
- Sounds of a sound zone: the reader allows up to 100,000 (`crates/studio-art/src/legacy/world.rs:503`); the writer adds 1 to 4 (`crates/studio-art/src/legacy/world_write/added_boxes.rs:44`).
- Names: the reader accepts a 256-byte name with no NUL and does not run the asset-name check on placement, MANI or object names (`crates/studio-art/src/legacy/smod.rs:72`, `crates/studio-art/src/legacy/world.rs:229`); the writer takes at most 255 bytes and, for lists with a folder, requires a valid non-empty asset name (`crates/studio-art/src/legacy/world_write.rs:178`).
- A named box's name: the reader and `set_cells` accept any bytes up to the first NUL (`crates/studio-art/src/legacy/world.rs:528`, `crates/studio-art/src/legacy/world_write.rs:296`); `add_named_box` refuses a control character or an empty name (`crates/studio-art/src/legacy/world_write/added_boxes.rs:110`).
