import assert from "node:assert/strict";
import { test } from "node:test";
import type { NewRowPlan } from "../../src/lib/api.ts";
import { cloneName, cloneOf, cloneWhere, looksUnused, overWords } from "../../src/components/cloneRules.ts";

const SWORD = (1 << 8) | 1;
const plan = (more: Partial<NewRowPlan> = {}): NewRowPlan => ({ id: (1 << 8) | 4, at: 2, free: 253, samples: [{ row: 0, key: SWORD, name: "Short Sword" }, { row: 2, key: 259, name: "Axe" }], kinds: [], newer: true, of: "ITEM:items", ...more });

test("a copy gets the plan's next free number, said as the game knows it", () => {
  assert.deepEqual(cloneOf("item", plan(), 2, 259), { way: "new", id: "1:4 (key 260)" });
  assert.deepEqual(cloneOf("monster", plan({ id: 2 }), 0), { way: "new", id: "2" });
  assert.deepEqual(cloneOf("skill", plan({ id: 3 }), 0), { way: "new", id: "3" });
});

test("a row is taken for unused by its name only: none, or question marks and digits", () => {
  for (const name of [null, "", "  ", "???", "???007", "?1"]) assert.ok(looksUnused(name), String(name));
  for (const name of ["Axe", "??? Sword", "007", "Who?", "?a"]) assert.ok(!looksUnused(name), name);
});

test("an item type with no id left offers its rows that look unused, never the row shown or another type's", () => {
  const full = plan({
    free: 0,
    samples: [
      { row: 0, key: SWORD, name: "Short Sword" }, { row: 1, key: 258, name: "???002" }, { row: 2, key: 259, name: "Axe" }, { row: 3, key: 260, name: null },
      { row: 9, key: (6 << 8) | 5, name: "???005" }, // a row of the type this one behaves as
    ],
  });
  const got = cloneOf("item", full, 0, SWORD);
  assert.deepEqual(got.way === "over" && got.rows.map((s) => s.row), [1, 3]);
  assert.equal(overWords(full.samples[1]!), "1:2 · ???002");
  assert.equal(overWords(full.samples[3]!), "1:4 · (no name)");
  // The row shown is unnamed itself: it is not written over itself.
  assert.deepEqual((cloneOf("item", full, 3, 260) as { rows: { row: number }[] }).rows.map((s) => s.row), [1]);
});

test("a full type without such a row, a full list, and a row the table would not copy say why", () => {
  const named = plan({ free: 0 });
  assert.match((cloneOf("item", named, 2, 259) as { why: string }).why, /none of them looks unused/);
  assert.match((cloneOf("monster", plan({ free: 0 }), 0) as { why: string }).why, /list is full/);
  assert.match((cloneOf("item", plan(), 1, 258) as { why: string }).why, /cannot be copied/);
});

test("the words say that no other record's number moves", () => {
  assert.match(cloneWhere("item"), /next free id of the same type/);
  assert.match(cloneWhere("monster"), /the copy is the last one/);
  assert.equal(cloneName("  Wolf "), "Wolf");
});
