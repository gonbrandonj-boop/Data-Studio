import assert from "node:assert/strict";
import test from "node:test";
import type { CellView, ColumnView, GridView, RowView } from "../../src/lib/api.ts";
import { nameView } from "../../src/features/record/names.ts";
import { asksKind, createWords, kindKey } from "../../src/features/table/create.ts";
import { builtinViews } from "../../src/features/table/views.ts";

// The columns the backend gives (session/inside.rs): a value inside a row is read only, `partOf` its list.
const col = (key: string, kind: ColumnView["kind"], partOf?: string): ColumnView => ({
  key, step: key, ty: "", kind, editable: !partOf, note: "", fixedLen: null, ...(partOf && { partOf }),
});
const cellOf = (text: string): CellView => ({ text, kind: "integer", absent: false, editable: true });
const grid = (typeName: string, columns: ColumnView[], texts: string[][]): GridView =>
  ({
    path: [], kind: "tables", typeName, columns, count: texts.length, matched: texts.length, search: [], growable: true, identity: null, protectedFields: [],
    rows: texts.map((t, index): RowView => ({ index, step: index, label: String(index), cells: t.map(cellOf) })),
  }) as unknown as GridView;
const title = (v: GridView, key: string) => v.columns.find((c) => c.key === key)?.title;

// ---- Create new ------------------------------------------------------------------------------------------------------

test("the add button says what it makes: Create new Item, Skill, Monster, NPC, Quest; any other list a new row", () => {
  assert.equal(createWords("ITEM", ["items"]), "Create new Item");
  assert.equal(createWords("SKIL", ["skills"]), "Create new Skill");
  assert.equal(createWords("SKIL", ["npc_skills"]), "Create new NPC skill");
  assert.equal(createWords("MONS", ["monsters"]), "Create new Monster");
  assert.equal(createWords("NPCQ", ["npcs"]), "Create new NPC");
  assert.equal(createWords("NPCQ", ["quests"]), "Create new Quest");
  // A list inside a row (a merchant's goods) and a table of no known thing stay "New row".
  assert.equal(createWords("NPCQ", ["npcs", 3, "shop_items"]), "New row");
  assert.equal(createWords("KILL", ["levels"]), "New row");
});

test("a new NPC asks its kind first, given as a key of that group (group << 16)", () => {
  assert.equal(asksKind("NPCQ", ["npcs"]), true);
  assert.equal(asksKind("NPCQ", ["quests"]), false);
  assert.equal(asksKind("ITEM", ["items"]), false);
  assert.equal(kindKey(1), 65536);
  assert.equal(kindKey(13), 13 << 16);
});

// ---- the NPC list -----------------------------------------------------------------------------------------------------

const NPCS = [
  col("key", "integer"), col("type", "integer"), col("template_id", "integer"), col("merchant_subtype", "integer"), col("model", "integer"),
  col("country", "integer"), col("name", "utf8"), col("shop_items", "list"), col("shop_items_count", "integer", "shop_items"), col("gates", "list"),
  col("gates[0].label", "utf8", "gates"), col("gates[1].label", "utf8", "gates"), col("gates[2].label", "utf8", "gates"),
  col("start_quests", "numbers"), col("start_quests_count", "integer", "start_quests"), col("end_quests", "numbers"), col("end_quests_count", "integer", "end_quests"),
];

test("the NPC list names its type and type id, and the values inside a row: goods and quest counts, destinations", () => {
  const v = nameView(grid("Npc", NPCS, [["65537", "1", "1", "1", "42", "1", "Erina", "[2]", "2", "[0]", "", "", "", "", "0", "", "0"]]));
  assert.equal(title(v, "type"), "Type");
  assert.equal(title(v, "template_id"), "Type ID");
  assert.equal(title(v, "shop_items_count"), "Goods (count)");
  assert.equal(title(v, "start_quests_count"), "Quests it starts (count)");
  assert.equal(title(v, "end_quests_count"), "Quests it ends (count)");
  assert.deepEqual([0, 1, 2].map((i) => title(v, `gates[${i}].label`)), ["Destination 1", "Destination 2", "Destination 3"]);
  // The type and the merchant kind show their names beside the number.
  const at = (key: string) => v.columns.findIndex((c) => c.key === key);
  assert.equal(v.rows[0]!.cells[at("type")]!.label, "Merchant");
  assert.equal(v.rows[0]!.cells[at("merchant_subtype")]!.label, "Weapon");
  const kind = (n: string) => nameView(grid("Npc", NPCS.slice(0, 5), [["65537", "1", "1", n, "42"]]), "").rows[0]!.cells[3]!.label;
  assert.deepEqual([kind("22"), kind("16")], ["Etain coins: armor", "Blacksmith"]);
});

test("the item list names special 107 as the form does", () => {
  const special = (type: number) =>
    nameView(grid("Item", [col("key", "integer"), col("special", "integer")], [[String(type * 256 + 1), "107"]]), "").rows[0]!.cells[1]!.label;
  for (const type of [1, 25]) {
    assert.equal(special(type), "Enchant enhancer (unconfirmed); Chinese Episode 8: element badge");
  }
});

test("the NPC list view has shStudio's columns of all three tabs, in its order", () => {
  const list = builtinViews("NPCQ", ["npcs"], NPCS, "key").find((v) => v.id === "builtin:npc-list")!;
  assert.deepEqual(list.layout.columns.order, [
    "type", "template_id", "name", "country", "model", "merchant_subtype", "shop_items_count", "gates[0].label", "gates[1].label", "gates[2].label",
    "start_quests_count", "end_quests_count", "start_quests", "end_quests",
  ]);
  assert.deepEqual(list.layout.columns.hidden, ["key", "shop_items", "gates"]);
});

