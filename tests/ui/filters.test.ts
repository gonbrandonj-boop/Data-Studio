import { test } from "node:test";
import assert from "node:assert/strict";
import type { ColumnView } from "../../src/lib/api.ts";
import { readFileSync } from "node:fs";
import { chipError, chipFilter, chipLabel, combineFilter, highlight, opsFor, typedProblem, withKeys } from "../../src/features/table/filters.ts";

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
test("every condition of an expression with && and brackets gets its key", () => {
  const items = [col("required_level", "Level"), col("nation", "Country"), col("name", "Name")];
  for (const [typed, filter] of [
    ["Level>=60 && (Country=0 || Country=2)", "required_level>=60 && (nation=0 || nation=2)"],
    ["level>=60&&country=0", "required_level>=60&&nation=0"],
    ["!(Level<5) && !( Country=1 )", "!(required_level<5) && !( nation=1 )"],
    ["((level=1))", "((required_level=1))"],
    ['name~"a && level=5" && level=6', 'name~"a && level=5" && required_level=6'],
    ["wolf, (level=1 || Other=2) && nation=0", "wolf, (required_level=1 || Other=2) && nation=0"],
    ["required_level>=60 && (nation=0)", "required_level>=60 && (nation=0)"],
    // A ! that is a sign's, and brackets that are a value's, are left alone.
    ["level!=5 && name~f(x)", "required_level!=5 && name~f(x)"],
  ] as const) assert.equal(withKeys(typed, items), filter);
});
test("a place the list did not understand is marked in the text as it was typed", () => {
  const items = [col("required_level", "Level"), col("nation", "Country")];
  const marked = (typed: string, said: string, chips = "") => {
    const sent = [withKeys(typed, items).trim(), chips].filter(Boolean).join(", ");
    const from = sent.indexOf(said);
    assert.ok(from >= 0, `${said} in ${sent}`);
    const p = typedProblem({ from, to: from + said.length, message: "why" }, typed, items);
    assert.equal(p.before + p.at + p.after, typed, "nothing of the text is lost");
    assert.equal(p.message, "why");
    return p.at;
  };
  assert.equal(marked("Level>=60 && (Countr=0)", "Countr"), "Countr");
  // The names typed are shorter or longer than their keys: the place moves with them.
  assert.equal(marked("  Level>=60 && (Country=0 || Countr=2)", "Countr=2".slice(0, 6)), "Countr");
  assert.equal(marked("Level>=60 && (Country=0", "("), "(");
  assert.equal(marked("Level>=60 && Country=0)", ")"), ")");
  // A place that is a key the list read is the whole name typed.
  assert.equal(marked("Level@x && Country=0", "required_level@x"), "Level@x");
  assert.equal(marked("Country=0 && Level", "required_level".slice(0, 0) + "Level"), "Level");
  // In a filter chip after the text, or in text typed over since: the reason, with nothing marked.
  const chip = typedProblem({ from: 30, to: 34, message: "why" }, "Level>=60", items);
  assert.deepEqual([chip.before, chip.at, chip.after], ["Level>=60", "", ""]);
});
test("the filter box says where the list stopped understanding, without moving the grid, and never for other text", () => {
  const bar = readFileSync("src/features/table/Toolbar.tsx", "utf8");
  assert.match(bar, /aria-invalid=\{p\.filterSaid \? true : undefined\}\s+aria-describedby=\{p\.filterSaid \? FILTER_SAID : undefined\}/);
  assert.match(bar, /<div id=\{FILTER_SAID\} role="status" className="absolute top-full /, "over the grid: the toolbar keeps its height");
  assert.match(bar, /<mark [^>]*>\{at\}<\/mark>/);
  const views = readFileSync("src/features/table/useViews.ts", "utf8");
  assert.match(views, /if \(!first \|\| work\.expression !== expr\) return null;/, "not while the box holds text the list has not read");
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /filterSaid: views\.problemOf\(head\?\.filterProblems\)/);
  // The bounds are the list's (Rust): the page sends the text and shows what comes back.
  const rust = readFileSync("crates/studio-tables/src/tables/session/expr.rs", "utf8");
  assert.match(rust, /pub\(super\) const DEEPEST: usize = 8;/);
  assert.match(rust, /pub\(super\) const MOST_LEAVES: usize = 64;/);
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
