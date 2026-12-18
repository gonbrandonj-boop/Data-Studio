import { test } from "node:test";
import assert from "node:assert/strict";
import type { CellKind, ColumnView, GridView } from "../../src/lib/api.ts";
import { chipFilter, type Chip } from "../../src/features/table/filters.ts";
import { choose, chosen, DRAG_START, dragScroll, heldKinds, quickFilters, strays } from "../../src/features/table/quick.ts";
import { builtinViews, QUICK_LISTS, readLayout, withQuick } from "../../src/features/table/views.ts";
import { nameView } from "../../src/features/record/names.ts";
import { shownKey } from "../../src/lib/format.ts";

const ITEMS = "ITEM:items";
const NONZERO = "1..4294967295";
const pick = (list: string, chips: Chip[], id: string, choice: string | null) => choose(list, chips, quickFilters(list, chips).find((q) => q.id === id)!, choice);
const has = (chip: Chip, type: number) => chip.value.split("|").some((r) => ((lo, hi) => type * 256 >= lo! && type * 256 <= hi!)(...(r.split("..").map(Number) as [number, number])));

test("an item is shown by its type, type id and ItemID, anything else by its id", () => {
  assert.equal(shownKey("item", 45 * 256 + 3), "45:3 (45003)");
  assert.equal(shownKey("quest", 300), "300");
  assert.equal(shownKey("map", "x"), "x");
});

test("every item type is in exactly one kind", () => {
  const kinds = quickFilters(ITEMS, [])[0]!.choices;
  for (let type = 0; type < 256; type++) assert.equal(kinds.filter((k) => has(k as unknown as Chip, type)).length, 1, `type ${type}`);
  const kindOf = (type: number) => kinds.find((k) => has(k as unknown as Chip, type))!.id;
  // Light and Fury gear, Episode 8 types, bracelets 97, lapis 98, consumables 101.
  assert.deepEqual([1, 65, 184, 66, 81, 175, 37, 97, 98, 95, 125, 150, 101, 99, 28].map(kindOf), [
    "weapons", "weapons", "weapons", "armor", "armor", "armor", "accessories", "accessories", "lapis", "lapis", "mounts", "costumes", "consumables", "materials", "other",
  ]);
});

test("a new kind keeps the class and drops the slot it does not have", () => {
  let chips: Chip[] = [{ key: "level", op: "gt", value: "5" }];
  assert.deepEqual(quickFilters(ITEMS, chips).map((q) => q.id), ["kind", "names"]);
  chips = pick(ITEMS, chips, "kind", "weapons");
  chips = pick(ITEMS, pick(ITEMS, chips, "slot", "Bow"), "class", "3");
  assert.deepEqual(chips.slice(2).map(chipFilter), ["key@3328..3583|15872..16383|47104..47359", "jobs[3]@1..4294967295"]);
  chips = pick(ITEMS, chips, "kind", "armor");
  assert.deepEqual([chosen(chips, "kind"), chosen(chips, "slot"), chosen(chips, "class")], ["armor", null, "3"]);
  chips = pick(ITEMS, chips, "kind", "lapis");
  assert.equal(chosen(chips, "class"), null);
  assert.deepEqual(pick(ITEMS, chips, "kind", null), [{ key: "level", op: "gt", value: "5" }]);
});

test("a quick chip no filter offers is shown, and stays until it is removed", () => {
  const old: Chip = { key: "key", op: "in", value: "1..2", quick: "kind:gone" };
  assert.deepEqual(strays(ITEMS, [old]), [old]);
  assert.deepEqual(pick(ITEMS, [old], "names", "named").map(chipFilter), ["key@1..2", 'name_text!~"??"']);
});

