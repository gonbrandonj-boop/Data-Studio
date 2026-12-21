import { test } from "node:test";
import assert from "node:assert/strict";
import type { Compared, Dropper, Droppers, Monster, Shown, Skill } from "../../src/lib/legacy/dbApi.ts";
import { droppersText, editable, gradedText, gradePicks, keptWords, monsterEdits, skillChanges, skillKey } from "../../src/features/legacy/dbEdits.ts";

test("a save says where its script is, and the script that takes it back", () => {
  assert.equal(keptWords({ script: "a.sql", scriptProblem: null, undo: "a-undo.sql" }), "The script is in a.sql; the script that takes it back is a-undo.sql");
  assert.equal(keptWords({ script: "a.sql", scriptProblem: null, undo: null }), "The script is in a.sql; no script to take it back was kept");
  assert.equal(keptWords({ script: null, scriptProblem: "the folder is read only", undo: null }), "Its script was not kept: the folder is read only");
});

const monster: Monster = {
  mob: 1,
  columns: [
    { name: "RowID", kind: "int", identity: true },
    { name: "MobID", kind: "smallint", identity: false },
    { name: "HP", kind: "int", identity: false },
    { name: "QuestItemID", kind: "int", identity: false },
  ],
  values: ["1", "1", "100", null],
  drops: [
    { place: 1, grade: "5", rate: "100" },
    { place: 2, grade: "0", rate: "0" },
    { place: 3, grade: null, rate: null },
  ],
};

test("a monster's key and the columns the database numbers are not edited", () => {
  assert.deepEqual(monster.columns.map(editable), [false, false, true, true]);
});

test("only what changed goes, values and drop places apart; Clear is its own edit", () => {
  assert.deepEqual(monsterEdits(monster, { HP: "100", QuestItemID: "" }, {}), [], "the same as read, and NULL left empty");
  assert.deepEqual(
    monsterEdits(monster, { HP: "150", QuestItemID: "7" }, { 1: "clear", 2: { grade: "6", rate: "25" }, 3: { grade: "", rate: "" } }),
    [
      { kind: "value", column: "HP", value: "150" },
      { kind: "value", column: "QuestItemID", value: "7" },
      { kind: "clear", place: 1 },
      { kind: "drop", place: 2, grade: "6", rate: "25" },
    ],
  );
  assert.deepEqual(monsterEdits(monster, {}, { 3: { grade: "6", rate: "" } }), [{ kind: "drop", place: 3, grade: "6", rate: "0" }], "an empty rate is 0");
});

const shown = (key: string, column: string): Shown => ({ key, name: "Sword", row: 0, column, grid: "record54", client: "7", database: "0", noImport: null, noWrite: null });

test("after Set Grade, the grades of those items that now differ are picked to save, nothing else", () => {
  const compared = { differences: [shown("1001", "Grade"), shown("1001", "Reqlevel"), shown("1002", "Grade"), shown("1003", "Grade")] } as Compared;
  assert.deepEqual([...gradePicks(compared, ["1001", "1002"])], ["1001\nGrade", "1002\nGrade"]);
});

test("a grade that cannot be written is not picked, and the words count what was picked and what was not", () => {
  const many = Array.from({ length: 5000 }, (_, i) => shown(String(10000 + i), "Grade"));
  const compared = { differences: [...many, { ...shown("9999", "Grade"), noWrite: "2 rows of the database have this key" }] } as Compared;
  const keys = [...many.slice(4990).map((d) => d.key), "9999", "8888"];
  assert.equal(gradePicks(compared, keys).size, 10);
  assert.equal(gradedText(12, 10), "12 items graded in the table, one Undo step. 10 grades picked to save; 2 not picked: the database already holds that grade, or has no single row for the item.");
  assert.equal(gradedText(1, 1), "1 item graded in the table, one Undo step. 1 grade picked to save.");
  assert.equal(gradedText(3, 0), "3 items graded in the table, one Undo step. No grade picked to save; 3 not picked: the database already holds that grade, or has no single row for the item.");
});

test("the words for who drops a grade count monsters once, and say so when nobody does", () => {
  const at = (mob: number, place: number) => ({ mob, name: "Wolf", place, rate: "10" });
  const all = (...places: Dropper[]): Droppers => ({ places, more: false, named: true });
  assert.equal(droppersText(5, all()), "No monster drops grade 5.");
  assert.equal(droppersText(5, all(at(1, 1))), "1 monster drops grade 5. Rates are as the database keeps them.");
  assert.equal(droppersText(5, all(at(1, 1), at(1, 2), at(2, 1))), "2 monsters drop grade 5, from 3 drop places. Rates are as the database keeps them.");
  assert.equal(droppersText(5, { ...all(at(1, 1), at(1, 2)), more: true }), "More than 2 drop places have grade 5: only the first 2 are shown. Rates are as the database keeps them.");
  assert.equal(droppersText(5, { ...all({ ...at(1, 1), name: null }), named: false }), "1 monster drops grade 5. Rates are as the database keeps them. Mobs has no MobName column, so monsters are shown by MobID alone.");
  assert.equal(droppersText(5, { ...all(), named: false }), "No monster drops grade 5.");
});

test("a skill level is asked for by two whole numbers; only its values that differ go", () => {
  assert.deepEqual(skillKey(" 7 ", "100"), { skill: 7, level: 100 });
  for (const [skill, level] of [["", "100"], ["7", ""], ["7", "1.5"], ["x", "1"]] as const) assert.equal(skillKey(skill, level), null);
  const skill: Skill = {
    skill: 7, level: 100, name: "Bite", values: ["300", "4", null],
    columns: ["DamageHP", "TimeDamageHP", "HealHP1"].map((name) => ({ name, kind: "smallint", identity: false })),
  };
  assert.deepEqual(skillChanges(skill, {}), []);
  assert.deepEqual(skillChanges(skill, { DamageHP: "300", HealHP1: "" }), [], "the same as read, and NULL left empty");
  assert.deepEqual(skillChanges(skill, { DamageHP: " 350 ", HealHP1: "25" }), [{ column: "DamageHP", value: "350" }, { column: "HealHP1", value: "25" }]);
});
