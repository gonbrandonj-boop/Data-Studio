// Every row type of the built-in layout (tables/legacy_layout.rs, the one source of the tables' fields) against the
// record editor's forms: that every row type has a form, that a form names only fields its row has, that every field of a
// row has a place (in the form, or under its own name after it), and which fields no form names and what each says. The lists here are the
// documented exceptions: a new table, field or form changes one of them on purpose.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { otherFields, type Get, type Group } from "../../src/features/record/form.ts";
import { FORMS, formOf } from "../../src/features/record/forms.ts";
import { noted, noteOf, NOTES, NOT_KNOWN, smallForms } from "../../src/features/record/smallForms.ts";
import type { ColumnView } from "../../src/lib/api.ts";

const layout = readFileSync("crates/studio-tables/src/tables/legacy_layout.rs", "utf8");
const fbs = /const FBS: &str = r#"([\s\S]*?)"#;/.exec(layout)![1]!.replace(/\/\/[^\n]*/g, "");
/** Each table and struct of the layout: its fields and their types, in order. */
const TYPES = new Map<string, [string, string][]>();
for (const m of fbs.matchAll(/(?:table|struct) (\w+) \{([^}]*)\}/g)) TYPES.set(m[1]!, [...m[2]!.matchAll(/(\w+)\s*:\s*([^;=]+)/g)].map((x) => [x[1]!, x[2]!.trim()]));
/** The types a list holds: the rows a record editor opens. */
const ROWS = new Set<string>();
for (const fields of TYPES.values()) for (const [, type] of fields) { const inner = /^\[(\w+)\]$/.exec(type); if (inner && TYPES.has(inner[1]!)) ROWS.add(inner[1]!); }

const declared = (type: string): string[] => TYPES.get(type)!.map(([name]) => name);
const columns = (type: string): ColumnView[] => declared(type).map((key) => ({ key, kind: "int" }) as unknown as ColumnView);
/** The fields a form's groups are stored in. */
const named = (groups: Group[]): string[] => groups.flatMap((g) => g.fields.flatMap((f) => f.at.map((p) => (Array.isArray(p) ? String(p[0]) : p.list))));
/** A form changes with the row's kind: a row of each value of the fields that say it. */
const KINDS = ["type", "kind", "start_type", "end_type", "type_effect", "special"];
const variants = (): Get[] => [() => undefined, ...KINDS.flatMap((key) => Array.from({ length: 256 }, (_, v): Get => (path) => (path.length === 1 && path[0] === key ? String(v) : undefined)))];
/** Every field a type's form names, whatever the row's kind. */
const everNamed = (type: string): Set<string> => new Set(variants().flatMap((get) => named(formOf(type, get))));

test("the layout is read whole: every table and struct, and the rows the lists hold", () => {
  assert.equal(TYPES.size, layout.match(/^(?:table|struct) \w+/gm)!.length);
  assert.ok(TYPES.size > 50 && ROWS.size > 30, `${TYPES.size} types, ${ROWS.size} row types`);
  assert.deepEqual(declared("DualLayerClothes"), ["index", "parts"]);
  assert.equal(declared("Item").length > 30, true);
});

test("every form is of a row type of the layout, and every row type has one but a table by its own columns", () => {
  assert.deepEqual(Object.keys(FORMS).filter((type) => !ROWS.has(type)), []);
  // `Columns` is a table the studio has no form for: its columns are its file's, given when it is opened.
  assert.deepEqual([...ROWS].filter((type) => !FORMS[type]).sort(), ["Columns"]);
  assert.deepEqual(declared("Columns"), [], "the layout names none of its fields");
  // A table of another layout has no form: the raw route is whole, each of its fields a field of its own.
  for (const type of Object.keys(smallForms)) assert.deepEqual(otherFields([], columns(type)).map((f) => String((f.at[0] as string[])[0])), declared(type), type);
});

test("the nine small row types: their forms name every field they have, each with words of its own", () => {
  assert.deepEqual(Object.keys(smallForms).sort(), ["CashItem", "ClothCape", "ClothMeshRef", "ItemQuestLink", "KillStatusCountry", "ModelEvent", "ModelPart", "Name", "SetBonus"]);
  for (const type of Object.keys(smallForms)) {
    const groups = formOf(type, () => undefined);
    assert.deepEqual(named(groups).sort(), declared(type).sort(), `${type}: every field, once`);
    for (const f of groups.flatMap((g) => g.fields)) assert.ok(f.hint && f.hint.length > 10, `${type} ${f.label}: said what it is`);
    for (const g of groups) assert.ok(g.name && !/^(Values|Other values)$/.test(g.name), `${type}: a group of its own`);
  }
  // A number the studio only has a name for says so, and is not given a meaning.
  const cape = formOf("ClothCape", () => undefined).flatMap((g) => g.fields);
  for (const key of ["mass_mode", "columns", "rows", "attach_column", "attach_row", "attach_column_span", "attach_row_span", "rest"]) assert.ok(cape.find((f) => (f.at[0] as string[])[0] === key)!.hint!.includes(NOT_KNOWN), key);
});

