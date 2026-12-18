import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { CellKind, CellView, ColumnView, GridView, Step } from "../../src/lib/api.ts";
import { checkField, columnAt, fieldMatches, keyOf, nameShown, normal, otherCopy, otherFields, put, readField, typeAt, within, writeField, type Field, type Get } from "../../src/features/record/form.ts";
import { itemForm, itemKind, materialSearch, notConsumable, typesOf } from "../../src/features/record/item.ts";
import { DAMAGE_KINDS, formOf, OVER_TIME_KINDS, subtitleOf } from "../../src/features/record/forms.ts";
import { choiceLabel } from "../../src/features/record/numberNames.ts";
import { isEpisode8 } from "../../src/lib/legacyTables.ts";
import { placed, SERVER, SERVER_GROUPS } from "../../src/features/record/monsterGroups.ts";
import { itemTooltip } from "../../src/features/record/tooltip.ts";

const cell = (text: string, kind: CellKind = "integer"): CellView => ({ text, kind, absent: false, editable: true });
const col = (key: string, kind: CellKind = "integer", ty = "ubyte"): ColumnView => ({ key, step: key, ty, kind, editable: true, note: "", fixedLen: null });
const grid = (kind: GridView["kind"], columns: ColumnView[], rows: CellView[][]) =>
  ({ path: [], kind, typeName: "", columns, count: rows.length, matched: rows.length, search: [], rows: rows.map((cells, i) => ({ index: i, step: i, label: String(i), cells })), growable: false, identity: null, protectedFields: [] }) as unknown as GridView;
const placeKey = (p: Field["at"][number]) => JSON.stringify(p);

/** sdata/item.rs EP64_SLOTS: the columns with a copy in the record, their first byte, size and count. */
const SLOTS: [string, number, 1 | 2 | 4, number][] = [
  ["record09", 1, 1, 1], ["model", 2, 1, 1], ["icon", 3, 1, 1], ["required_level", 4, 2, 1], ["family", 6, 1, 1], ["jobs", 7, 1, 6], ["mode", 13, 1, 1], ["record08", 15, 1, 1],
  ["record16", 16, 2, 1], ["record18", 18, 2, 1], ["weapon_effect", 20, 2, 1], ["record1c", 22, 2, 1], ["record1e", 24, 2, 1], ["record20", 26, 4, 1], ["word24", 30, 2, 1], ["record26", 32, 1, 1],
  ["record27", 33, 1, 1], ["attack_range", 34, 2, 1], ["record2a", 36, 1, 1], ["special", 38, 1, 1], ["slots", 39, 1, 1], ["quality", 40, 2, 1], ["restore", 50, 2, 3], ["record4c", 70, 4, 1],
  ["record50", 74, 4, 1], ["record54", 78, 2, 1], ["stack_maximum", 83, 1, 1], ["record5c", 84, 4, 1], ["record69", 97, 1, 1],
];
/** An item of `type` whose record bytes are `bytes`; every other value is 0. */
function item(type: number, bytes: Record<number, number> = {}, typed: Record<string, string> = {}, size = 134): Get {
  return (p: Step[]) => {
    if (p[0] === "fixed_record") return (p[1] as number) < size ? String(bytes[p[1] as number] ?? 0) : undefined;
    return typed[p.join(".")] ?? (p[0] === "key" ? String(type << 8) : "0");
  };
}

test("every item column with a copy in the record is written with it, once, for every type of item", () => {
  for (let type = 0; type < 256; type++)
    for (const special of ["0", "36", "37", "42", "43", "73", "102"]) {
      const fields = itemForm(item(type, {}, { special })).flatMap((g) => g.fields);
      const at = fields.flatMap((f) => f.at.map(placeKey));
      assert.equal(new Set(at).size, at.length, `type ${type}: a place is in two fields`);
      const bytes = fields.flatMap((f) => f.at.flatMap((p) => (Array.isArray(p) ? [] : Array.from({ length: p.size }, (_, i) => p.byte + i))));
      assert.equal(new Set(bytes).size, bytes.length, `type ${type}: a record byte is in two fields`);
      for (const [key, byte, size, count] of SLOTS)
        for (let i = 0; i < count; i++) {
          const path = count > 1 ? [key, i] : [key];
          const f = fields.find((x) => x.at.some((p) => placeKey(p) === JSON.stringify(path)));
          assert.ok(f, `type ${type}: ${path.join(" ")} is in no field`);
          assert.ok(f.at.some((p) => !Array.isArray(p) && p.byte === byte + i * size && p.size === size), `type ${type}: ${path.join(" ")} is written without byte ${byte + i * size}`);
        }
      assert.ok(fields.some((f) => placeKey(f.at[0]!) === '["record18"]' && f.at.some((p) => placeKey(p) === '["stroke"]')));
      assert.ok(fields.some((f) => f.at.map(placeKey).join() === '["name"],["name_text"]'));
    }
});

