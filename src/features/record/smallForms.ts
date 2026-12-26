// The forms of the nine row types that had none: rows inside another record (an item mall product's items, a set's
// bonuses, a model's parts and the effects on its bones), a faction's blessing levels, the items that start or end
// quests, and the rows of the cloak lists. A hint says what the studio's own reader and writer of the file hold
// (crates/studio-tables: sdata/set_item.rs, sdata/kill_status.rs, tables/legacy_lists.rs, tables/mon_file.rs,
// tables/rules.rs); where no more is known, the field has its name and says so. Pure: no React.

import type { Field, Get, Group } from "./form.ts";

const f = (label: string, key: string, more?: Partial<Field>): Field => ({ label, at: [[key]], ...more });
const list = (label: string, key: string, hint: string): Field => f(label, key, { control: "list", hint });

/** What a number the studio has a name for, and no reader of the game's, says of itself. */
export const NOT_KNOWN = "What the game does with this value is not known to the studio. It is stored and kept as it is";

/** tables/legacy_lists.rs: a cape's record of 0x20C bytes; +0x00 its mesh, +0x04 its texture, +0x0C its static mesh,
 *  the numbers after them the cloth's, named by the studio and not by the client. */
const CLOTH = "A number of the cloth, named by its place in the record. " + NOT_KNOWN;
const clothCape = (): Group[] => [
  {
    name: "Files",
    fields: [
      f("Mesh", "mesh", { hint: "A row of this profile's base meshes" }),
      f("Texture", "texture", { hint: "A row of the race's cloth texture list (.CTL)" }),
      f("Static mesh", "static_mesh", { hint: "A row of this profile's cloth meshes" }),
    ],
  },
  {
    name: "Cloth",
    fields: [
      f("Mass mode", "mass_mode", { hint: CLOTH }), f("Columns", "columns", { hint: CLOTH }), f("Rows", "rows", { hint: CLOTH }),
      f("Attach column", "attach_column", { hint: CLOTH }), f("Attach row", "attach_row", { hint: CLOTH }),
      f("Attach column span", "attach_column_span", { hint: CLOTH }), f("Attach row span", "attach_row_span", { hint: CLOTH }),
    ],
  },
  { name: "Other bytes", folded: true, fields: [f("The record's other bytes", "rest", { hint: "The bytes of the record after its numbers, kept as they are. " + NOT_KNOWN })] },
];

export const smallForms: Record<string, (get: Get) => Group[]> = {
  // record/goods.ts `ITEM_ID_AND_COUNT`: the item's whole number, type x 1000 + id, with how many of it.
  CashItem: () => [{ name: "Item", fields: [f("Item ID", "item_id", { hint: "The item's type x 1000 + its id. 0 is an empty place" }), f("Count", "count", { hint: "How many of the item the product gives" })] }],
  // sdata/set_item.rs, record/setItem.ts: 13 bonus texts a set; a text switched off is not saved, and 0 reads as none.
  SetBonus: () => [
    {
      name: "Bonus",
      fields: [
        f("Switched on", "present", { hint: "Switched off, its text is not saved" }),
        f("Text", "text", { hint: "What the game shows for this bonus. The text only describes: the server gives the bonus. The game reads 0 as no bonus" }),
      ],
    },
  ],
  // sdata/kill_status.rs: two factions, each a list of levels; a level's place is its slot, the first is empty.
  KillStatusCountry: () => [{ name: "Blessing levels", fields: [list("Levels", "levels", "One row a level, in order: a level's place is its slot. The first is the level without a blessing")] }],
  // tables/rules.rs: the key is an item's ((type << 8) | id); the two lists are quest ids.
  ItemQuestLink: () => [
    { name: "Item", fields: [f("Item", "key", { hint: "The item's own number: its type x 256 + its id" })] },
    { name: "Quests", fields: [list("Quests it starts", "start_quests", "Quest ids: the quests the file lists as started with this item"), list("Quests it ends", "end_quests", "Quest ids: the quests the file lists as ended with this item")] },
  ],
  // tables/mon_file.rs: a model's events, a bone and an effect each (forms.ts: "Effects that stay on a bone").
  ModelEvent: () => [{ name: "Effect on a bone", fields: [f("Bone", "bone", { hint: "The number of the bone the effect stays on" }), f("Effect", "effect", { hint: "The number of the effect. Which of the model's effect files it counts in is not known to the studio" })] }],
  // tables/mon_file.rs, forms.ts: a mesh and its texture each, at most 10 a model.
  ModelPart: () => [{ name: "Part", fields: [f("Mesh", "mesh", { hint: "The mesh's file" }), f("Texture", "texture", { hint: "The texture's file, drawn on that mesh" })] }],
  // tables/legacy_layout.rs: a name of a list of names (a model's motions and sounds, a body's meshes and textures,
  // the cloak lists).
  Name: () => [{ name: "Name", fields: [f("Name", "bytes", { hint: "A file's name, as the list holds it" })] }],
  // tables/legacy_lists.rs: a profile's mesh, its identifier and its name in a record of 0x80 bytes with the name's end.
  ClothMeshRef: () => [{ name: "Mesh", fields: [f("File", "asset_name", { hint: "The mesh's file. Its record holds 127 bytes of name" }), f("Identifier", "identifier", { hint: NOT_KNOWN })] }],
  ClothCape: clothCape,
};

