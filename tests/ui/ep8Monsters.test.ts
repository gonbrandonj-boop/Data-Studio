// Episode 8's monsters: the drop places and the columns of their own DBMonsterData.SData in the monster's window
// (record/monsterGroups.ts), and which tables have the server's script (lib/legacyTables.ts).
import assert from "node:assert/strict";
import { test } from "node:test";
import { isEp8Monsters } from "../../src/lib/legacyTables.ts";
import { dropFields, dropPlaces, ofSource, otherColumns, placed, SERVER, SERVER_GROUPS } from "../../src/features/record/monsterGroups.ts";
import { checkField, writeField, type Group } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { titleOf } from "../../src/features/record/names.ts";
import type { ColumnView } from "../../src/lib/api.ts";
import { MONSTER_COPIES } from "../../src/features/record/clientCopies.ts";

const columns = (...keys: string[]) => keys.map((key) => ({ key, ty: "int" }));
const form = () => formOf("Monster", () => undefined);
const at = (groups: Group[], name: string, label: string) => groups.find((g) => g.name === name)?.fields.find((f) => f.label === label);

test("a server's nine places are always listed, and those past them that hold something", () => {
  assert.deepEqual(dropPlaces([], () => []), { places: [1, 2, 3, 4, 5, 6, 7, 8, 9], last: 9 });
  const values: Record<string, string> = { grade1: "5", rate1: "6", grade10: "0", rate10: "0", grade12: "0", rate12: "3", grade24: "0", rate24: "0", grade11: "7", rate11: "0" };
  const keys = Object.keys(values);
  assert.deepEqual(dropPlaces(keys, (key) => [values[key]]), { places: [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12], last: 24 });
  // One emptied and not applied yet stays; the empty ones are there when asked for.
  assert.deepEqual(dropPlaces(keys, (key) => ["0", values[key]]).places.slice(9), [11, 12]);
  assert.deepEqual(dropPlaces(keys, (key) => [values[key]], true).places.slice(9), [10, 11, 12, 24]);
});

test("an Episode 8 list's own columns are the form's fields, to edit", () => {
  const own = columns("hp", "ai", "questitem", "attacktype1", "exp", "money1", "defense", "resiststate1", "grade1", "rate1", "grade12", "rate12", "armor", "questitem2");
  const groups = placed([...form(), { name: "Other values", fields: ["grade12", "rate12", "armor", "questitem2"].map((key) => ({ label: key, at: [[key]] })) }], own, ["questitem2", "armor"]);
  for (const [group, label, key] of [["Rewards", "XP", "exp"], ["Rewards", "Gold", "money1"], ["Stats", "Defense", "defense"], ["Drops", "Grade 1", "grade1"], ["Only in DBMonsterData.SData", "armor", "armor"]] as const) assert.deepEqual(at(groups, group, label)?.at, [[key]], key);
  // What this file has no column for is still the source's.
  assert.deepEqual(at(groups, "Stats", "SP")?.at, [[SERVER, "sp"]]);
  assert.ok(!groups.some((g) => g.name === "Other values"), "each is in one group");
  // The whole number, so nothing about a low byte.
  assert.ok(!at(groups, "Attack 1", "Skill of attack 1")?.hint?.includes("255"));
  const [grade, rate] = dropFields(groups.find((g) => g.name === "Drops")!, 12);
  assert.deepEqual([grade.label, grade.at, rate.label, rate.at, rate.hint], ["Grade 12", [["grade12"]], "Rate 12", [["rate12"]], undefined]);
  assert.equal(dropFields(groups.find((g) => g.name === "Drops")!, 8)[1].hint, "Times in 1,000,000");
});

test("a value of the list is written to its own column, and a number it cannot hold is refused in words", () => {
  const groups = placed(form(), [{ key: "exp", ty: "int" }, { key: "resiststate1", ty: "ubyte" }]);
  const exp = at(groups, "Rewards", "XP")!, get = () => "1";
  assert.deepEqual(writeField(exp, get, "750000"), [{ path: ["exp"], text: "750000" }]);
  assert.equal(checkField(exp, get, "-5", () => "int"), null);
  assert.match(checkField(exp, get, "3000000000", () => "int") ?? "", /2147483647/);
});

test("columns no server has are shown under the file's own names", () => {
  assert.deepEqual(otherColumns([]), []);
  const [group] = otherColumns(["questitem2", "armorpiercing"]);
  assert.ok(SERVER_GROUPS.has(group!.name));
  assert.deepEqual(group!.fields, [{ label: "Quest item 2", at: [["questitem2"]] }, { label: "armorpiercing", at: [["armorpiercing"]] }]);
  // Another source's, for a list without them, are read from there.
  assert.deepEqual(at(placed(form(), columns("hp"), ["armorpiercing"]), group!.name, "armorpiercing")?.at, [[SERVER, "armorpiercing"]]);
});

test("a list without its own copy of a value shows the source's", () => {
  const groups = [{ name: "Stats", fields: [MONSTER_COPIES.hp!] }, { name: "Rewards", fields: [MONSTER_COPIES.questitemid!] }];
  assert.deepEqual(placed(groups, columns("hp", "questitem")).map((g) => g.fields[0]!.at), [[["hp"]], [["questitem"]]]);
  assert.deepEqual(placed(groups, []).map((g) => g.fields[0]!.at), [[[SERVER, "hp"]], [[SERVER, "questitemid"]]]);
  assert.deepEqual(placed(groups, columns("hp")).map((g) => ofSource(g.fields[0]!)), [false, true]);
});

test("the grid names the columns as the form does", () => {
  const title = (key: string) => titleOf({ key } as ColumnView, form().flatMap((g) => g.fields).filter((f) => f.at[0]![0 as never] === key));
  assert.deepEqual(["exp", "money1", "grade1", "grade12", "rate24"].map(title), ["XP", "Gold", "Grade 1", "Grade 12", "Rate 24"]);
});

test("Episode 8's monsters are told by their files' names", () => {
  const is = (title: string, file: string | null = null, schemaId = "MONS") => isEp8Monsters({ schemaId, title, file });
  assert.ok(is("BinarySData\\DBMonsterData.SData") && is("BinarySData\\DBMonsterText_CHN.SData") && is("x", "C:\\a\\dbmonsterdata (2).sdata"));
  assert.ok(!is("Monster\\Monster.SData") && !is("DBMonsterDataEx.sdata") && !is("DBMonsterData.SData", null, "MONX"));
});