test("a skill's weapons are 15 boxes and a shield's", () => {
  const set = formOf("Skill", () => "0")!.flatMap((g) => g.fields).filter((f) => f.at.some((p) => Array.isArray(p) && p[0] === "weapon_eligibility"));
  assert.deepEqual(set.map((f) => f.at), Array.from({ length: 16 }, (_, i) => [["weapon_eligibility", i]]));
  assert.ok(set.every((f) => f.control === "flag" && f.set === set[0]!.set), "one row of boxes");
  assert.deepEqual([0, 12, 14, 15].map((i) => set[i]!.label), ["One-handed sword", "Bow", "Claw", "Shield"]);
});

test("a consumable the server casts a skill for names its skill and level; another item does not", () => {
  const label = (type: number, key: string) => itemForm(item(type)).flatMap((g) => g.fields).find((f) => placeKey(f.at[0]!) === JSON.stringify([key]))!.label;
  for (const type of [25, 38, 41, 44, 100, 101, 102, 103]) assert.deepEqual([label(type, "attack_range"), label(type, "record2a")], ["Skill it casts", "Skill level"], `type ${type}`);
  for (const type of [42, 78, 120]) assert.notEqual(label(type, "attack_range"), "Skill it casts", `type ${type}`);
  assert.equal(label(1, "attack_range"), "Reach");
});

test("a field in the record is read and written as little-endian bytes", () => {
  const f: Field = { label: "Price", at: [["record4c"], { list: "fixed_record", byte: 70, size: 4 }] };
  const get = item(1, { 70: 0x40, 71: 0x42, 72: 0x0f }, { record4c: "1000000" });
  assert.equal(readField(f, get), "1000000");
  assert.equal(otherCopy(f, get), null);
  assert.deepEqual(writeField(f, get, "4294967295").map((w) => w.text), ["4294967295", "255", "255", "255", "255"]);
  assert.deepEqual(writeField(f, get, " 0x1_02 ").map((w) => [keyOf(w.path), w.text]), [
    ['["record4c"]', " 0x1_02 "], ['["fixed_record",70]', "2"], ['["fixed_record",71]', "1"], ['["fixed_record",72]', "0"], ['["fixed_record",73]', "0"],
  ]);
  // A record that says something else is told apart; a short one is not written past its end.
  assert.equal(otherCopy(f, item(1, {}, { record4c: "5" })), "0");
  assert.deepEqual(writeField(f, item(1, {}, {}, 60), "7").map((w) => w.text), ["7"]);
});

test("a value must fit every place it is written to", () => {
  const f: Field = { label: "Level", at: [["level"], { list: "fixed_record", byte: 4, size: 1 }] };
  const type = () => "ushort";
  assert.equal(checkField(f, item(1), "255", type), null);
  assert.equal(checkField(f, item(1), "256", type), "must be 0 to 255");
  assert.equal(checkField(f, item(1), "", type), "must be a whole number");
  assert.equal(checkField({ label: "Name", at: [["name"]] }, item(1), "", () => "string"), null);
});
test("a value's type and list are found at any depth", () => {
  const levels = grid("tables", [col("mp", "integer", "ushort"), col("jobs", "numbers", "[ubyte:6]")], [[cell("30"), cell("1 0", "numbers")]]);
  const bytes = grid("scalars", [col("value", "integer", "ubyte")], [[cell("5")]]);
  const head = grid("tables", [col("levels", "list", "[Skill]"), col("raw", "list", "[ubyte]"), col("mode", "integer", "int")], []);
  const views = new Map([['["levels"]', levels], ['["raw"]', bytes]]);
  const ty = (...p: Step[]) => typeAt(head, views, p);
  assert.deepEqual([ty("mode"), ty("levels", 0, "mp"), ty("levels", 0, "jobs", 1), ty("raw", 0), ty("gone")], ["int", "ushort", "ubyte", "ubyte", undefined]);
  assert.equal(columnAt(head, views, ["levels", 0, "mp"])?.list, levels);
  assert.deepEqual(within(["levels", 3], { label: "MP", at: [["mp"]] }).at, [["levels", 3, "mp"]]);
});