test("a form names only fields its row has", () => {
  for (const type of Object.keys(FORMS)) {
    const dangling = [...everNamed(type)].filter((key) => !declared(type).includes(key));
    // A monster's form also shows the server's own values of it, which are a monsterEx row's fields, read from there.
    if (type === "Monster") {
      assert.ok(dangling.length > 50, "the server's side of a monster");
      assert.deepEqual(dangling.filter((key) => !declared("MonsterEx").includes(key)), [], "Monster: only monsterEx's fields beside its own");
    } else assert.deepEqual(dangling, [], type);
  }
});

test("every field of a row has a place, whatever its kind: in its form, or under its own name after it", () => {
  for (const type of Object.keys(FORMS)) {
    for (const get of variants()) {
      const groups = formOf(type, get);
      const placed = new Set([...named(groups), ...named([{ name: "Other values", fields: otherFields(groups, columns(type)) }])]);
      assert.deepEqual(declared(type).filter((key) => !placed.has(key)), [], type);
    }
  }
});

test("the fields no form names are these: they keep their own names under Other values", () => {
  const unnamed: Record<string, string[]> = {};
  for (const type of Object.keys(FORMS)) {
    const used = everNamed(type);
    const rest = declared(type).filter((key) => !used.has(key));
    if (rest.length > 0) unnamed[type] = rest;
  }
  assert.deepEqual(unnamed, {
    MonsterEx: ["unused"],
    // `key` is the row's own number (type and id). No item file holds `record_a8`: it is the tooltip's "Critical
    // damage +N%" (the client of 2026: 0x14013D5C0, message 5636), which the game takes from ItemAddOptionData.xml's
    // CriticalHitDamage column (its loader writes the item's +212). `cast_time` is Episode 8's `casttime` column
    // (0x14004BA90: the item's +152); no reader of it was found, so no form says what it does.
    Item: ["key", "record_a8", "cast_time"],
    // Two numbers no monster file holds: the nameplate's classification, and FunctionalPetSize.xml's DyeingSize
    // (the client of 2026, 0x1400E3590), which is changed in that file's own table.
    Monster: ["classification", "dyeing_size"],
    SkillGroup: ["id"],
    Skill: ["id", "level", "tactic_zone_bound"],
    Npc: ["key", "movement_distance", "movement_timing"],
    Quest: ["id", "cg", "og", "ig", "party_flags", "minimum_time", "start_time", "keep_time"],
    QuestResult: ["need_item_id", "need_time", "need_hg", "need_vg"],
    SetItem: ["id"],
    KillStatusLevel: ["slot", "index"],
  });
});

test("a field no form names says what is known of it, or that it is not known; the notes are of such fields only", () => {
  for (const type of Object.keys(FORMS)) {
    const used = everNamed(type);
    const rest = declared(type).filter((key) => !used.has(key));
    const fields = noted(type, otherFields(formOf(type, () => undefined), columns(type)));
    for (const f of fields) assert.ok(f.hint, `${type} ${f.label}`);
    for (const key of rest) assert.ok(noteOf(type, key).length > 20, `${type}.${key}`);
    // A note is not left behind when a form takes its field, and is of a field the layout has.
    for (const key of Object.keys(NOTES[type] ?? {})) assert.ok(rest.includes(key), `${type}.${key} has a note and a place in a form, or is no field`);
  }
  assert.deepEqual(Object.keys(NOTES).filter((type) => !FORMS[type]), []);
  // Unknown stays unknown: a number with no evidence says so in the same words everywhere.
  for (const [type, key] of [["Skill", "unknown04"], ["Skill", "unknown07"], ["Npc", "movement_distance"], ["Quest", "cg"], ["Monster", "classification"], ["MonsterEx", "unused"]] as const) assert.equal(noteOf(type, key), NOT_KNOWN, `${type}.${key}`);
  // The table's own note comes first.
  const own = noted("Monster", [{ label: "Colortype", at: [["colortype"]], hint: "the table's words" }]);
  assert.equal(own[0]!.hint, "the table's words");
});
