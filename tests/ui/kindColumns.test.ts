// The item list's columns by kind: which ones matter (kindColumns.ts), and that each header says what the record form does.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { CellKind, ColumnView, GridView } from "../../src/lib/api.ts";
import { itemForm } from "../../src/features/record/item.ts";
import { kindColumns } from "../../src/features/record/kindColumns.ts";
import { nameView } from "../../src/features/record/names.ts";
import { chipFilter, withKeys, type Chip } from "../../src/features/table/filters.ts";
import { choose, quickFilters } from "../../src/features/table/quick.ts";

const KEYS = ("key name description icon model stroke special required_level family jobs mode quality stack_maximum word24 record26 record69 record5c record50 record08 record4c slots weapon_effect record16 record1c record1e " +
  "record20 record27 record2a record54 record18 restore record09 attack_range cast_time").split(" ");
const RECORD = "attack attack_spread defense resistance str dex rec int wis luc absorption move_speed element set_id random_stats arg10".split(" ");
const col = (key: string, partOf?: string): ColumnView => ({ key, step: key, ty: "", kind: (key === "jobs" || key === "restore" ? "numbers" : "integer") as CellKind, editable: true, note: "", fixedLen: null, ...(partOf && { partOf }) });
const COLUMNS = [...KEYS.map((k) => col(k)), ...RECORD.map((k) => col(k, "fixed_record")), ...["type", "type_id", "item_id"].map((k) => col(k, "key"))];
const raw = { path: ["items"], kind: "tables", typeName: "Item", columns: COLUMNS, rows: [] } as unknown as GridView;

function tab(kind: string, slot?: string): ColumnView[] {
  let chips: Chip[] = [];
  for (const [id, choice] of [["kind", kind], ["slot", slot]] as const) if (choice) chips = choose("ITEM:items", chips, quickFilters("ITEM:items", chips).find((q) => q.id === id)!, choice);
  return nameView(raw, chips.map(chipFilter).join(", ")).columns;
}
const titles = (columns: ColumnView[]) => Object.fromEntries(columns.filter((c) => c.place !== undefined).map((c) => [c.key, c.title]));

test("every kind's tab but Other shows fewer columns, all of them the table's, and Other and All show them all", () => {
  for (const { id } of quickFilters("ITEM:items", [])[0]!.choices) {
    const shown = tab(id).filter((c) => c.place !== undefined).length;
    assert.ok(id === "other" ? shown === 0 : shown >= 7 && shown <= 33, `${id}: ${shown} of ${COLUMNS.length}`);
  }
  assert.ok(nameView(raw).columns.every((c) => c.place === undefined));
  for (let type = 0; type < 256; type++) for (const key of kindColumns([type]) ?? []) assert.ok(COLUMNS.some((c) => c.key === key), key);
});

test("a header says what the column means for the kind, in the record form's words", () => {
  for (const [kind, slot, type] of [["weapons", undefined, 1], ["mounts", undefined, 42], ["lapis", "Lapis", 30], ["lapis", "Lapisia", 95], ["pets", undefined, 120]] as const) {
    const form = itemForm((path) => (path.length === 1 && path[0] === "key" ? String(type * 256) : undefined)).filter((g) => !g.folded).flatMap((g) => g.fields);
    const shown = titles(tab(kind, slot));
    for (const key of ["record27", "attack_range", "record2a", "word24", "weapon_effect", "record1c", "quality"]) {
      if (!(key in shown)) continue;
      assert.equal(shown[key], form.find((f) => JSON.stringify(f.at[0]) === JSON.stringify([key]))?.label, `${kind} ${key}`);
    }
  }
  // Each meaning is the server's (item.ts): how it reads ReqVg by the item's effect, ReqRec of a lapisia, Quality of a quest item.
  const labels = (type: number, special = 0) => itemForm((path) => (path[0] === "key" ? String(type * 256) : path[0] === "special" ? String(special) : undefined)).flatMap((g) => g.fields.map((f) => f.label));
  for (const [type, special, label] of [[25, 0x24, "Linking success"], [25, 0x3a, "Extraction success"], [25, 0x66, "Adds to the success"], [25, 0x6a, "Adds to the success"], [25, 0x68, "Gatekeeper"], [95, 0, "Enchant success"], [27, 0, "Drop chance"]] as const)
    assert.ok(labels(type, special).includes(label), label);
  assert.ok(!labels(1).includes("Drop chance"));
  // What the 2011 server does not read says so in an old client's form, under the same name.
  assert.equal(titles(tab("lapis", "Lapisia")).weapon_effect, "Enchant success");
  const old = itemForm((path) => (path[0] === "key" ? "6400" : path[0] === "special" ? "104" : undefined)).flatMap((g) => g.fields).find((f) => f.label === "Gatekeeper");
  assert.match(old!.hint!, /2011 server does not read it/);
  assert.deepEqual([titles(tab("weapons")).record2a, titles(tab("mounts")).record2a, titles(tab("mounts")).record27], ["Attack speed", "Summon time", "Wait after dismounting"]);
});

test("a tab of two kinds names a column for both; one with more meanings keeps its plain name", () => {
  const lapis = titles(tab("lapis"));
  assert.equal(lapis.record27, "Lapis grade / Enchant cost grade");
  assert.equal(lapis.record1c, "Lowest item level", "only a lapis gives it a meaning");
  for (const name of ["Lapis grade", "enchant cost grade", "Lapis grade / Enchant cost grade"]) assert.equal(withKeys(`${name}>5`, tab("lapis")), "record27>5", name);
  assert.equal(withKeys("Enchant success>5", tab("lapis")), "weapon_effect>5");
  assert.equal(titles(tab("consumables")).attack_range, "Skill it casts");
  const mixed = nameView(raw, "key@256..511|7680..7935|24320..24575|10752..11007").columns;
  assert.equal(mixed.find((c) => c.key === "record2a")!.title, undefined);
});

test("the newer Episode 8 client's sigils and weapon skins have tabs, and a skin's shows its skin", () => {
  const kinds = quickFilters("ITEM:items", [])[0]!.choices;
  assert.deepEqual(kinds.filter((c) => ["sigils", "skins"].includes(c.id)).map((c) => [c.name, c.value]), [
    ["Sigils", "35840..36095"],
    ["Weapon skins", "51456..55295|56064..56319|59904..60159"],
  ]);
  const shown = (kind: string) => tab(kind).filter((c) => c.place !== undefined).map((c) => c.key);
  assert.ok(shown("skins").includes("arg10"));
  assert.ok(!shown("sigils").includes("arg10"));
  assert.ok(!shown("wings").includes("arg10"), "a wing's model is its form's");
});
