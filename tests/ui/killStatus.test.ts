import assert from "node:assert/strict";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { keyOf, type Get } from "../../src/features/record/form.ts";
import { BLESSINGS } from "../../src/features/record/forms.ts";
import { added, addedWords, ladderSummary, LEVELS, levelNotes, levelsOf, stepOf, type Level } from "../../src/features/record/killStatus.ts";

const NAMES = ["Max HP", "Max MP", "STR"];
const level = (slot: number, bless: number, bonuses: number[]): Level => ({ step: slot, bless, slot, bonuses });

test("a level is read from the draft: its blessing, its slot, and bonus k + 1 at place k", () => {
  const values: Record<string, string> = {
    [keyOf([...LEVELS, 0, "bless_value"])]: "150", [keyOf([...LEVELS, 0, "slot"])]: "1",
    [keyOf([...LEVELS, 0, "bonuses", 1])]: "7", [keyOf([...LEVELS, 0, "bonuses", 3])]: "9", [keyOf([...LEVELS, 0, "bonuses", 0])]: "99",
  };
  const get: Get = (path: Step[]) => values[keyOf(path)];
  assert.deepEqual(levelsOf(LEVELS, [0], get, 3), [{ step: 0, bless: 150, slot: 1, bonuses: [7, 0, 9] }]);
  assert.equal(BLESSINGS.length, 27); // sysmsg 5127 to 5153
});

test("what a level adds is its difference from the level before, bonus by bonus", () => {
  const levels = [level(0, 0, [0, 0, 0]), level(1, 150, [0, 5, 5]), level(2, 300, [5, 5, 3])];
  assert.deepEqual(added(levels, 0), []);
  assert.deepEqual(added(levels, 1), [{ bonus: 1, by: 5 }, { bonus: 2, by: 5 }]);
  assert.deepEqual(added(levels, 2), [{ bonus: 0, by: 5 }, { bonus: 2, by: -2 }]);
  assert.equal(addedWords(added(levels, 2), NAMES), "+5 Max HP, -2 STR");
  assert.equal(addedWords([{ bonus: 7, by: 1 }], NAMES), "+1 bonus 8"); // a bonus without a name keeps its number
  assert.deepEqual([stepOf(levels, 0), stepOf(levels, 1), stepOf(levels, 2)], [0, 150, 150]);
});

test("a ladder in order says nothing; each fault is said at its level", () => {
  const good = [level(0, 0, [0, 0, 0]), level(1, 150, [0, 5, 5]), level(2, 300, [5, 5, 5])];
  assert.deepEqual(good.map((_, i) => levelNotes(good, i, NAMES)), [[], [], []]);
  assert.equal(ladderSummary(good, NAMES), "3 levels, up to a blessing of 300; in order");

  const bad = [level(0, 10, [0, 0, 0]), level(1, 150, [0, 5, 5]), level(2, 100, [0, 5, 2]), level(3, 100, [0, 5, 2]), level(9, 400, [0, 5, 2])];
  assert.deepEqual(levelNotes(bad, 0, NAMES), ["The first level is the one without a blessing: it needs 10"]);
  assert.deepEqual(levelNotes(bad, 1, NAMES), []);
  assert.deepEqual(levelNotes(bad, 2, NAMES), ["Needs less blessing (100) than the level before (150): the blessing needed goes up", "Lower than the level before: -3 STR"]);
  assert.deepEqual(levelNotes(bad, 3, NAMES), ["Needs the same blessing as the level before (100): a gap of nothing"]);
  assert.deepEqual(levelNotes(bad, 4, NAMES), ["Its slot says 9: a level's place is its slot, and this is place 4"]);
  assert.equal(ladderSummary(bad, NAMES), "5 levels, up to a blessing of 400; 4 levels have something to look at");
  assert.equal(ladderSummary([level(0, 1, [])], NAMES), "1 level, up to a blessing of 1; 1 level has something to look at");
});
