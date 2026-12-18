import { test } from "node:test";
import assert from "node:assert/strict";
import { findMaps } from "../../src/features/legacy/findMaps.ts";

const MAPS = [
  { number: 0, name: "Erina" },
  { number: 1, name: "Reikeuseu" },
  { number: 12, name: null },
  { number: 21, name: "Cornwell's Ruin" },
];
const found = (text: string) => findMaps(MAPS, text).map((m) => m.number);

test("a map is found by the start of its number, with or without Map before it", () => {
  assert.deepEqual(found("1"), [1, 12]);
  assert.deepEqual(found("Map 2"), [21]);
  assert.deepEqual(found("map21"), [21]);
  assert.deepEqual(found(""), [0, 1, 12, 21], "nothing typed shows every map");
});

test("a map is found by a part of its name, in any case; one without a name by its number only", () => {
  assert.deepEqual(found("ruin"), [21]);
  assert.deepEqual(found("  ERI "), [0]);
  assert.deepEqual(found("x"), []);
});
