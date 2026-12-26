# What each format keeps of each field

Written by a test (`crates/studio-tables/src/sdata/tests/coverage.rs`); do not edit by hand. For every kind of
table, in every format the studio reads and writes it in, each field the grid shows was typed into by itself, the
table was saved the way the window saves it, and the file was read again. The tables are made up for the test: this
says what the studio's own reader and writer do. It does not say what the game does with a value.

What a cell of the tables below says:

- **stored**: the file took the value and gave it back.
- **stored, within a limit**: it took a smaller value; the note says why the largest was refused.
- **found by it**: the row is found by this value. It was refused here because the value tried was taken or would
  leave a gap; the note has the refusal. Rows get their numbers when they are made, or by Renumber.
- **no place**: the format has nowhere to keep it. The save is refused with nothing written, and says so.
- **shown only**: the table shows it and does not let it be typed into; the note says where it comes from.
- **-**: the table of that format has no such field.

For every value that was stored the test also holds that: typing it changed no other value of the table, but one
that is the same bytes under another name or one that is only shown (listed under each table); the file read again
held exactly what the table held; in each file no more bytes changed than the value has, in one run; and a table
saved with nothing changed is its file byte for byte. So a byte the studio has no name for stays as it was.

Two more tests stand beside this file. One cuts every one of these files short at each length and turns each byte
over: the reader refuses in words or reads, and never stops. The other does the typing on real clients' own tables,
when a folder of clients is given to it (it is not run without one): the file changes in no more bytes than the
value has, and reads again as typed.

## In numbers