test("a draft keeps only what differs from the row", () => {
  const stored = item(1, { 4: 7 });
  const w = (path: Step[], text: string) => ({ path, text });
  const one = put(new Map(), stored, [w(["level"], "5"), w(["fixed_record", 4], "7")]);
  assert.deepEqual([...one.keys()], ['["level"]']);
  assert.equal(put(one, stored, [w(["level"], "0")]).size, 0);
  assert.equal(one.size, 1);
  assert.deepEqual([normal("ubyte", " 0x10 "), normal("string", "0x10"), normal("float", "1.50"), normal("ushort", "x")], ["16", "0x10", "1.50", "x"]);
});

test("columns the form leaves out are shown under their own names, so none is lost", () => {
  const columns = ["level", "model", "dyeing_size", "walk_distance"].map((k) => col(k));
  assert.deepEqual(otherFields(formOf("Monster", item(0)), columns).map((f) => f.label), ["Dyeing size"]);
  assert.equal(otherFields(formOf("Unknown", item(0)), columns).length, 4);
  // An item's stat columns are bytes of the record, which its form already edits.
  const stat = [{ ...col("attack"), partOf: "fixed_record" }, col("extra")];
  assert.deepEqual(otherFields(formOf("Item", item(257)), stat).map((f) => f.label), ["Extra"]);
});

test("a search finds a field by its name, its column and the names of its numbers", () => {
  const f: Field = { label: "Trade", at: [["record26"]], options: [[0, "Tradeable"], [1, "Bound"]] };
  assert.deepEqual(["trade", "record26", "bound", "trade bound", "price"].map((q) => fieldMatches(f, q)), [true, true, true, true, false]);
});

test("the tooltip shows a weapon and a lapis as the game does", () => {
  const t = itemTooltip(item(1, { 4: 60, 18: 5, 36: 5, 37: 6, 39: 3, 40: 200, 42: 44, 43: 1, 44: 20, 50: 100, 56: 12, 70: 0x40, 71: 0x42, 72: 0x0f }, { name_text: "Blade", description: "Sharp" }));
  assert.equal(itemKind(45), "Weapon");
  assert.deepEqual([t.name, t.color, t.slots, t.description], ["Blade", "#ff8000", 3, "Sharp"]);
  assert.deepEqual(t.lines.map((l) => l.text), ["attack-power 300 - 320", "attacking-speed normal", "Water II", "max.HP +100", "STR +12", "level 60", "Purchasing price : 1,000,000", "endurance : 200/200"]);
  assert.equal(t.lines[6]!.color, "#ffff00");
  assert.deepEqual(itemTooltip(item(30, { 4: 1, 16: 1 })).lines.map((l) => l.text), ["Item possible to equip", "Weapons", "Bracelets"]);
});

test("a model's name height is read and written as the float the table shows", () => {
  const height = formOf("ModelRecord", () => "0").flatMap((g) => g.fields).find((f) => f.label === "Name height")!;
  const get: Get = () => "1.4049267";
  assert.equal(readField(height, get), "1.4049267");
  assert.deepEqual(writeField(height, get, "2.5"), [{ path: ["raw_parameter"], text: "2.5" }]);
  for (const [text, problem] of [["-5", "must be 0 to 10000"], ["1068749987", "must be 0 to 10000"], ["tall", "is not a number"], ["2.5", null]] as const) assert.equal(checkField(height, get, text, () => "float"), problem);
});
test("the form of an old server's monster has nine drop places, their rate not a percent, and no column twice", () => {
  const fields = formOf("MonsterEx", () => "0").flatMap((g) => g.fields);
  const at = fields.flatMap((x) => x.at.map(placeKey));
  assert.equal(new Set(at).size, at.length);
  for (let n = 1; n <= 9; n++) for (const key of [`grade${n}`, `rate${n}`]) assert.ok(at.includes(JSON.stringify([key])), key);
  const rate = fields.find((x) => x.label === "Rate 1")!;
  assert.equal(checkField(rate, () => "0", "1000000", () => "uint"), null);
  const label = (key: string) => fields.find((x) => placeKey(x.at[0]!) === JSON.stringify([key]))!;
  // Mobs names the columns so; the values are the client's size and body radius (proven on the samples).
  assert.deepEqual([label("day").label, label("size").label, label("image").label], ["Size", "Body radius", "Model"]);
  assert.deepEqual(label("attrib").options?.[1], [1, "Fire"]);
});

