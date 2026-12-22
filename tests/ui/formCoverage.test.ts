// Every row type of the built-in layout (tables/legacy_layout.rs, the one source of the tables' fields) against the
// record editor's forms: which types have a form, that a form names only fields its row has, that every field of a row
// has a place (in the form, or under its own name after it), and which fields no form names. The lists here are the
// documented exceptions: a new table, field or form changes one of them on purpose.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { otherFields, type Get, type Group } from "../../src/features/record/form.ts";
import { FORMS, formOf } from "../../src/features/record/forms.ts";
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

test("every form is of a row type of the layout, and the row types without one are these", () => {
  assert.deepEqual(Object.keys(FORMS).filter((type) => !ROWS.has(type)), []);
  // No form: every column stands under its own name. Each is a short list inside a row whose own form or editor shows
  // it (a product's items, a set's bonuses, a model's parts and events, a list of names), or a row of numbers alone.
  const none = ["CashItem", "ClothCape", "ClothMeshRef", "ItemQuestLink", "KillStatusCountry", "ModelEvent", "ModelPart", "Name", "SetBonus"];
  assert.deepEqual([...ROWS].filter((type) => !FORMS[type]).sort(), none);
  // The raw route is whole: without a form, each of its fields is a field of its own.
  for (const type of none) assert.deepEqual(otherFields([], columns(type)).map((f) => String((f.at[0] as string[])[0])), declared(type), type);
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
    // `key` is the row's own number (type and id); the two others are read by no item kind's form.
    Item: ["key", "record_a8", "cast_time"],
    // Episode 8's colour of a monster and two numbers no reader of them was found for.
    Monster: ["classification", "dyeing_size", "colortype", "colorhue", "colorsaturation", "colorlight"],
    SkillGroup: ["id"],
    Skill: ["id", "level", "unknown04", "unknown07", "tactic_zone_bound"],
    Npc: ["key", "movement_distance", "movement_timing"],
    Quest: ["id", "cg", "og", "ig", "party_flags", "minimum_time", "start_time", "keep_time"],
    QuestResult: ["need_item_id", "need_time", "need_hg", "need_vg"],
    SetItem: ["id"],
    KillStatusLevel: ["slot", "index"],
  });
});
