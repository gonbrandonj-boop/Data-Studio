import { test } from "node:test";
import assert from "node:assert/strict";
import type { ColumnView } from "../../src/lib/api.ts";
import { chipError, chipFilter, chipLabel, combineFilter, highlight, opsFor, withKeys } from "../../src/features/table/filters.ts";

test("text chips quote their value", () => {
  assert.equal(chipFilter({ key: "name", op: "contains", value: 'a, "b"' }), 'name~"a, ""b"""');
  assert.equal(chipFilter({ key: "name", op: "not", value: "x" }), 'name!~"x"');
  assert.equal(chipFilter({ key: "name", op: "equals", value: "Sword" }), 'name="Sword"');
  assert.equal(chipFilter({ key: "name", op: "startsWith", value: "Sw" }), 'name^="Sw"');
  assert.equal(chipFilter({ key: "name", op: "empty", value: "" }), 'name=""');
  assert.equal(chipFilter({ key: "name", op: "notEmpty", value: "" }), 'name!=""');
});
test("number chips", () => {
  assert.equal(chipFilter({ key: "level", op: "eq", value: " 5 " }), "level=5");
  assert.equal(chipFilter({ key: "level", op: "gt", value: "5" }), "level>5");
  assert.equal(chipFilter({ key: "level", op: "lt", value: "5" }), "level<5");
  assert.equal(chipFilter({ key: "level", op: "between", value: "10", value2: "20" }), "level>=10, level<=20");
});
test("chipError and chipLabel", () => {
  assert.equal(chipError({ key: "level", op: "gt", value: "abc" }), "level needs a number");
  assert.equal(chipError({ key: "level", op: "between", value: "9", value2: "3" }), "level: the first number is above the second");
  assert.equal(chipError({ key: "name", op: "contains", value: "" }), "name needs some text");
  assert.equal(chipError({ key: "name", op: "empty", value: "" }), null);
  assert.equal(chipLabel({ key: "name", op: "startsWith", value: "Sw" }), "name starts with “Sw”");
  assert.equal(chipLabel({ key: "level", op: "between", value: "10", value2: "20" }), "level 10 – 20");
  assert.equal(chipLabel({ key: "name", op: "notEmpty", value: "" }), "name is not empty");
});
test("combineFilter joins the expression and every chip whose column exists", () => {
  assert.equal(combineFilter(" wolf ", [{ key: "level", op: "gt", value: "5" }], null), "wolf, level>5");
  assert.equal(combineFilter("", [{ key: "gone", op: "gt", value: "5" }], ["level"]), "");
  assert.equal(combineFilter("", [], null), "");
  // A quick filter may look inside a column.
  const inside = [{ key: "jobs[2]", op: "in" as const, value: "1..9" }, { key: "gone[0].x", op: "in" as const, value: "1" }];
  assert.equal(combineFilter("", inside, ["jobs"]), "jobs[2]@1..9");
});
const col = (key: string, title?: string, inside?: [string, string][]) => ({ key, title, inside }) as ColumnView;
test("a typed condition takes the names the grid shows, in any case", () => {
  const items = [col("type_id", "Type ID"), col("required_level", "Level"), col("restore", "HP, SP, MP", [["HP", "restore[0]"], ["SP", "restore[1]"]]), col("record_a8"), col("word24", "Extra value (ReqVg)")];
  const typed = (text: string, columns = items) => withKeys(text, columns);
  assert.equal(typed("level>=60"), "required_level>=60");
  assert.equal(typed("wolf, LEVEL <= 60 , Type ID=5,type id!=7"), "wolf, required_level <= 60 , type_id=5,type_id!=7");
  assert.equal(typed("extra value (reqvg)=1, hp>5"), "word24=1, restore[0]>5");
  // Words, quoted text, real keys and names of no column stay as they are typed.
  for (const text of ["", "level", "level 60", '"level>=60"', '"a, level>=60', "required_level>=60, record_a8=1", "grade#=5", "jobs[2]=1", "other>=6", " , ,"]) assert.equal(typed(text), text);
  assert.equal(typed('level~"a, level=5", x'), 'required_level~"a, level=5", x');
});
test("every side of || gets its key, and one that names no column stays as typed", () => {
  const items = [col("required_level", "Level"), col("type_id", "Type ID"), col("name", "Name")];
  for (const [typed, filter] of [
    ["Level=60 || Level=70", "required_level=60 || required_level=70"],
    ["level=60||type id=7, Level<5", "required_level=60||type_id=7, required_level<5"],
    ["sword || Level=5", "sword || required_level=5"],
    ["other=1 || level=5", "other=1 || required_level=5"],
    ['name~"a || level=5" || level=6', 'name~"a || level=5" || required_level=6'],
    ["type_id@1|2 || level=6", "type_id@1|2 || required_level=6"],
    ["|| level=6 ||", "|| required_level=6 ||"],
  ] as const) assert.equal(withKeys(typed, items), filter);
});
test("a real key wins over a shown name, and a name over several columns stays as typed", () => {
  const columns = [col("level", "Monster level"), col("need", "Level"), col("attack1", "Power"), col("attack2", "Power")];
  assert.equal(withKeys("Level>=60, level[0]=1, power>5, Monster level=1", columns), "Level>=60, level[0]=1, power>5, level=1");
  // A name with a comma in it is one name, unless its last word is a key.
  const damage = [col("damagehp", "Damage, HP"), col("cost", "HP")];
  assert.equal(withKeys("x, damage, hp>=9, hp<5", damage), "x, damagehp>=9, cost<5");
  assert.equal(withKeys("damage, hp>=9", [...damage, col("hp", "Health")]), "damage, hp>=9");
  // Nor does its end become another column's name when two columns have it.
  assert.equal(withKeys("damage, hp>=9, hp<5", [...damage, col("damage2", "DAMAGE, HP")]), "damage, hp>=9, cost<5");
  assert.equal(withKeys("hp>5", [...damage, col("restore", "HP, SP", [["HP", "restore[0]"]])]), "hp>5");
});
test("opsFor picks operators by column kind", () => {
  assert.deepEqual(opsFor("integer"), ["eq", "gt", "lt", "between"]);
  assert.deepEqual(opsFor("codePage"), ["contains", "not", "equals", "startsWith", "empty", "notEmpty"]);
  assert.deepEqual(opsFor("list"), []);
});
test("highlight marks every case-insensitive match", () => {
  assert.deepEqual(highlight("Wolf Fang wolf", ["wolf"]), [
    { text: "Wolf", hit: true }, { text: " Fang ", hit: false }, { text: "wolf", hit: true },
  ]);
  assert.deepEqual(highlight("abc", []), [{ text: "abc", hit: false }]);
});