test("an old client's monster and skill show the server's numbers their files hold, and no column twice", () => {
  for (const [type, keys] of [["Monster", ["hp", "ai", "attacktype1", "attacktype2", "attacktype3", "attackplus3", "questitem"]], ["Skill", ["damage_type", "damage_hp", "time_damage_mp", "added_damage_sp", "heal_hp", "periodic_heal_mp", "defense_value", "limit_hp"]]] as const) {
    const groups = formOf(type, () => "0");
    const at = groups.flatMap((g) => g.fields.flatMap((x) => x.at.map(placeKey)));
    assert.equal(new Set(at).size, at.length, type);
    for (const key of keys) {
      const group = groups.find((g) => g.fields.some((x) => placeKey(x.at[0]!) === JSON.stringify([key])));
      if (type === "Monster") assert.ok(group && SERVER_GROUPS.has(group.name), key); // its window says it over them all (MonsterServer.tsx)
      else assert.match(group?.note ?? "", /The old server takes these values from its database/, key);
    }
  }
});

test("a number that holds an item's type x 1000 + id shows the item's name, and what its 0 is", () => {
  const fieldOf = (typeName: string, column: string) => {
    const groups = formOf(typeName, item(25));
    return [...groups.flatMap((g) => g.fields), ...otherFields(groups, [col(column, "integer", "uint")])].find((f) => keyOf(f.at[0] as Step[]) === keyOf([column]));
  };
  // A mall product's empty slots say nothing, as before: the list's hint says 0 is an empty place.
  for (const [typeName, column, zero] of [["Item", "record20", "none"], ["CashItem", "item_id", undefined]] as const) {
    const f = fieldOf(typeName, column);
    assert.ok(f, `${typeName} ${column} is in the form`);
    assert.equal(nameShown(f, "25043", "25:43 Copper Pants"), "25:43 Copper Pants");
    assert.equal(nameShown(f, "0", undefined), zero, `${typeName} ${column}`);
    assert.equal(nameShown(f, "99999", "no row"), "no row");
  }
  // Another reference's 0 may be a row of its own.
  assert.equal(nameShown({ label: "Mesh", at: [["mesh"]] }, "0", "body.3DC"), "body.3DC");
});

test("only the item's enchant material search (ITEM record20) asks for category 25, whose types all have five digits", () => {
  const materials = materialSearch("ITEM", "record20");
  assert.deepEqual(materials, { category: 25, words: "Enchant materials: the game's consumables" });
  for (const type of typesOf(materials!.category)) assert.ok(type >= 10 && type <= 99, `type ${type} has five digits`);
  for (const [schema, column] of [["NPCQ", "type_id"], ["CASH", "item_id"], ["sBAS", "itemid"], ["ITEM", "record1e"]]) assert.equal(materialSearch(schema!, column!), null, `${schema} ${column}`);
});

test("a typed enchant material that is no consumable is shown in the warn tone", () => {
  for (const consumable of ["25043", "78043", "94003"]) assert.equal(notConsumable(consumable), false, consumable);
  assert.equal(notConsumable("45001"), true);
  // 0 and numbers of other lengths are no material at all: "none", not a warning.
  for (const none of ["0", "1021", "100043"]) assert.equal(notConsumable(none), false, none);
});

test("an old client's monster always has the server's groups: its own copies to edit, the rest read from a source", () => {
  const older = ["hp", "ai", "questitem", "attacktype1", "attacktype2", "attacktype3", "attackplus3"].map((key) => ({ key, ty: "ubyte" }));
  const groups = placed(formOf("Monster", () => undefined), older);
  const server = groups.filter((g) => SERVER_GROUPS.has(g.name));
  assert.deepEqual(server.map((g) => g.name), ["Stats", "Rewards", "Drops", "Attack 1", "Attack 2", "Attack 3", "Resistances"]);
  const at = (name: string, label: string) => server.find((g) => g.name === name)!.fields.find((f) => f.label === label)?.at;
  assert.deepEqual(at("Stats", "HP"), [["hp"]]);
  assert.deepEqual(at("Stats", "Defense"), [[SERVER, "defense"]]);
  assert.deepEqual(at("Rewards", "Gold"), [[SERVER, "money1"]]);
  assert.deepEqual(at("Rewards", "Quest item"), [["questitem"]]);
  assert.deepEqual(at("Stats", "Obelisk"), [["attackplus3"]]);
  assert.equal(server.find((g) => g.name === "Drops")!.fields.length, 18);
  assert.equal(server.find((g) => g.name === "Resistances")!.fields.length, 21);
});

