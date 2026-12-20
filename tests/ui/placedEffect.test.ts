// A placed effect on the map page: what the game plays for its row, and the edit that makes it play another sequence.
import { test } from "node:test";
import assert from "node:assert/strict";
import { withMoves } from "../../src/features/legacy/move3d.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";
import { played, replaced, sequenceWords } from "../../src/features/servermap/effects/placed.ts";

const v3 = (x: number, y: number, z: number) => ({ x, y, z });
const effect = (sequence: number, x = 0) => ({ position: v3(x, 0, 0), forward: v3(0, 0, 1), up: v3(0, 1, 0), sequence });
const doc = (...sequences: number[]) => ({ effects: sequences.map((s, i) => effect(s, i)), effectFile: "a.eft", placements: [], objects: [], skippedObjects: [] }) as unknown as WorldDoc;

test("a row plays its sequence; past the file's last the game plays the last; a negative one or an empty file plays nothing", () => {
  assert.equal(played(2, null), null);
  assert.deepEqual(played(2, 5), { plays: 2, why: null });
  assert.deepEqual(played(4, 5), { plays: 4, why: null });
  assert.equal(played(5, 5)!.plays, 4);
  assert.match(played(9, 5)!.why!, /no sequence 9: the game plays its last one, 4, instead/);
  assert.equal(played(-1, 5)!.plays, null);
  assert.equal(played(0, 0)!.plays, null);
  assert.match(played(0, 0)!.why!, /holds no sequence/);
});

test("a sequence is said by its number and its name when it has one", () => {
  assert.equal(sequenceWords(["fire", "", "smoke"], 0), "0: fire");
  assert.equal(sequenceWords(["fire", "", "smoke"], 1), "1");
  assert.equal(sequenceWords(["fire"], 7), "7");
});

test("picking another sequence is one replace of that row only, and none when it plays it already", () => {
  const d = doc(3, 3, 5);
  const ops = replaced(d, 1, 7);
  assert.deepEqual(ops, [{ op: "replace", list: "effects", rows: [1], from: "3", name: "7" }]);
  assert.deepEqual(withMoves(d, ops).effects.map((e) => e.sequence), [3, 7, 5]);
  // Where it stands is kept.
  assert.deepEqual(withMoves(d, ops).effects[1]!.position, v3(1, 0, 0));
  assert.deepEqual(replaced(d, 2, 5), []);
  assert.deepEqual(replaced(d, 9, 1), []);
  assert.deepEqual(replaced(d, 0, -1), []);
  assert.deepEqual(replaced(d, 0, 1.5), []);
});