const OWN = "The row's own number";
/** What is known of the fields no form gives a place of its own: they stand under "Other values", each with these
 *  words. A field without an entry says `NOT_KNOWN`. Each entry names where it is from. */
export const NOTES: Record<string, Record<string, string>> = {
  // tables/rules.rs: item key = (type << 8) | type id; ItemAddOptionData.xml overwrites record_a8 on the world path.
  // tables/legacy_layout.rs: Episode 8 DBItemData "casttime"; 0 for a legacy Item.SData.
  Item: {
    key: `${OWN}: the item's type x 256 + its id. Other tables find the item by it`,
    record_a8: "Episode 8 takes it anew from ItemAddOptionData.xml for the items that file lists. " + NOT_KNOWN,
    cast_time: "Episode 8's \"casttime\" of the item. An older client's Item.SData has no place for it and reads 0. " + NOT_KNOWN,
  },
  // tables/rules.rs: NPC key = (type << 16) | template id.
  Npc: { key: `${OWN}: its type x 65536 + its template id. Quests and maps find the NPC by it` },
  // record/quest.ts: FindQuest, id N is row N - 1.
  Quest: { id: `${OWN}. The game finds quest N in row N - 1` },
  // record/quest.ts: need_time, need_hg and need_vg have no client reader; tables/rules.rs: the client does not read
  // need_item_id.
  QuestResult: {
    need_item_id: "The game does not read it. It is stored and kept as it is",
    need_time: "The game does not read it. It is stored and kept as it is",
    need_hg: "The game does not read it. It is stored and kept as it is",
    need_vg: "The game does not read it. It is stored and kept as it is",
  },
  // sdata/skill.rs: a group's id is its skill's; a level's number is its place + 1 (NpcSkill.SData's first is its own).
  SkillGroup: { id: `${OWN}: the skill's id, the same in each of its levels` },
  Skill: { id: "The skill's id, the same as its group's", level: "The level's number: its place among the skill's levels" },
  SetItem: { id: `${OWN}: an item names its set by it` },
  // sdata/kill_status.rs: the slot is the level's place in the list, and a save refuses any other.
  KillStatusLevel: { slot: "The level's place in the list. A save refuses any other number", index: "A number of the level, at most 65535. " + NOT_KNOWN },
};

/** The words of a field no form names. */
export const noteOf = (typeName: string, key: string): string => NOTES[typeName]?.[key] ?? NOT_KNOWN;

/** A row's fields that no form names (`fields`, each a column of its own), each with what is known of it: the
 *  table's own note where it has one, else these words. */
export const noted = (typeName: string, fields: Field[]): Field[] =>
  fields.map((x) => {
    const at = x.at[0];
    return x.hint || !Array.isArray(at) ? x : { ...x, hint: noteOf(typeName, String(at[0])) };
  });