| Table | Format | Fields | Stored | Within a limit | Found by it | No place | Shown only |
|---|---|---|---|---|---|---|---|
| Item.SData | Episode 4 (Item.SData, 81 bytes a record) | 56 | 47 | 3 | 1 | 5 | 0 |
| Item.SData | Episode 5 (Item.SData, 81 bytes a record, as Episode 4's) | 56 | 47 | 3 | 1 | 5 | 0 |
| Item.SData | Episode 6 (Item.SData, 132 bytes a record) | 56 | 51 | 1 | 1 | 3 | 0 |
| Item.SData | Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record) | 56 | 52 | 1 | 1 | 2 | 0 |
| Monster.SData | Episode 4 (Monster.SData, 31 bytes a record) | 21 | 13 | 0 | 0 | 7 | 1 |
| Monster.SData | Episode 5 and Episode 6 (Monster.SData, 31 bytes a record, as Episode 4's) | 21 | 13 | 0 | 0 | 7 | 1 |
| Monster.SData | Episode 8, legacy file (Monster.SData, 36 bytes a record with the colour) | 21 | 13 | 0 | 0 | 7 | 1 |
| Skill.SData | Episode 4 (Skill.SData, 3 levels a skill, 116 bytes a level) | 47 | 38 | 3 | 3 | 3 | 0 |
| Skill.SData | Episode 5 (Skill.SData, 9 levels a skill, 116 bytes a level) | 47 | 38 | 3 | 3 | 3 | 0 |
| Skill.SData | Episode 6 and Episode 8's legacy file (Skill.SData, 15 levels a skill, 138 bytes a level) | 47 | 42 | 1 | 3 | 1 | 0 |
| NpcSkill.SData | Episode 4 (NpcSkill.SData, 3 levels a skill, 116 bytes a level) | 47 | 38 | 3 | 3 | 3 | 0 |
| NpcSkill.SData | Episode 5 (NpcSkill.SData, 9 levels a skill, 116 bytes a level) | 47 | 38 | 3 | 3 | 3 | 0 |
| NpcSkill.SData | Episode 6 and Episode 8's legacy file (NpcSkill.SData, 15 levels a skill, 138 bytes a level) | 47 | 42 | 1 | 3 | 1 | 0 |
| NpcQuest.SData | Episode 4 (NpcQuest.SData, 3 results a quest) | 80 | 70 | 0 | 3 | 4 | 3 |
| NpcQuest.SData | Episode 5 (NpcQuest.SData, 3 results a quest) | 80 | 70 | 0 | 3 | 4 | 3 |
| NpcQuest.SData | Episode 6 (NpcQuest.SData, 6 results a quest) | 80 | 73 | 0 | 3 | 1 | 3 |
| Cash.SData | Episode 4 (Cash.SData) | 9 | 9 | 0 | 0 | 0 | 0 |
| Cash.SData | Episode 5, Episode 6 and Episode 8's legacy file (Cash.SData, as Episode 4's, encrypted) | 9 | 9 | 0 | 0 | 0 | 0 |
| SetItem.SData | Episode 6 and Episode 8's legacy file (SetItem.SData, encrypted) | 6 | 5 | 0 | 0 | 1 | 0 |
| KillStatus.SData | Episode 4, Episode 5, Episode 6, Episode 8's legacy file and Episode 8's BinarySData (KillStatus.SData) | 4 | 1 | 2 | 0 | 1 | 0 |
| GuildHouse.SData | Episode 5, Episode 6 and Episode 8's legacy file (GuildHouse.SData) | 15 | 15 | 0 | 0 | 0 | 0 |
| DualLayerClothes.SData | Episode 6 and Episode 8's legacy file (DualLayerClothes.SData, 14 bytes a record, encrypted) | 2 | 2 | 0 | 0 | 0 | 0 |
| PriestTalk.SData | Episode 4, Episode 5, Episode 6 and Episode 8's legacy file (PriestTalk.SData) | 4 | 3 | 0 | 0 | 0 | 1 |
| monsterEx.SData | Without a colour (monsterEx.SData, 168 bytes a monster, Episode 4 to 6) | 93 | 88 | 0 | 0 | 4 | 1 |
| monsterEx.SData | With a colour (monsterEx.SData, 173 bytes a monster, Episode 8) | 93 | 92 | 0 | 0 | 0 | 1 |
| Item.SData | Episode 8, BinarySData (DBItemData with its six text files) | 56 | 51 | 1 | 3 | 1 | 0 |
| Monster.SData | Episode 8, BinarySData (DBMonsterData with its six text files) | 21 | 13 | 0 | 0 | 7 | 1 |
| Skill.SData | Episode 8, BinarySData (DBSkillData with its six text files) | 47 | 42 | 1 | 3 | 1 | 0 |
| NpcSkill.SData | Episode 8, BinarySData (DBNpcSkillData with its six text files) | 47 | 42 | 1 | 3 | 1 | 0 |
| Cash.SData | Episode 8, BinarySData (DBItemSellData with its six text files) | 9 | 9 | 0 | 0 | 0 | 0 |
| SetItem.SData | Episode 8, BinarySData (DBSetItemData with its six text files) | 6 | 5 | 0 | 0 | 1 | 0 |
| DualLayerClothes.SData | Episode 8, BinarySData (DBDualLayerClothesData) | 2 | 2 | 0 | 0 | 0 | 0 |
| DBTransformModelData | Episode 8, BinarySData (no older client has this table) | 2 | 2 | 0 | 0 | 0 | 0 |
| DBTransformWeaponModelData | Episode 8, BinarySData (no older client has this table) | 3 | 3 | 0 | 0 | 0 | 0 |
| DBSigilData | Episode 8, BinarySData (no older client has this table) | 5 | 2 | 3 | 0 | 0 | 0 |
| DBSigilEffectData | Episode 8, BinarySData (no older client has this table) | 13 | 7 | 5 | 0 | 1 | 0 |
| DBWeaponSkinData | Episode 8, BinarySData (no older client has this table) | 4 | 1 | 3 | 0 | 0 | 0 |
| NpcQuest.SData | Episode 8 (NpcQuest.SData with a text file for each language) | 80 | 73 | 0 | 3 | 1 | 3 |
| KillStatus.SData | Episode 8, BinarySData (KillStatus.SData, under that episode's rules) | 4 | 1 | 2 | 0 | 1 | 0 |

No file was made where a client has no such table:

- SetItem.SData: Episode 4's client has no SetItem.SData
- SetItem.SData: Episode 5's client has no SetItem.SData
- GuildHouse.SData: Episode 4's client has no GuildHouse.SData
- DualLayerClothes.SData: Episode 4's client has no DualLayerClothes.SData
- DualLayerClothes.SData: Episode 5's client has no DualLayerClothes.SData

## Item.SData

- **A**: Episode 4 (Item.SData, 81 bytes a record), read from `Item.SData`
- **B**: Episode 5 (Item.SData, 81 bytes a record, as Episode 4's), read from `Item.SData`
- **C**: Episode 6 (Item.SData, 132 bytes a record), read from `Item.SData`
- **D**: Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record), read from `Item.SData`
- **E**: Episode 8, BinarySData (DBItemData with its six text files), read from `DBItemData.SData and DBItemText_USA.SData`

| Field | Type | A | B | C | D | E |
|---|---|---|---|---|---|---|
| `items.type` | ubyte | stored | stored | stored | stored | stored |
| `items.type_id` | ubyte | stored | stored | stored | stored | stored |
| `items.item_id` | uint | found by it [1] | found by it [1] | found by it [1] | found by it [1] | found by it [1] |
| `items.key` | ushort | stored | stored | stored | stored | stored |
| `items.model` | ubyte | stored | stored | stored | stored | stored |
| `items.name` | string | stored | stored | stored | stored | stored |
| `items.attack_range` | ushort | stored, within a limit [2] | stored, within a limit [2] | stored | stored | stored |
| `items.icon` | ubyte | stored | stored | stored | stored | stored |
| `items.stroke` | ubyte | stored | stored | stored | stored | stored |
| `items.special` | ubyte | stored | stored | stored | stored | stored |
| `items.required_level` | ushort | stored | stored | stored | stored | stored |
| `items.family` | ubyte | stored | stored | stored | stored | stored |
| `items.jobs` | [ubyte] | stored | stored | stored | stored | stored |
| `items.mode` | ubyte | stored | stored | stored | stored | stored |
| `items.quality` | ushort | stored | stored | stored | stored | stored |
| `items.stack_maximum` | ubyte | stored | stored | stored | stored | stored |
| `items.word24` | ushort | stored | stored | no place [3] | stored | stored |
| `items.record26` | ubyte | stored | stored | stored | stored | stored |
| `items.record69` | ubyte | no place [4] | no place [4] | stored | stored | stored |
| `items.record5c` | uint | no place [5] | no place [5] | stored | stored | stored |
| `items.record50` | uint | stored | stored | stored | stored | stored |
| `items.record08` | ubyte | stored | stored | stored | stored | found by it [6] |
| `items.record4c` | uint | stored | stored | stored | stored | stored |
| `items.slots` | ubyte | stored | stored | stored | stored | stored |
| `items.weapon_effect` | ushort | stored | stored | stored | stored | stored |
| `items.record16` | ushort | stored | stored | stored | stored | stored |
| `items.record1c` | ushort | stored | stored | stored | stored | stored |
| `items.record1e` | ushort | stored | stored | stored | stored | stored |
| `items.record20` | uint | stored, within a limit [7] | stored, within a limit [7] | stored | stored | stored |
| `items.record27` | ubyte | stored | stored | stored | stored | stored |
| `items.record2a` | ubyte | stored | stored | stored | stored | stored |
| `items.record54` | ushort | stored | stored | stored | stored | stored |
| `items.record18` | ushort | stored | stored | stored | stored | stored |
| `items.restore` | [ushort] | stored | stored | stored | stored | stored |
| `items.attack` | ushort | stored | stored | stored | stored | stored |
| `items.attack_spread` | ushort | stored | stored | stored | stored | stored |
| `items.defense` | ushort | stored | stored | stored | stored | stored |
| `items.resistance` | ushort | stored | stored | stored | stored | stored |
| `items.str` | ushort | stored | stored | stored | stored | stored |
| `items.dex` | ushort | stored | stored | stored | stored | stored |
| `items.rec` | ushort | stored | stored | stored | stored | stored |
| `items.int` | ushort | stored | stored | stored | stored | stored |
| `items.wis` | ushort | stored | stored | stored | stored | stored |
| `items.luc` | ushort | stored | stored | stored | stored | stored |
| `items.absorption` | ubyte | stored | stored | stored | stored | stored |
| `items.move_speed` | ubyte | stored | stored | stored | stored | stored |
| `items.element` | ubyte | stored | stored | stored | stored | stored |
| `items.set_id` | ushort | stored | stored | stored | stored | stored |
| `items.random_stats` | ubyte | stored | stored | stored | stored | stored |
| `items.arg10` | uint | no place [8] | no place [8] | stored | stored | stored |
| `items.record09` | ubyte | stored | stored | stored | stored | found by it [9] |
| `items.name_text` | [ubyte] | stored | stored | stored | stored | stored |
| `items.description` | [ubyte] | stored | stored | stored | stored | stored |
| `items.fixed_record[]` | ubyte | stored, within a limit [10] | stored, within a limit [10] | stored, within a limit [11] | stored, within a limit [11] | stored, within a limit [12] |
| `items.record_a8` | int | no place [13] | no place [13] | no place [13] | no place [13] | no place [14] |
| `items.cast_time` | uint | no place [15] | no place [15] | no place [15] | no place [15] | stored |

1. the table cannot be saved: items: key 259 is used by rows 1 and 2; the client rejects the table
2. item 1:2: attack_range is 21845, and an Episode 5.4 record holds at most 255 there, so nothing was saved
3. Item.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record, item 1:2 word24. Undo them, or use Save in another format
4. item 1:2: record69 is 1, and an Episode 5.4 record has no place for it, so nothing was saved
5. item 1:2: record5c is 1, and an Episode 5.4 record has no place for it, so nothing was saved
6. DBItemData.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record, item 1:2 record08. Undo them, or use Save in another format
7. item 1:2: record20 is 1431655765, and an Episode 5.4 record holds at most 65535 there, so nothing was saved
8. item 1:2: arg10 is not 0 (byte 114 of its record is 1), and an Episode 5.4 record has no place for it, so nothing was saved
9. DBItemData.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record, item 1:2 record09. Undo them, or use Save in another format
10. 28 of its 134 bytes were stored when typed into as bytes. Each of the others is held by a value with a name and is typed into there, or has no place in this format: Item.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record. Undo them, or use Save in another format
11. 73 of its 134 bytes were stored when typed into as bytes. Each of the others is held by a value with a name and is typed into there, or has no place in this format: Item.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record. Undo them, or use Save in another format
12. 71 of its 134 bytes were stored when typed into as bytes. Each of the others is held by a value with a name and is typed into there, or has no place in this format: DBItemData.SData cannot hold these values, so nothing was saved: item 1:2 fixed_record. Undo them, or use Save in another format
13. Item.SData cannot hold these values, so nothing was saved: item 1:2 record_a8. Undo them, or use Save in another format
14. DBItemData.SData cannot hold these values, so nothing was saved: item 1:2 record_a8. Undo them, or use Save in another format
15. Item.SData cannot hold these values, so nothing was saved: item 1:2 cast_time. Undo them, or use Save in another format

Typed into, these change another value with them:

- `items.fixed_record[]`: `items.absorption`, `items.arg10`, `items.attack`, `items.attack_spread`, `items.defense`, `items.dex`, `items.element`, `items.int`, `items.luc`, `items.move_speed`, `items.random_stats`, `items.rec`, `items.resistance`, `items.set_id`, `items.str`, `items.wis`
- `items.item_id`: `items.key`, `items.record08`, `items.record09`, `items.type`, `items.type_id`
- `items.key`: `items.item_id`, `items.record08`, `items.record09`, `items.type`, `items.type_id`
- `items.name`: `items.name_text`
- `items.name_text`: `items.name`
- `items.record18`: `items.stroke`
- `items.stroke`: `items.record18`
- `items.type`: `items.item_id`, `items.key`, `items.record08`
- `items.type_id`: `items.item_id`, `items.key`, `items.record08`, `items.record09`

Every value of an item's record also stands in `items.fixed_record[]`, the record as its bytes: a value typed into changes its bytes there, and nothing else of them.

## Monster.SData

- **A**: Episode 4 (Monster.SData, 31 bytes a record), read from `Monster.SData`
- **B**: Episode 5 and Episode 6 (Monster.SData, 31 bytes a record, as Episode 4's), read from `Monster.SData`
- **C**: Episode 8, legacy file (Monster.SData, 36 bytes a record with the colour), read from `Monster.SData`
- **D**: Episode 8, BinarySData (DBMonsterData with its six text files), read from `DBMonsterData.SData and DBMonsterText_USA.SData`

| Field | Type | A | B | C | D |
|---|---|---|---|---|---|
| `monsters.mob_id` | uint | shown only [1] | shown only [1] | shown only [1] | shown only [1] |
| `monsters.model` | ushort | stored | stored | stored | stored |
| `monsters.level` | ushort | stored | stored | stored | stored |
| `monsters.movement_speed` | ubyte | stored | stored | stored | stored |
| `monsters.element` | ubyte | stored | stored | stored | stored |
| `monsters.walk_milliseconds` | uint | stored | stored | stored | stored |
| `monsters.run_milliseconds` | uint | stored | stored | stored | stored |
| `monsters.walk_distance` | ubyte | stored | stored | stored | stored |
| `monsters.run_distance` | ubyte | stored | stored | stored | stored |
| `monsters.display_name` | string | stored | stored | stored | stored |
| `monsters.source_size` | ubyte | stored | stored | stored | stored |
| `monsters.classification` | ubyte | no place [2] | no place [2] | no place [2] | no place [3] |
| `monsters.attack_kinds` | ubyte | stored | stored | stored | stored |
| `monsters.second_attack_kinds` | ubyte | stored | stored | stored | stored |
| `monsters.third_attack_kinds` | ubyte | stored | stored | stored | stored |
| `monsters.functional_pet` | bool | no place [4] | no place [4] | no place [4] | no place [5] |
| `monsters.dyeing_size` | float | no place [6] | no place [6] | no place [6] | no place [7] |
| `monsters.point_shop_size` | float | no place [8] | no place [8] | no place [8] | no place [9] |
| `monsters.particle_effect_size` | float | no place [10] | no place [10] | no place [10] | no place [11] |
| `monsters.effect_height_3d` | float | no place [12] | no place [12] | no place [12] | no place [13] |
| `monsters.effect_size_3d` | float | no place [14] | no place [14] | no place [14] | no place [15] |

1. the server's MobID: the monster's place in the table, so it cannot be changed
2. Monster.SData cannot hold these values, so nothing was saved: monsters[1] classification. Undo them, or use Save in another format
3. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] classification. Undo them, or use Save in another format
4. Monster.SData cannot hold these values, so nothing was saved: monsters[1] functional_pet. Undo them, or use Save in another format
5. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] functional_pet. Undo them, or use Save in another format
6. Monster.SData cannot hold these values, so nothing was saved: monsters[1] dyeing_size. Undo them, or use Save in another format
7. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] dyeing_size. Undo them, or use Save in another format
8. Monster.SData cannot hold these values, so nothing was saved: monsters[1] point_shop_size. Undo them, or use Save in another format
9. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] point_shop_size. Undo them, or use Save in another format
10. Monster.SData cannot hold these values, so nothing was saved: monsters[1] particle_effect_size. Undo them, or use Save in another format
11. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] particle_effect_size. Undo them, or use Save in another format
12. Monster.SData cannot hold these values, so nothing was saved: monsters[1] effect_height_3d. Undo them, or use Save in another format
13. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] effect_height_3d. Undo them, or use Save in another format
14. Monster.SData cannot hold these values, so nothing was saved: monsters[1] effect_size_3d. Undo them, or use Save in another format
15. DBMonsterData.SData cannot hold these values, so nothing was saved: monsters[1] effect_size_3d. Undo them, or use Save in another format