// ---- the skill list ---------------------------------------------------------------------------------------------------

const LEVEL = ["type_detail", "type_show", "icon", "animation_selector", "description", "job_flags", "previous_skill_id", "sp_cost"];
const SKILLS = [col("id", "integer"), col("levels", "list"), ...LEVEL.map((k) => col(`levels[0].${k}`, k === "description" ? "utf8" : k === "job_flags" ? "numbers" : "integer", "levels"))];

test("the skill list names level 1's values as the skill level's form does, numbers with their names", () => {
  const v = nameView(grid("SkillGroup", SKILLS, [["128", "[15]", "82", "0", "128", "0", "Attack +50", "1 1 1 1 1 1", "0", "25"]]));
  assert.equal(title(v, "levels[0].type_detail"), "Effect");
  assert.equal(title(v, "levels[0].icon"), "Icon");
  assert.equal(title(v, "levels[0].animation_selector"), "Motion");
  assert.equal(title(v, "levels[0].description"), "Description");
  assert.equal(title(v, "levels[0].job_flags"), "Classes");
  assert.equal(title(v, "levels[0].previous_skill_id"), "Combo after");
  const at = (key: string) => v.columns.findIndex((c) => c.key === key);
  assert.equal(v.rows[0]!.cells[at("levels[0].type_detail")]!.label, "Stats");
  assert.equal(v.rows[0]!.cells[at("levels[0].job_flags")]!.label, "All classes");
  // Its own place: no filter is offered on the form's places (job_flags[0]), which are the level's.
  assert.equal(v.columns[at("levels[0].job_flags")]!.inside, undefined);
});

test("the skill list view has shStudio's columns: ID, Type, Tab, Icon, Anim, Desc, classes, PrevSkill; it opens on Character skills", () => {
  const list = builtinViews("SKIL", ["skills"], SKILLS, "id").find((v) => v.id === "builtin:skill-list")!;
  assert.deepEqual(list.layout.columns.order, ["id", ...LEVEL.slice(0, 7).map((k) => `levels[0].${k}`), "levels"]);
  assert.deepEqual(list.layout.columns.hidden, ["levels[0].sp_cost"]);
  assert.equal(list.layout.chips[0]?.quick, "group:character");
});

test("the quest list view has shStudio's columns in its order", () => {
  const keys = "id name minimum_level maximum_level faction end_type start_type result_user_select result_type receive_time".split(" ");
  const list = builtinViews("NPCQ", ["quests"], keys.map((k) => col(k, "integer")), "id").find((v) => v.id === "builtin:quest-list")!;
  assert.deepEqual(list.layout.columns.order, keys.filter((k) => k !== "faction"));
  assert.deepEqual(list.layout.columns.hidden, ["faction"]);
});

// ---- a merchant's goods grow a slot -------------------------------------------------------------------------------------

test("an add with no slot chosen and no empty slot goes into a new slot, up to the client's 100", async () => {
  const { growsSlot, newSlot, isMerchant, MOST_SLOTS } = await import("../../src/features/record/goods.ts");
  const item = { type: 1, id: 7 };
  const add = { kind: "add" as const, item, at: null };
  const full = (n: number) => Array.from({ length: n }, (_, i) => ({ step: i, type: 2, id: i + 1, typed: false }));
  const g = (slots: unknown[], hidden = 0) => ({ path: ["shop_items"], slots, hidden }) as never;
  assert.equal(MOST_SLOTS, 100);
  assert.equal(growsSlot(g([]), add), true, "a merchant selling nothing gets its first slot");
  assert.equal(growsSlot(g(full(3)), add), true);
  assert.equal(growsSlot(g(full(3)), { ...add, at: 1 }), false, "a chosen slot is written, not grown");
  assert.equal(growsSlot(g(full(3), 2), add), false, "slots not shown: the next one is not known");
  assert.equal(growsSlot(g(full(100)), add), false, "the original client keeps 100");
  assert.equal(growsSlot(g([...full(2), { step: 2, type: 0, id: 0, typed: false }]), add), false, "an empty slot is filled first");
  assert.equal(growsSlot(g([]), { kind: "empty", at: 0 }), false);
  assert.deepEqual(newSlot(item), [{ path: ["type"], text: "1" }, { path: ["type_id"], text: "7" }]);
  assert.equal(isMerchant(String((1 << 16) | 3)), true);
  assert.equal(isMerchant(String((2 << 16) | 3)), false);
  assert.equal(isMerchant(undefined), false);
});

test("values inside an NPC's or a skill's row leave its column groups as every list's, not an item's", async () => {
  const { columnGroups } = await import("../../src/features/table/layout.ts");
  const col = (key: string, kind: string, partOf?: string) => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null, ...(partOf ? { partOf } : {}) }) as never;
  const npc = columnGroups([col("name", "utf8"), col("shop_items", "list"), col("shop_items_count", "integer", "shop_items"), col("gates[0].label", "utf8", "gates")]);
  assert.ok(!npc.some((g) => g.id === "names" || g.id === "required"), "no item groups");
  assert.ok(npc.some((g) => g.keys.includes("shop_items")));
  const item = columnGroups([col("type", "integer", "key"), col("name", "utf8")]);
  assert.equal(item[0]!.id, "names", "an item list keeps its groups");
});
