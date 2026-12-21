import assert from "node:assert/strict";
import { test } from "node:test";
import type { ColumnView } from "../../src/lib/api.ts";
import { columnLine, MOST_RECIPES, percentOf, readRecipes, recipesFor, scalable, scaleLine, withinOf, withoutRecipe, withRecipe, writeRecipes, type Recipe } from "../../src/features/table/scale.ts";

const column = (key: string, more: Partial<ColumnView> = {}): ColumnView => ({ key, step: key, ty: "ushort", kind: "integer", editable: true, note: "", fixedLen: null, ...more });
const recipe = (name: string, more: Partial<Recipe> = {}): Recipe => ({ name, of: "MONS:monsters", columns: ["hp"], percent: "110", rounding: "nearest", within: null, ...more });

test("only numbers that can be edited and name no other record are scaled", () => {
  const all = [column("hp"), column("name", { kind: "codePage" }), column("mob_id", { editable: false }), column("model", { refers: "model" as never }), column("rate", { kind: "float" })];
  assert.deepEqual(scalable(all).map((c) => c.key), ["hp", "rate"]);
});

test("a percent is digits with up to four decimals, and never 0", () => {
  assert.deepEqual(percentOf(" 110 % "), { percent: "110" });
  assert.deepEqual(percentOf("112,5"), { percent: "112.5" });
  assert.deepEqual(percentOf("0.0001"), { percent: "0.0001" });
  for (const bad of ["", "abc", "-10", "1e3", "1.23456", "0", "0.0"]) assert.ok("why" in percentOf(bad), bad);
});

test("a level range counts both ends, an empty box is open, and a backwards one is refused", () => {
  assert.deepEqual(withinOf("level", "", ""), { within: null });
  assert.deepEqual(withinOf(null, "1", "9"), { within: null });
  assert.deepEqual(withinOf("level", "30", "40"), { within: { column: "level", from: 30, to: 40 } });
  assert.deepEqual(withinOf("level", "", "40"), { within: { column: "level", from: 0, to: 40 } });
  assert.deepEqual(withinOf("level", "30", ""), { within: { column: "level", from: 30, to: 999_999_999 } });
  assert.ok("why" in withinOf("level", "40", "30"));
  assert.ok("why" in withinOf("level", "a", "30"));
});

test("the line says how many rows are in the range, how many values change and how many were rounded", () => {
  const sample = [{ row: 3, old: "5", new: "6" }];
  assert.equal(scaleLine({ rows: 4, inRange: 4, changes: 0, columns: [{ column: "hp", changes: 0, rounded: 0, without: 0, sample: [] }] }), "4 rows: no value would change.");
  assert.equal(
    scaleLine({ rows: 400, inRange: 12, changes: 20, columns: [{ column: "hp", changes: 12, rounded: 5, without: 0, sample }, { column: "exp", changes: 8, rounded: 0, without: 0, sample }, { column: "sp", changes: 0, rounded: 0, without: 0, sample: [] }] }),
    "12 rows of 400 in the range: 20 values change in 2 columns, 5 of them rounded. One undo step.",
  );
  assert.equal(scaleLine({ rows: 1, inRange: 1, changes: 1, columns: [{ column: "hp", changes: 1, rounded: 0, without: 0, sample }] }), "1 row: 1 value changes in 1 column. One undo step.");
});

test("a column's line counts its changes, the rounded ones and the rows without the value", () => {
  assert.equal(columnLine({ column: "hp", changes: 0, rounded: 0, without: 0, sample: [] }, "HP"), "HP: nothing changes");
  assert.equal(columnLine({ column: "hp", changes: 1200, rounded: 7, without: 1, sample: [] }, "HP"), "HP: 1,200 values, 7 rounded; 1 row has no such value");
});

test("recipes are kept by name for a kind of list, bounded, and read back as written", () => {
  const all = withRecipe([recipe("Harder")], recipe("Easier", { percent: "90.5", rounding: "down", within: { column: "level", from: 1, to: 30 } }));
  assert.deepEqual(all.map((r) => r.name), ["Easier", "Harder"]);
  assert.deepEqual(readRecipes(writeRecipes(all)), all);
  assert.throws(() => withRecipe(all, recipe("Harder")), /already/);
  assert.deepEqual(withRecipe(all, recipe("Harder", { of: "ITEM:items" })).length, 3);
  assert.throws(() => withRecipe(all, recipe(" ")), /name/);
  assert.throws(() => withRecipe(all, recipe("None", { columns: [] })), /cannot be kept/);
  assert.throws(() => withRecipe(all, recipe("Zero", { percent: "0" })), /cannot be kept/);
  const full = Array.from({ length: MOST_RECIPES }, (_, i) => recipe(`r${i}`));
  assert.throws(() => withRecipe(full, recipe("one more")), /remove one first/);
  assert.deepEqual(withoutRecipe(all, recipe("Harder")).map((r) => r.name), ["Easier"]);
});

test("a store this version did not write is refused, so it is never written over", () => {
  assert.deepEqual(readRecipes(null), []);
  assert.throws(() => readRecipes('{"version":2,"recipes":[]}'), /version 2/);
  assert.throws(() => readRecipes("[]"), /version undefined/);
  assert.throws(() => readRecipes('{"version":1,"recipes":[{"name":"x"}]}'), /cannot be read/);
  assert.throws(() => readRecipes("{"), SyntaxError);
});

test("a recipe is offered for its kind of list only, with the columns this list lacks named", () => {
  const all = [recipe("Harder", { columns: ["hp", "attack"], within: { column: "level", from: 1, to: 9 } }), recipe("Items", { of: "ITEM:items" })];
  const got = recipesFor(all, "MONS:monsters", [column("hp"), column("level")]);
  assert.deepEqual(got.map((g) => [g.recipe.name, g.missing]), [["Harder", ["attack"]]]);
  assert.deepEqual(recipesFor(all, "MONS:monsters", [column("hp"), column("attack")])[0]!.missing, ["level"]);
});