## Skill.SData

- **A**: Episode 4 (Skill.SData, 3 levels a skill, 116 bytes a level), read from `Skill.SData`
- **B**: Episode 5 (Skill.SData, 9 levels a skill, 116 bytes a level), read from `Skill.SData`
- **C**: Episode 6 and Episode 8's legacy file (Skill.SData, 15 levels a skill, 138 bytes a level), read from `Skill.SData`
- **D**: Episode 8, BinarySData (DBSkillData with its six text files), read from `DBSkillData.SData and DBSkillText_USA.SData`

| Field | Type | A | B | C | D |
|---|---|---|---|---|---|
| `skills.id` | ushort | found by it [1] | found by it [1] | found by it [1] | found by it [1] |
| `skills.levels.id` | ushort | found by it [2] | found by it [2] | found by it [2] | found by it [3] |
| `skills.levels.level` | ubyte | found by it [4] | found by it [4] | found by it [4] | found by it [5] |
| `skills.levels.name` | [ubyte] | stored | stored | stored | stored |
| `skills.levels.description` | [ubyte] | stored | stored | stored | stored |
| `skills.levels.record_level` | ubyte | stored | stored | stored | no place [6] |
| `skills.levels.icon` | ushort | stored | stored | stored | stored |
| `skills.levels.animation_selector` | ubyte | stored | stored | stored | stored |
| `skills.levels.unknown04` | ushort | stored | stored | stored | stored |
| `skills.levels.unknown06` | ubyte | no place [7] | no place [7] | stored | stored |
| `skills.levels.unknown07` | ushort | no place [8] | no place [8] | stored | stored |
| `skills.levels.required_character_level` | ushort | stored | stored | stored | stored |
| `skills.levels.race_faction_selector` | ubyte | stored | stored | stored | stored |
| `skills.levels.job_flags` | [ubyte] | stored | stored | stored | stored |
| `skills.levels.required_grow_mode` | ubyte | stored | stored | stored | stored |
| `skills.levels.learn_cost` | ubyte | stored | stored | stored | stored |
| `skills.levels.type_show` | ubyte | stored | stored | stored | stored |
| `skills.levels.type_attack` | ubyte | stored | stored | stored | stored |
| `skills.levels.type_effect` | ubyte | stored | stored | stored | stored |
| `skills.levels.type_detail` | ushort | stored, within a limit [9] | stored, within a limit [9] | stored, within a limit [9] | stored, within a limit [9] |
| `skills.levels.weapon_eligibility` | [ubyte] | stored | stored | stored | stored |
| `skills.levels.sp_cost` | ushort | stored | stored | stored | stored |
| `skills.levels.mp_cost` | ushort | stored | stored | stored | stored |
| `skills.levels.ready_time` | ubyte | stored | stored | stored | stored |
| `skills.levels.reset_time` | ushort | stored | stored | stored | stored |
| `skills.levels.attack_range` | ubyte | stored | stored | stored | stored |
| `skills.levels.status_type` | ubyte | stored | stored | stored | stored |
| `skills.levels.attribute` | ubyte | stored | stored | stored | stored |
| `skills.levels.disable_related` | ushort | stored | stored | stored | stored |
| `skills.levels.previous_skill_id` | ushort | stored | stored | stored | stored |
| `skills.levels.success_type` | ubyte | stored | stored | stored | stored |
| `skills.levels.success_value` | ubyte | stored | stored | stored | stored |
| `skills.levels.target_type` | ubyte | stored | stored | stored | stored |
| `skills.levels.apply_range` | ubyte | stored | stored | stored | stored |
| `skills.levels.multi_attack` | ubyte | stored | stored | stored | stored |
| `skills.levels.keep_time` | ushort | stored | stored | stored | stored |
| `skills.levels.weapon1` | ubyte | stored | stored | stored | stored |
| `skills.levels.weapon2` | ubyte | stored | stored | stored | stored |
| `skills.levels.weapon_value` | ubyte | stored | stored | stored | stored |
| `skills.levels.bag` | ubyte | stored | stored | stored | stored |
| `skills.levels.aggro` | ushort | stored | stored | stored | stored |
| `skills.levels.ability_types` | [ubyte] | stored, within a limit [10] | stored, within a limit [10] | stored | stored |
| `skills.levels.ability_values` | [ushort] | stored, within a limit [11] | stored, within a limit [11] | stored | stored |
| `skills.levels.fix_range` | ubyte | stored | stored | stored | stored |
| `skills.levels.change_type` | ushort | stored | stored | stored | stored |
| `skills.levels.change_level` | ushort | stored | stored | stored | stored |
| `skills.levels.tactic_zone_bound` | ubyte | no place [12] | no place [12] | no place [12] | stored |