const col = (key: string, kind: CellKind, more?: Partial<ColumnView>): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null, ...more });
test("columns get the forms' titles, and numbers their names by the item's kind", () => {
  const columns = [col("key", "integer"), col("record4c", "integer"), col("family", "integer"), col("jobs", "numbers"), col("restore", "numbers"), col("str", "integer", { partOf: "fixed_record" }), col("record99", "integer"), col("name_text", "utf8"), col("type", "integer", { partOf: "key" }), col("type_id", "integer", { partOf: "key" })];
  const row = (...texts: string[]) => ({ index: 0, step: 0, label: "0", cells: texts.map((text, i) => ({ text, kind: columns[i]!.kind, absent: false, editable: true })) });
  const raw = { path: ["items"], kind: "tables", typeName: "Item", columns, rows: [row(String(45 * 256 + 3), "9", "5", "1 1 1 1 1 1", "1 2 3", "0", "0", "x", "45", "3"), row(String(30 * 256 + 1), "9", "1", "1 0 0 0 0 1", "1 2 3", "0", "0", "y", "30", "1")] } as unknown as GridView;
  const view = nameView(raw);
  assert.deepEqual(view.columns.map((c) => c.title), ["Key", "Purchasing price", "Faction", "Classes", "HP, SP, MP", "STR", undefined, "Name text", "Type", "Type ID"]);
  assert.deepEqual(view.columns.flatMap((c) => c.inside ?? []), [["HP", "restore[0]"], ["SP", "restore[1]"], ["MP", "restore[2]"]]); // for a typed filter
  assert.deepEqual(view.rows.map((r) => [0, 2, 3, 8, 9].map((i) => r.cells[i]!.label)), [
    [undefined, "Fury (Deatheater, Vail)", "All classes", "One-handed sword", undefined],
    [undefined, "Helmets", "Upper armor, Rings", "Lapis", undefined], // a lapis keeps what it fits there
  ]);
  assert.deepEqual(view.rows.map((r) => r.cells[3]!.classes), [true, undefined]); // the grid draws class letters for the first only
  // Lapis only: the same columns are called what a lapis keeps in them.
  const lapis = pick(ITEMS, [{ key: "level", op: "gt", value: "5" }], "kind", "lapis").map(chipFilter).join(", ");
  assert.deepEqual(nameView(raw, lapis).columns.slice(1, 4).map((c) => c.title), ["Purchasing price", "Helmets", "Fits"]);
  assert.equal(raw.rows[0]!.cells[0]!.label, undefined); // the page itself is left as it came
  assert.deepEqual(view.rows[0]!.cells.map((c) => c.text), raw.rows[0]!.cells.map((c) => c.text));
});

test("dragging the kind tabs scrolls them with the mouse; a short move stays a click", () => {
  assert.equal(dragScroll(100, 50, 102), null);
  assert.equal(dragScroll(100, 50, 100 - DRAG_START + 1), null);
  assert.equal(dragScroll(100, 50, 140), 10); // the mouse moves right: the tabs move right, earlier ones show
  assert.equal(dragScroll(100, 50, 60), 90); // the mouse moves left: later tabs show
});

// The skill list's tabs: shStudio's PersoSkillList, NoosSkillList and RawSkillList, here Character, Noss and Raw skills.
const SKILLS = "SKIL:skills";
const tabs = (chips: Chip[]) => quickFilters(SKILLS, chips).find((q) => q.id === "group")!;
const NOSS = ["levels[0].type_show@0", "levels[0].type_detail@1..4294967295"];
const CHARACTER = ["levels[0].type_show@1..4", "levels[0].type_detail@1..4294967295"];

