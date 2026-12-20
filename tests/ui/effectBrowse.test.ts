// The effect browser's rules: which files are effects, the search, the counts and the rows of a long list on screen.
import { test } from "node:test";
import assert from "node:assert/strict";
import { EFFECT_KINDS, countsOf, found, kindOf, sorted, windowOf, type EffectFile } from "../../src/features/legacy/effects/browse.ts";

const file = (name: string, folder: string, formatId: string, entry: number): EffectFile => ({ entry, name, folder, kind: kindOf(formatId)!, size: 100, formatId, mark: null });
const FILES = sorted([
  file("monster10.EFT", "Effect", "legacy-eft", 4),
  file("Monster2.eft", "Effect", "legacy-eft", 3),
  file("ring.3DE", "Effect\\3DE", "legacy-3de", 9),
  file("Weapon.Seff", "Effect", "legacy-seff", 1),
  file("boss.eft", "Monster", "legacy-eft", 7),
]);

test("only the client's effect formats are effect files, each of its kind", () => {
  assert.deepEqual(["legacy-eft", "legacy-3de", "legacy-seff", "legacy-dds", ""].map(kindOf), ["effect", "mesh", "set", null, null]);
  assert.deepEqual(EFFECT_KINDS.map((k) => k.id), ["effect", "mesh", "set"]);
  assert.deepEqual(countsOf(FILES), { effect: 3, mesh: 1, set: 1 });
});

test("the list is by folder, then by name with its numbers in order, any case", () => {
  assert.deepEqual(FILES.map((f) => f.name), ["Monster2.eft", "monster10.EFT", "Weapon.Seff", "ring.3DE", "boss.eft"]);
});

test("a search finds every word in the folder and the name, any case, within the kind chosen", () => {
  assert.deepEqual(found(FILES, "", null).length, 5);
  assert.deepEqual(found(FILES, "MONSTER", "effect").map((f) => f.entry), [3, 4, 7]);
  assert.deepEqual(found(FILES, "effect monster", null).map((f) => f.entry), [3, 4]);
  assert.deepEqual(found(FILES, "3de ring", null).map((f) => f.entry), [9]);
  assert.deepEqual(found(FILES, "ring", "effect"), []);
  assert.deepEqual(found(FILES, "  ", "set").map((f) => f.entry), [1]);
});

test("a long list draws only the rows on screen and a few to each side", () => {
  assert.deepEqual(windowOf(0, 260, 26, 2000), { first: 0, end: 16 });
  assert.deepEqual(windowOf(26 * 100, 260, 26, 2000), { first: 94, end: 116 });
  // Scrolled to its end, and past it: never a row the list does not have.
  assert.deepEqual(windowOf(26 * 2000 - 260, 260, 26, 2000), { first: 1984, end: 2000 });
  assert.deepEqual(windowOf(26 * 5000, 260, 26, 2000), { first: 1999, end: 2000 });
  assert.deepEqual(windowOf(0, 260, 26, 3), { first: 0, end: 3 });
  assert.deepEqual(windowOf(0, 260, 26, 0), { first: 0, end: 0 });
  assert.deepEqual(windowOf(-50, -1, 26, 10, 0), { first: 0, end: 0 });
});