1. skills: skill 3 is listed twice
2. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] id. Undo them, or use Save in another format
3. DBSkillData.SData cannot hold these values, so nothing was saved: skills[1] levels[1] id. Undo them, or use Save in another format
4. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] level. Undo them, or use Save in another format
5. DBSkillData.SData cannot hold these values, so nothing was saved: skills[1] levels[1] level. Undo them, or use Save in another format
6. DBSkillData.SData cannot hold these values, so nothing was saved: skills[1] levels[1] record_level. Undo them, or use Save in another format
7. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] unknown06. Undo them, or use Save in another format
8. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] unknown07. Undo them, or use Save in another format
9. skills: skill 2, level 2: type detail 21845 is over 999, and the client reads 845 from the SData
10. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] ability_types. Undo them, or use Save in another format
11. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] ability_values. Undo them, or use Save in another format
12. Skill.SData cannot hold these values, so nothing was saved: skills[1] levels[1] tactic_zone_bound. Undo them, or use Save in another format

The row also shows 43 values of a row of one of its lists (`skills.levels[0].ability_types` and the like): they are changed in that row, and are not listed again.

## NpcSkill.SData

- **A**: Episode 4 (NpcSkill.SData, 3 levels a skill, 116 bytes a level), read from `NpcSkill.SData`
- **B**: Episode 5 (NpcSkill.SData, 9 levels a skill, 116 bytes a level), read from `NpcSkill.SData`
- **C**: Episode 6 and Episode 8's legacy file (NpcSkill.SData, 15 levels a skill, 138 bytes a level), read from `NpcSkill.SData`
- **D**: Episode 8, BinarySData (DBNpcSkillData with its six text files), read from `DBNpcSkillData.SData and DBNpcSkillText_USA.SData`