test("the same special number is named by the kind of item: a lapis, a pet, a mount, a used item", () => {
  const field = (type: number) => itemForm(item(type)).flatMap((g) => g.fields).find((f) => placeKey(f.at[0]!) === '["special"]')!;
  const name = (type: number, n: number) => field(type).options!.find(([v]) => v === n)?.[1];
  assert.deepEqual([212, 213, 214, 216].map((n) => name(120, n)), ["Collects gold", "Collects items", "Collects items and gold", "Prevents EXP gain"]);
  assert.deepEqual([205, 212, 214, 220, 242].map((n) => name(30, n)), ["Pain: stuns (level 6)", "Blindside: no physical attacks (level 7)", "Silent: no magic attacks (level 6)", "Panic: less defense (level 6)", "Slumber: sleeps (level 7)"]);
  assert.equal(name(30, 213), undefined);
  assert.deepEqual([name(100, 220), name(125, 219), name(101, 216)], ["Teleport to Boltagate Keep", "Carriage: cannot jump", "Prevents EXP gain"]);
  assert.deepEqual([name(25, 1), name(30, 1), name(25, 8)], ["Cures Sleep", "Causes or blocks Sleep", "Blocks one Death attack"]);
  assert.equal(name(100, 121), undefined, "nobody knows 121");
});

test("an original client's form shows what official files prove", () => {
  const field = (typeName: string, key: string, type = 25) =>
    formOf(typeName, item(type)).flatMap((g) => g.fields).find((f) => f.at.some((p) => placeKey(p) === JSON.stringify([key]) || (!Array.isArray(p) && `${p.byte}` === key)))!;
  const name = (typeName: string, key: string, n: number) => field(typeName, key).options!.find(([v]) => v === n)?.[1];
  // ps0032 0x578DD1: 21 to 23 are its Etain merchants.
  assert.deepEqual([16, 21, 22, 23, 117].map((n) => name("Npc", "merchant_subtype", n)), ["Blacksmith", "Etain coins: weapons", "Etain coins: armor", "Etain coins: all goods", "Vault Guild: auction (unconfirmed)"]);
  assert.deepEqual([9, 15].map((n) => name("Npc", "merchant_subtype", n)), ["Bank teller", "Blacksmith"]);
  assert.equal(name("Item", "special", 0x6b), "Enchant enhancer (unconfirmed); Chinese Episode 8: element badge");
  assert.match(field("Item", "80").hint!, /late Episode 8.*2011 server reads 1 to 6 as the wait/);
  // ps0032 0x4E59FC, EP4 0x6E8C34, EP6.4 0x7ABE2C: the same ten colors.
  assert.equal(field("Item", "record18").hint, undefined);
  assert.match(field("Item", "130", 42).hint!, /7 \+ this many units a second; above 10 it counts as 0/);
  // ps_game_original.exe 0x4BAAA5: places 1 to 6 are a percent, 7 to 9 parts of a million.
  const rates = formOf("MonsterEx", () => "0").flatMap((g) => g.fields).filter((f) => f.label.startsWith("Rate"));
  assert.deepEqual([1, 6, 7, 9].map((n) => rates[n - 1]!.hint), ["Times in 100", "Times in 100", "Times in 1,000,000", "Times in 1,000,000"]);
});