test("the skill list's tabs: Character and Noss skills set two chips each, Raw skills none", () => {
  const q = tabs([]);
  assert.equal(q.as, "tabs");
  assert.deepEqual(quickFilters(SKILLS, []).map((x) => x.id), ["group", "class", "faction", "tab"]); // Class, Faction and Tab stay
  assert.deepEqual(q.choices.map((c) => c.name), ["Character skills", "Noss skills"]);
  assert.equal(q.all?.name, "Raw skills");
  assert.deepEqual(pick(SKILLS, [], "group", "character").map(chipFilter), CHARACTER);
  assert.deepEqual(pick(SKILLS, [], "group", "noss").map(chipFilter), NOSS);
  assert.deepEqual(pick(SKILLS, pick(SKILLS, [], "group", "noss"), "group", null), []);
  // Each tab says its rule in plain words.
  assert.deepEqual([...q.choices.map((c) => c.title), q.all?.title], [
    "Character: skills the game's skill window shows (level 1's Tab is 1 to 4 and its Effect is not None)",
    "Noss: skills the game's skill window never shows (level 1's Tab is 0 and its Effect is not None)",
    "Raw: every skill, also those whose Effect is None",
  ]);
});

test("a skill tab's chips go round: chosen, not stray, replaced whole, and loaded back from a saved view", () => {
  const cls = pick(SKILLS, [], "class", "2");
  let chips = pick(SKILLS, cls, "group", "character");
  assert.equal(chosen(chips, "group"), "character");
  assert.deepEqual(strays(SKILLS, chips), []);
  chips = pick(SKILLS, chips, "group", "noss");
  assert.deepEqual(chips.map(chipFilter), ["levels[0].job_flags[2]@1..4294967295", ...NOSS]); // no Character chip left over
  assert.equal(chosen(chips, "group"), "noss");
  const saved = readLayout(JSON.parse(JSON.stringify({ chips })));
  assert.deepEqual(saved.chips, chips);
  assert.equal(chosen(saved.chips, "group"), "noss");
  assert.deepEqual(strays(SKILLS, saved.chips), []);
  assert.deepEqual(pick(SKILLS, chips, "group", null), cls); // Raw skills: the class stays
  // One chip of the two alone (a view edited by hand) is still the tab's, not a stray.
  assert.deepEqual(strays(SKILLS, chips.slice(0, 2)), []);
});

test("an older skill view loses nothing: the old Tab menu's chip stays offered and shows under Raw skills", () => {
  const old: Chip[] = [{ key: "levels[0].type_show", op: "in", value: "1", label: "Tab: Passive", quick: "tab:1" }, { key: "levels[0].job_flags[0]", op: "in", value: NONZERO, label: "Class: x", quick: "class:0" }];
  const loaded = readLayout(JSON.parse(JSON.stringify({ chips: old }))).chips;
  assert.deepEqual(loaded, old);
  assert.deepEqual(strays(SKILLS, loaded), []);
  assert.equal(chosen(loaded, "group"), null); // Raw skills
  assert.equal(chosen(loaded, "tab"), "1");
  assert.deepEqual(pick(SKILLS, loaded, "group", "character").map(chipFilter), [...old.map(chipFilter), ...CHARACTER]);
});

test("the skill list opens on Character skills; other lists open with no chip", () => {
  const cols = [col("id", "integer"), col("levels", "list")];
  for (const v of builtinViews("SKIL", ["skills"], cols, "id")) {
    assert.equal(chosen(v.layout.chips, "group"), "character", v.id);
    assert.deepEqual(v.layout.chips.map(chipFilter), CHARACTER);
  }
  assert.deepEqual(builtinViews("SKIL", ["npc_skills"], cols, "id")[0]!.layout.chips, []);
  assert.deepEqual(builtinViews("ITEM", ["items"], [col("key", "integer")], "key")[0]!.layout.chips, []);
});

test("Raw skills is kept like any quick choice: a built-in view takes the chosen tab in place of its own", () => {
  const [all, text] = builtinViews("SKIL", ["skills"], [col("id", "integer"), col("name", "utf8")], "id");
  assert.deepEqual(withQuick(all!, []).chips, []); // Raw skills: every row, also on another built-in view
  assert.deepEqual(withQuick(text!, []).chips, []);
  const noss = pick(SKILLS, [], "group", "noss");
  assert.deepEqual(withQuick(all!, noss).chips.map(chipFilter), NOSS); // never both tabs' chips at once
  const mine = { id: "v1", name: "Mine", builtin: false, layout: { ...all!.layout, chips: [] } };
  assert.deepEqual(withQuick(mine, noss).chips, []); // a saved view shows its own chips
});