| Field | Type | A | B | C | D |
|---|---|---|---|---|---|
| `npc_skills.id` | ushort | found by it [1] | found by it [1] | found by it [1] | found by it [1] |
| `npc_skills.levels.id` | ushort | found by it [2] | found by it [2] | found by it [2] | found by it [3] |
| `npc_skills.levels.level` | ubyte | found by it [4] | found by it [4] | found by it [4] | found by it [5] |
| `npc_skills.levels.name` | [ubyte] | stored | stored | stored | stored |
| `npc_skills.levels.description` | [ubyte] | stored | stored | stored | stored |
| `npc_skills.levels.record_level` | ubyte | stored | stored | stored | no place [6] |
| `npc_skills.levels.icon` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.animation_selector` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.unknown04` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.unknown06` | ubyte | no place [7] | no place [7] | stored | stored |
| `npc_skills.levels.unknown07` | ushort | no place [8] | no place [8] | stored | stored |
| `npc_skills.levels.required_character_level` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.race_faction_selector` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.job_flags` | [ubyte] | stored | stored | stored | stored |
| `npc_skills.levels.required_grow_mode` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.learn_cost` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.type_show` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.type_attack` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.type_effect` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.type_detail` | ushort | stored, within a limit [9] | stored, within a limit [9] | stored, within a limit [9] | stored, within a limit [9] |
| `npc_skills.levels.weapon_eligibility` | [ubyte] | stored | stored | stored | stored |
| `npc_skills.levels.sp_cost` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.mp_cost` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.ready_time` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.reset_time` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.attack_range` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.status_type` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.attribute` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.disable_related` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.previous_skill_id` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.success_type` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.success_value` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.target_type` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.apply_range` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.multi_attack` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.keep_time` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.weapon1` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.weapon2` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.weapon_value` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.bag` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.aggro` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.ability_types` | [ubyte] | stored, within a limit [10] | stored, within a limit [10] | stored | stored |
| `npc_skills.levels.ability_values` | [ushort] | stored, within a limit [11] | stored, within a limit [11] | stored | stored |
| `npc_skills.levels.fix_range` | ubyte | stored | stored | stored | stored |
| `npc_skills.levels.change_type` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.change_level` | ushort | stored | stored | stored | stored |
| `npc_skills.levels.tactic_zone_bound` | ubyte | no place [12] | no place [12] | no place [12] | stored |

1. NPC skills: skill 3 is listed twice
2. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] id. Undo them, or use Save in another format
3. DBNpcSkillData.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] id. Undo them, or use Save in another format
4. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] level. Undo them, or use Save in another format
5. DBNpcSkillData.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] level. Undo them, or use Save in another format
6. DBNpcSkillData.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] record_level. Undo them, or use Save in another format
7. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] unknown06. Undo them, or use Save in another format
8. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] unknown07. Undo them, or use Save in another format
9. NPC skills: skill 2, level 2: type detail 21845 is over 999, and the client reads 845 from the SData
10. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] ability_types. Undo them, or use Save in another format
11. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] ability_values. Undo them, or use Save in another format
12. NpcSkill.SData cannot hold these values, so nothing was saved: npc_skills[1] levels[1] tactic_zone_bound. Undo them, or use Save in another format

The row also shows 43 values of a row of one of its lists (`npc_skills.levels[0].ability_types` and the like): they are changed in that row, and are not listed again.

## NpcQuest.SData

- **A**: Episode 4 (NpcQuest.SData, 3 results a quest), read from `NpcQuest.SData`
- **B**: Episode 5 (NpcQuest.SData, 3 results a quest), read from `NpcQuest.SData`
- **C**: Episode 6 (NpcQuest.SData, 6 results a quest), read from `NpcQuest.SData`
- **D**: Episode 8 (NpcQuest.SData with a text file for each language), read from `NpcQuest.SData and NpcQuestTrans_USA.SData`

| Field | Type | A | B | C | D |
|---|---|---|---|---|---|
| `npcs.key` | uint | found by it [1] | found by it [1] | found by it [1] | found by it [1] |
| `npcs.type` | ubyte | found by it [2] | found by it [2] | found by it [2] | found by it [2] |
| `npcs.template_id` | ushort | found by it [3] | found by it [3] | found by it [3] | found by it [3] |
| `npcs.merchant_subtype` | ubyte | stored | stored | stored | stored |
| `npcs.model` | int | stored | stored | stored | stored |
| `npcs.movement_distance` | int | stored | stored | stored | stored |
| `npcs.movement_timing` | int | stored | stored | stored | stored |
| `npcs.country` | int | stored | stored | stored | stored |
| `npcs.name` | string | stored | stored | stored | stored |
| `npcs.greeting` | string | stored | stored | stored | stored |
| `npcs.shop_items.type` | ubyte | stored | stored | stored | stored |
| `npcs.shop_items.type_id` | ubyte | stored | stored | stored | stored |
| `npcs.shop_items_count` | uint | shown only [4] | shown only [4] | shown only [4] | shown only [4] |
| `npcs.start_quests` | [ushort] | stored | stored | stored | stored |
| `npcs.start_quests_count` | uint | shown only [5] | shown only [5] | shown only [5] | shown only [5] |
| `npcs.end_quests` | [ushort] | stored | stored | stored | stored |
| `npcs.end_quests_count` | uint | shown only [6] | shown only [6] | shown only [6] | shown only [6] |
| `item_links.key` | ushort | stored | stored | stored | stored |
| `item_links.start_quests` | [ushort] | stored | stored | stored | stored |
| `item_links.end_quests` | [ushort] | stored | stored | stored | stored |
| `quests.id` | ushort | stored | stored | stored | stored |
| `quests.name` | string | stored | stored | stored | stored |
| `quests.description` | string | stored | stored | stored | stored |
| `quests.minimum_level` | ushort | stored | stored | stored | stored |
| `quests.maximum_level` | ushort | stored | stored | stored | stored |
| `quests.faction` | ubyte | stored | stored | stored | stored |
| `quests.growth` | ubyte | stored | stored | stored | stored |
| `quests.male_allowed` | ubyte | stored | stored | stored | stored |
| `quests.female_allowed` | ubyte | stored | stored | stored | stored |
| `quests.job_allowed` | [ubyte] | stored | stored | stored | stored |
| `quests.hg` | ushort | stored | stored | stored | stored |
| `quests.vg` | short | stored | stored | stored | stored |
| `quests.cg` | ubyte | stored | stored | stored | stored |
| `quests.og` | ubyte | stored | stored | stored | stored |
| `quests.ig` | ubyte | stored | stored | stored | stored |
| `quests.previous_quest_id` | ushort | stored | stored | stored | stored |
| `quests.party_flags` | [ubyte] | stored | stored | stored | stored |
| `quests.minimum_time` | uint | stored | stored | stored | stored |
| `quests.time` | uint | stored | stored | stored | stored |
| `quests.start_time` | uint | stored | stored | stored | stored |
| `quests.keep_time` | uint | stored | stored | stored | stored |
| `quests.receive_time` | uint | stored | stored | stored | stored |
| `quests.start_type` | ubyte | stored | stored | stored | stored |
| `quests.start_npc_type` | ubyte | stored | stored | stored | stored |
| `quests.start_npc_template_id` | ushort | stored | stored | stored | stored |
| `quests.start_item_type` | ubyte | stored | stored | stored | stored |
| `quests.start_item_type_id` | ubyte | stored | stored | stored | stored |
| `quests.start_items.type` | ubyte | stored | stored | stored | stored |
| `quests.start_items.type_id` | ubyte | stored | stored | stored | stored |
| `quests.start_items.count` | ubyte | stored | stored | stored | stored |
| `quests.end_type` | ubyte | stored | stored | stored | stored |
| `quests.end_npc_type` | ubyte | stored | stored | stored | stored |
| `quests.end_npc_template_id` | ushort | stored | stored | stored | stored |
| `quests.required_items.type` | ubyte | stored | stored | stored | stored |
| `quests.required_items.type_id` | ubyte | stored | stored | stored | stored |
| `quests.required_items.count` | ubyte | stored | stored | stored | stored |
| `quests.pvp_kills` | ubyte | stored | stored | stored | stored |
| `quests.required_mob_id1` | ushort | stored | stored | stored | stored |
| `quests.required_mob_count1` | ubyte | stored | stored | stored | stored |
| `quests.required_mob_id2` | ushort | stored | stored | stored | stored |
| `quests.required_mob_count2` | ubyte | stored | stored | stored | stored |
| `quests.result_type` | ubyte | stored | stored | stored | stored |
| `quests.result_user_select` | ubyte | stored | stored | stored | stored |
| `quests.results.need_mob_id` | ushort | stored | stored | stored | stored |
| `quests.results.need_mob_count` | ubyte | stored | stored | stored | stored |
| `quests.results.need_item_id` | ubyte | stored | stored | stored | stored |
| `quests.results.need_item_count` | ubyte | stored | stored | stored | stored |
| `quests.results.need_time` | uint | stored | stored | stored | stored |
| `quests.results.need_hg` | ushort | stored | stored | stored | stored |
| `quests.results.need_vg` | short | stored | stored | stored | stored |
| `quests.results.need_og` | ubyte | stored | stored | stored | stored |
| `quests.results.experience` | uint | stored | stored | stored | stored |
| `quests.results.gold` | uint | stored | stored | stored | stored |
| `quests.results.reward_items.type` | ubyte | no place [7] | no place [7] | stored | stored |
| `quests.results.reward_items.type_id` | ubyte | no place [7] | no place [7] | stored | stored |
| `quests.results.reward_items.count` | ubyte | no place [7] | no place [7] | stored | stored |
| `quests.results.next_quest_id` | ushort | stored | stored | stored | stored |
| `quests.results.response` | string | stored | stored | stored | stored |
| `quests.npc_texts[]` | string | stored | stored | stored | stored |
| `partial_reason` | value | no place [8] | no place [8] | no place [8] | no place [8] |

1. This would leave a gap: no NPC has 1:2. The server finds an NPC by its place in its type. Nothing was changed
2. NPC kind 21 is none of NpcQuest's 13 groups (1 to 13)
3. NPC kind 20 is none of NpcQuest's 13 groups (1 to 13)
4. How many rows shop_items has: add or remove them there
5. How many rows start_quests has: add or remove them there
6. How many rows end_quests has: add or remove them there
7. NpcQuest.SData cannot hold these values, so nothing was saved: quests[1] results[1] reward_items. Undo them, or use Save in another format
8. NpcQuest.SData cannot hold these values, so nothing was saved: partial_reason. Undo them, or use Save in another format

Typed into, these change another value with them:

- `npcs.end_quests`: `npcs.end_quests_count`

The row also shows 3 values of a row of one of its lists (`npcs.gates[0].label` and the like): they are changed in that row, and are not listed again.

## Cash.SData

- **A**: Episode 4 (Cash.SData), read from `Cash.SData`
- **B**: Episode 5, Episode 6 and Episode 8's legacy file (Cash.SData, as Episode 4's, encrypted), read from `Cash.SData`
- **C**: Episode 8, BinarySData (DBItemSellData with its six text files), read from `DBItemSellData.SData and DBItemSellText_USA.SData`

| Field | Type | A | B | C |
|---|---|---|---|---|
| `products.name` | [ubyte] | stored | stored | stored |
| `products.code` | [ubyte] | stored | stored | stored |
| `products.text90` | [ubyte] | stored | stored | stored |
| `products.unknown08` | uint | stored | stored | stored |
| `products.category` | uint | stored | stored | stored |
| `products.icon` | uint | stored | stored | stored |
| `products.price` | uint | stored | stored | stored |
| `products.items.item_id` | uint | stored | stored | stored |
| `products.items.count` | ubyte | stored | stored | stored |

## SetItem.SData

- **A**: Episode 6 and Episode 8's legacy file (SetItem.SData, encrypted), read from `SetItem.SData`
- **B**: Episode 8, BinarySData (DBSetItemData with its six text files), read from `DBSetItemData.SData and DBSetItemText_USA.SData`

| Field | Type | A | B |
|---|---|---|---|
| `sets.id` | ushort | stored | stored |
| `sets.name` | [ubyte] | stored | stored |
| `sets.members.first` | ushort | stored | stored |
| `sets.members.second` | ushort | stored | stored |
| `sets.bonuses.present` | bool | no place [1] | no place [1] |
| `sets.bonuses.text` | [ubyte] | stored | stored |

1. set row 1, bonus 2: it is switched off (present), but it has the text "Potion", which the file would not keep: switch the bonus on, or empty its text. Nothing was saved

## KillStatus.SData

- **A**: Episode 4, Episode 5, Episode 6, Episode 8's legacy file and Episode 8's BinarySData (KillStatus.SData), read from `KillStatus.SData`
- **B**: Episode 8, BinarySData (KillStatus.SData, under that episode's rules), read from `KillStatus.SData`

| Field | Type | A | B |
|---|---|---|---|
| `countries.levels.slot` | uint | no place [1] | no place [1] |
| `countries.levels.bless_value` | uint | stored | stored |
| `countries.levels.index` | uint | stored, within a limit [2] | stored, within a limit [2] |
| `countries.levels.bonuses` | [uint] | stored, within a limit [2] | stored, within a limit [2] |

1. country 1, level 1: its slot is not its place in the list
2. country 1, level 1: a bonus of type 0 or a value over 65535

## GuildHouse.SData

- **A**: Episode 5, Episode 6 and Episode 8's legacy file (GuildHouse.SData), read from `GuildHouse.SData`

| Field | Type | A |
|---|---|---|
| `prices.unknown` | uint | stored |
| `prices.house_price` | uint | stored |
| `prices.service_price` | uint | stored |
| `services.price_rate` | ubyte | stored |
| `services.level` | ubyte | stored |
| `services.mix_percent` | ubyte | stored |
| `services.mix_decrease` | ubyte | stored |
| `services.min_rank` | ubyte | stored |
| `services.icon` | ushort | stored |
| `services.text` | ushort | stored |
| `services.upgrade_price` | ushort | stored |
| `services.service_price` | ushort | stored |
| `services.kind` | ubyte | stored |
| `services.group` | ubyte | stored |
| `npcs.npc` | uint | stored |

## DualLayerClothes.SData

- **A**: Episode 6 and Episode 8's legacy file (DualLayerClothes.SData, 14 bytes a record, encrypted), read from `DualLayerClothes.SData`
- **B**: Episode 8, BinarySData (DBDualLayerClothesData), read from `DBDualLayerClothesData.SData`

| Field | Type | A | B |
|---|---|---|---|
| `records.index` | ushort | stored | stored |
| `records.parts` | [ushort] | stored | stored |

## PriestTalk.SData

- **A**: Episode 4, Episode 5, Episode 6 and Episode 8's legacy file (PriestTalk.SData), read from `PriestTalk.SData`

| Field | Type | A |
|---|---|---|
| `entries.section` | uint | shown only [1] |
| `entries.value` | ubyte | stored |
| `entries.light_text` | string | stored |
| `entries.fury_text` | string | stored |

1. the section the entry is in, as the file has it

## monsterEx.SData

- **A**: Without a colour (monsterEx.SData, 168 bytes a monster, Episode 4 to 6), read from `monsterEx.SData`
- **B**: With a colour (monsterEx.SData, 173 bytes a monster, Episode 8), read from `monsterEx.SData`

| Field | Type | A | B |
|---|---|---|---|
| `monsters.mobid` | uint | stored | stored |
| `monsters.mobname` | string | stored | stored |
| `monsters.image` | ushort | stored | stored |
| `monsters.unused` | ushort | shown only [1] | shown only [1] |
| `monsters.level` | ushort | stored | stored |
| `monsters.exp` | ushort | stored | stored |
| `monsters.ai` | ubyte | stored | stored |
| `monsters.money1` | ushort | stored | stored |
| `monsters.money2` | ushort | stored | stored |
| `monsters.questitemid` | ushort | stored | stored |
| `monsters.hp` | int | stored | stored |
| `monsters.sp` | ushort | stored | stored |
| `monsters.mp` | ushort | stored | stored |
| `monsters.dex` | ushort | stored | stored |
| `monsters.wis` | ushort | stored | stored |
| `monsters.luc` | ushort | stored | stored |
| `monsters.day` | ubyte | stored | stored |
| `monsters.size` | ubyte | stored | stored |
| `monsters.attrib` | ubyte | stored | stored |
| `monsters.defense` | ushort | stored | stored |
| `monsters.magic` | ushort | stored | stored |
| `monsters.resiststate1` | ubyte | stored | stored |
| `monsters.resiststate2` | ubyte | stored | stored |
| `monsters.resiststate3` | ubyte | stored | stored |
| `monsters.resiststate4` | ubyte | stored | stored |
| `monsters.resiststate5` | ubyte | stored | stored |
| `monsters.resiststate6` | ubyte | stored | stored |
| `monsters.resiststate7` | ubyte | stored | stored |
| `monsters.resiststate8` | ubyte | stored | stored |
| `monsters.resiststate9` | ubyte | stored | stored |
| `monsters.resiststate10` | ubyte | stored | stored |
| `monsters.resiststate11` | ubyte | stored | stored |
| `monsters.resiststate12` | ubyte | stored | stored |
| `monsters.resiststate13` | ubyte | stored | stored |
| `monsters.resiststate14` | ubyte | stored | stored |
| `monsters.resiststate15` | ubyte | stored | stored |
| `monsters.resistskill1` | ubyte | stored | stored |
| `monsters.resistskill2` | ubyte | stored | stored |
| `monsters.resistskill3` | ubyte | stored | stored |
| `monsters.resistskill4` | ubyte | stored | stored |
| `monsters.resistskill5` | ubyte | stored | stored |
| `monsters.resistskill6` | ubyte | stored | stored |
| `monsters.normaltime` | int | stored | stored |
| `monsters.normalstep` | ubyte | stored | stored |
| `monsters.chasetime` | int | stored | stored |
| `monsters.chasestep` | ubyte | stored | stored |
| `monsters.chaserange` | ubyte | stored | stored |
| `monsters.attacktype1` | ushort | stored | stored |
| `monsters.attacktime1` | int | stored | stored |
| `monsters.attackrange1` | ubyte | stored | stored |
| `monsters.attack1` | ushort | stored | stored |
| `monsters.attackplus1` | ushort | stored | stored |
| `monsters.attackattrib1` | ubyte | stored | stored |
| `monsters.attackspecial1` | ubyte | stored | stored |
| `monsters.attackok1` | ubyte | stored | stored |
| `monsters.attacktype2` | ushort | stored | stored |
| `monsters.attacktime2` | int | stored | stored |
| `monsters.attackrange2` | ubyte | stored | stored |
| `monsters.attack2` | ushort | stored | stored |
| `monsters.attackplus2` | ushort | stored | stored |
| `monsters.attackattrib2` | ubyte | stored | stored |
| `monsters.attackspecial2` | ubyte | stored | stored |
| `monsters.attackok2` | ubyte | stored | stored |
| `monsters.attacktype3` | ushort | stored | stored |
| `monsters.attacktime3` | int | stored | stored |
| `monsters.attackrange3` | ubyte | stored | stored |
| `monsters.attack3` | ushort | stored | stored |
| `monsters.attackplus3` | ushort | stored | stored |
| `monsters.attackattrib3` | ubyte | stored | stored |
| `monsters.attackspecial3` | ubyte | stored | stored |
| `monsters.attackok3` | ubyte | stored | stored |
| `monsters.grade1` | ushort | stored | stored |
| `monsters.rate1` | uint | stored | stored |
| `monsters.grade2` | ushort | stored | stored |
| `monsters.rate2` | uint | stored | stored |
| `monsters.grade3` | ushort | stored | stored |
| `monsters.rate3` | uint | stored | stored |
| `monsters.grade4` | ushort | stored | stored |
| `monsters.rate4` | uint | stored | stored |
| `monsters.grade5` | ushort | stored | stored |
| `monsters.rate5` | uint | stored | stored |
| `monsters.grade6` | ushort | stored | stored |
| `monsters.rate6` | uint | stored | stored |
| `monsters.grade7` | ushort | stored | stored |
| `monsters.rate7` | uint | stored | stored |
| `monsters.grade8` | ushort | stored | stored |
| `monsters.rate8` | uint | stored | stored |
| `monsters.grade9` | ushort | stored | stored |
| `monsters.rate9` | uint | stored | stored |
| `monsters.colortype` | ubyte | no place [2] | stored |
| `monsters.colorhue` | ushort | no place [3] | stored |
| `monsters.colorsaturation` | ubyte | no place [4] | stored |
| `monsters.colorlight` | ubyte | no place [5] | stored |

1. two bytes behind the model number, kept as the file has them: what they mean is not known
2. monsterEx.SData cannot hold these values, so nothing was saved: monsters[1] colortype. Undo them, or use Save in another format
3. monsterEx.SData cannot hold these values, so nothing was saved: monsters[1] colorhue. Undo them, or use Save in another format
4. monsterEx.SData cannot hold these values, so nothing was saved: monsters[1] colorsaturation. Undo them, or use Save in another format
5. monsterEx.SData cannot hold these values, so nothing was saved: monsters[1] colorlight. Undo them, or use Save in another format

## DBTransformModelData

- **A**: Episode 8, BinarySData (no older client has this table), read from `DBTransformModelData.SData`

| Field | Type | A |
|---|---|---|
| `records.id` | uint | stored |
| `records.parts` | [ushort] | stored |

## DBTransformWeaponModelData

- **A**: Episode 8, BinarySData (no older client has this table), read from `DBTransformWeaponModelData.SData`

| Field | Type | A |
|---|---|---|
| `records.type` | uint | stored |
| `records.weapon` | ushort | stored |
| `records.weapon1` | ushort | stored |

## DBSigilData

- **A**: Episode 8, BinarySData (no older client has this table), read from `DBSigilData.SData`

| Field | Type | A |
|---|---|---|
| `records.sigil` | long | stored, within a limit [1] |
| `records.family` | long | stored |
| `records.familyname` | long | stored |
| `records.unique` | long | stored, within a limit [2] |
| `records.host` | long | stored, within a limit [3] |

1. sigil is a whole number from 0 to 255: the server takes nothing else
2. unique is a whole number from 0 to 1: the server takes nothing else
3. host is a whole number from 0 to 2: the server takes nothing else

## DBSigilEffectData

- **A**: Episode 8, BinarySData (no older client has this table), read from `DBSigilEffectData.SData`

| Field | Type | A |
|---|---|---|
| `records.id` | long | stored |
| `records.owner` | long | no place [1] |
| `records.ownerid` | long | stored |
| `records.count` | long | stored, within a limit [2] |
| `records.cond` | long | stored, within a limit [3] |
| `records.condvalue` | long | stored |
| `records.condvalue2` | long | stored, within a limit [4] |
| `records.kind` | long | stored, within a limit [5] |
| `records.p1` | long | stored, within a limit [6] |
| `records.p2` | long | stored |
| `records.p3` | long | stored |
| `records.p4` | long | stored |
| `records.p5` | long | stored |

1. the table cannot be saved: row 2: owner must be 1 (sigil) or 2 (family)
2. count is a whole number from 0 to 18: the server takes nothing else
3. cond is a whole number from 0 to 6: the server takes nothing else
4. condvalue2 is a whole number from 0 to 2: the server takes nothing else
5. kind is a whole number from 0 to 6: the server takes nothing else
6. the table cannot be saved: row 2: unknown property

## DBWeaponSkinData

- **A**: Episode 8, BinarySData (no older client has this table), read from `DBWeaponSkinData.SData`

| Field | Type | A |
|---|---|---|
| `records.skin` | long | stored |
| `records.type` | long | stored, within a limit [1] |
| `records.weapon` | long | stored, within a limit [2] |
| `records.weapon1` | long | stored, within a limit [3] |

1. type is a whole number from 0 to 34: the server takes nothing else
2. weapon is a whole number from 0 to 65535: the server takes nothing else
3. weapon1 is a whole number from 0 to 65535: the server takes nothing else