test("a number has one name in each list of values, and an unknown one has none", () => {
  for (const eff of ["0", "1"]) {
    const fields = formOf("Skill", (p) => (p[0] === "type_effect" ? eff : "0")).flatMap((g) => g.fields);
    const of = (key: string) => fields.find((f) => Array.isArray(f.at[0]) && f.at[0][0] === key)!.options!;
    for (const key of ["type_detail", "target_type", "ability_types", "status_type"]) assert.equal(new Set(of(key).map(([n]) => n)).size, of(key).length, key);
    // 93 and 110 are two things: a stat's share in a passive skill, something else in Episode 8's attacks.
    const bonus = (n: number) => of("ability_types").find(([v]) => v === n)?.[1];
    assert.deepEqual([93, 110].map(bonus), eff === "0" ? ["Share of WIS, with the next bonus", "Adds that share to STR: 100 / amount %"] : ["Attack power % (unconfirmed)", undefined]);
    assert.deepEqual([76, 100, 102, 123, 136, 140, 150].filter(bonus), [], "nobody knows these");
    for (let n = 117; n < 142; n++) assert.ok(/\(Chinese Episode 8\)$/.test(bonus(n) ?? "(Chinese Episode 8)"), `bonus ${n}`);
    // 10 is in the Chinese Episode 8 tables; 13 is in no official table.
    assert.deepEqual([10, 13].map((n) => of("target_type").find(([v]) => v === n)?.[1]), ["Everyone in a line to the target (Chinese Episode 8)", "Area around the target (unconfirmed)"]);
    assert.deepEqual([0, 1, 2].map((n) => of("target_type").find(([v]) => v === n)?.[1]), ["None (passive)", "Where the caster stands (trap)", "The caster"]);
  }
  for (const type of [25, 30, 42, 120]) {
    const options = itemForm(item(type)).flatMap((g) => g.fields).find((f) => placeKey(f.at[0]!) === '["special"]')!.options!;
    assert.equal(new Set(options.map(([n]) => n)).size, options.length, `type ${type}`);
  }
});