// Valid rows only: a name that is not `??`; a costume has no name, so one part that is not 0. The filter texts are
// run on rows in session_tests.rs `the_valid_only_filters_keep_the_rows_with_a_name_or_a_part`.
test("monsters, NPC skills, sets and costumes offer Valid only, off until it is chosen", () => {
  const valid = (list: string) => {
    const q = quickFilters(list, []).find((x) => x.id === "valid")!;
    assert.deepEqual(q.choices.map((c) => c.name), ["Valid only"]);
    const chips = pick(list, [], "valid", "valid");
    assert.deepEqual(strays(list, chips), []);
    const saved = readLayout(JSON.parse(JSON.stringify({ chips }))).chips;
    assert.deepEqual(saved, chips, "a saved view keeps it");
    assert.deepEqual(pick(list, chips, "valid", null), []);
    return chips.map(chipFilter).join(", ");
  };
  assert.equal(valid("MONS:monsters"), 'display_name!~"??", display_name!=""');
  assert.equal(valid("SETI:sets"), 'name!~"??", name!=""');
  assert.equal(valid("SKIL:npc_skills"), 'levels[0].description!~"??"');
  assert.equal(valid("DLCL:records"), 'parts!="0 0 0 0 0 0"');
  for (const list of ["MONS:monsters", "SETI:sets", "SKIL:npc_skills", "DLCL:records"]) assert.ok(QUICK_LISTS.includes(list), list);
});

test("NPC skills have Mobs and Raw tabs and a class filter, and open on Raw", () => {
  const list = "SKIL:npc_skills";
  const [group, cls] = quickFilters(list, []);
  assert.deepEqual([group!.as, group!.choices.map((c) => c.name), group!.all?.name], ["tabs", ["Mobs"], "Raw"]);
  assert.deepEqual(pick(list, [], "group", "mobs").map(chipFilter), ["levels[0].type_detail@1..4294967295"]);
  assert.equal(chosen([], "group"), null);
  assert.equal(cls!.id, "class");
  assert.deepEqual(pick(list, pick(list, [], "group", "mobs"), "class", "2").map(chipFilter), ["levels[0].type_detail@1..4294967295", "levels[0].job_flags[2]@1..4294967295"]);
});

test("quest items stand beside the consumables; a view saved as Materials still shows them", () => {
  const names = quickFilters(ITEMS, [])[0]!.choices.map((c) => c.name);
  assert.equal(names[names.indexOf("Consumables") + 1], "Quest items");
  const chips = pick(ITEMS, [], "kind", "materials");
  assert.deepEqual(chips.map(chipFilter), ["key@6912..7167|25344..25599"]); // types 27 and 99
  const old = chips.map((c) => ({ ...c, label: "Kind: Materials" }));
  assert.deepEqual([strays(ITEMS, old), chosen(old, "kind")], [[], "materials"]);
});

test("the Sigils and Weapon skins tabs show only for a table that holds such items", () => {
  const ids = (held?: number[]) => heldKinds(quickFilters("ITEM:items", []), held)[0]!.choices.map((c) => c.id);
  assert.ok(!ids([1, 16, 150]).includes("sigils") && !ids([1, 16, 150]).includes("skins"), "an Episode 6 table");
  assert.ok(ids([1, 140]).includes("sigils") && !ids([1, 140]).includes("skins"));
  assert.ok(ids([214]).includes("skins"));
  assert.ok(ids().includes("sigils"), "a table that says nothing keeps them all");
  assert.ok(ids([1]).includes("pets"), "other kinds stay");
});