test("the kinds of damage are named in the skill form and in the old database's skill editor, from one list", () => {
  assert.deepEqual([0, 4, 7].map((n) => DAMAGE_KINDS[n]![1]), ["The amount, whatever the defense", "% of the target's maximum", "Attack + REC + amount"]);
  const client = formOf("Skill", () => "0").flatMap((g) => g.fields);
  assert.equal(client.find((f) => placeKey(f.at[0]!) === '["damage_type"]')!.options, DAMAGE_KINDS);
  assert.equal(client.find((f) => placeKey(f.at[0]!) === '["time_damage_type"]')!.options, OVER_TIME_KINDS);
  assert.ok(!OVER_TIME_KINDS.some(([n]) => n === 1), "the server has no such kind");
  const editor = readFileSync(new URL("../../src/features/legacy/SkillEditor.tsx", import.meta.url), "utf8");
  assert.match(editor, /damagetype: \{ options: DAMAGE_KINDS/);
  assert.match(editor, /timedamagetype: \{ options: OVER_TIME_KINDS/);
  assert.match(editor, /CHOICES\[c\.name\.toLowerCase\(\)\]/);
});

// ---- what ps0032 (Episode 8), and the older clients where said, prove of an original client's rows ----

const fieldAt = (typeName: string, get: Get, key: string): Field | undefined =>
  formOf(typeName, get).flatMap((g) => g.fields).find((f) => f.at.some((p) => (Array.isArray(p) ? p.join(".") : `${p.byte}`) === key));
/** The same row in an Episode 8 client. */
const ep8 = (get: Get): Get => Object.assign((path: Step[]) => get(path), { episode8: true });

test("an Episode 8 client is known by its index; an older one and a file of the disk are not it", () => {
  const archives = { archives: { 1: {}, 2: { client: { version: 0 } }, 3: { client: { version: 1 } } } };
  assert.deepEqual([0, 1, 2, 3].map((archiveId) => isEpisode8(archives, { archiveId })), [false, false, false, true]);
});

test("an Episode 8 client's lapis and lapisia show whether they fit wings", () => {
  for (const type of [30, 98, 95]) {
    const wings = fieldAt("Item", ep8(item(type)), "96")!;
    assert.deepEqual([wings.label, wings.control, wings.set], ["Wings", "flag", "Fits"]);
    // Episode 4's and 5's 81 bytes open widened to 134 (item_ep5.rs), so the byte reads 0 there too: the episode decides.
    assert.equal(fieldAt("Item", item(type), "96"), undefined);
  }
  assert.equal(fieldAt("Item", ep8(item(17)), "96"), undefined);
});

test("an original client's pet shows no critical damage from its record", () => {
  assert.match(fieldAt("Item", item(120), "96")!.hint!, /ItemAddOptionData\.xml/);
  assert.deepEqual(itemTooltip(item(120, { 96: 50 })).lines.map((l) => l.text), []);
});

test("an Episode 8 quest's kinds 7 to 9 are named, the unknown ones say so", () => {
  const kinds = fieldAt("Quest", ep8(() => "0"), "end_type")!.options!;
  assert.deepEqual(kinds.map(([n]) => n), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
  assert.match(kinds[7]![1], /^Enchant an item/);
  assert.match(kinds[8]![1], /lapis/);
  assert.match(kinds[9]![1], /^Remodel an item/);
  for (const n of [4, 5, 6, 10, 11]) assert.equal(kinds[n]![1], `Unknown kind ${n}`);
  const old = fieldAt("Quest", () => "7", "end_type")!;
  assert.deepEqual(old.options!.map(([n]) => n), [0, 1, 2, 3]);
  // A kind the list does not offer shows as its number, is accepted as it is, and is written by no edit of another field.
  assert.equal(readField(old, () => "7"), "7");
  assert.equal(choiceLabel(old.options!, "7"), "7");
  assert.equal(checkField(old, () => "7", "7", () => "ubyte"), null);
  assert.deepEqual(writeField(old, () => "7", "7"), [{ path: ["end_type"], text: "7" }]);
});

test("an original weapon's effect is one of four files, and 0 is one of them", () => {
  const row = (effect: string): Get => (p) => ({ has_trail: "false", effect })[String(p[0])];
  const group = (get: Get) => formOf("MappingEntry", get).find((g) => g.name === "Weapon effect and trail")!;
  assert.deepEqual(group(row("0")).fields[0]!.options!.map(([n, name]) => `${n} ${name}`), ["-1 None", "0 item_L.EFT", "1 item_F.EFT", "2 item_E.EFT", "3 item_W.EFT"]);
  assert.deepEqual(["-1", "0", "3", "4"].map((e) => group(row(e)).folded), [true, false, false, false]);
  assert.equal(group(() => undefined).folded, true, "a body part has no effect");
});

test("an original client's numbers are called what its exe does with them", () => {
  assert.equal(fieldAt("Item", item(1), "record18")!.hint, undefined);
  // The item groups and the bonuses: Episode 8's game alone; the neutral words where the episode is another or not known.
  const kinds = (episode8?: boolean) => [122, 126, 127, 128, 129, 130, 131].map((t) => itemKind(t, episode8));
  assert.deepEqual(kinds(true), ["Wings", "Consumable", "Consumable", "Quest item", "Quest item", "Consumable", "Consumable"]);
  assert.deepEqual(new Set([...kinds(false), ...kinds()]), new Set(["Item"]));
  assert.equal(subtitleOf("Item", ep8(item(128))), "Quest item (type 128, id 0, item ID 128000)");
  assert.equal(subtitleOf("Item", item(128)), "Item (type 128, id 0, item ID 128000)");
  const wings = (get: Get) => formOf("Item", get).some((g) => g.name === "Wings");
  assert.deepEqual([wings(ep8(item(122))), wings(item(122))], [true, false]);
  const bonus = (n: number, get: Get) => fieldAt("Skill", get, `ability_types.${n - 1}`)!.hint;
  assert.equal(bonus(3, ep8(() => "0")), undefined);
  assert.match(bonus(4, ep8(() => "0"))!, /takes them away again/);
  assert.equal(bonus(4, () => "0"), "Range and cooldown work only as bonus 1 to 3");
  const solid = () => fieldAt("MappingEntry", () => "0", "alpha")!.options!.map(([, n]) => n);
  assert.deepEqual(solid(), ["Cut out where the texture is clear", "Solid, with a shine", "Solid, with a shine"]);
});

test("the newer Episode 8 client's sigils and weapon skins are kinds of their own, and a skin's form edits its skin", () => {
  assert.equal(itemKind(140, true), "Sigil");
  assert.deepEqual([201, 215, 219, 234].map((t) => itemKind(t, true)), Array(4).fill("Weapon skin"));
  assert.equal(itemKind(201), "Item", "an older client has no such type");
  const get = Object.assign((p: (string | number)[]) => (p[0] === "key" ? (213 << 8) | 1 : 0), { episode8: true }) as unknown as Get;
  const skin = formOf("Item", get).find((g) => g.name === "Weapon skin");
  assert.deepEqual(skin?.fields.map((f) => [f.label, f.at]), [["Skin", [{ list: "fixed_record", byte: 114, size: 4 }]]]);
});
