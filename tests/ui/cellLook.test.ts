import assert from "node:assert/strict";
import { test } from "node:test";
import { cellLook, foundLetters, lookWidth } from "../../src/features/table/cellLook.ts";

test("classes are six flags", () => assert.deepEqual(cellLook("Item", "jobs", "1 1 0 1 0 0"), { kind: "classes", on: [true, true, false, true, false, false] }));
test("the bar stops at full", () => assert.deepEqual(cellLook("Item", "attack", "9999"), { kind: "bar", share: 1 }));
test("the bar is the attack's share of 2,000", () => assert.deepEqual(["0", "500"].map((t) => cellLook("Item", "attack", t)), [{ kind: "bar", share: 0 }, { kind: "bar", share: 0.25 }]));
test("other tables and odd text are left alone", () => {
  assert.equal(cellLook("Skill", "attack", "1"), null);
  assert.equal(cellLook("Item", "type", "1"), null); // names.ts already names it
  assert.equal(cellLook("Item", "jobs", "1 1"), null);
  assert.equal(cellLook("Item", "attack", ""), null);
  for (const text of ["-5", "1e3", "x", " "]) assert.equal(cellLook("Item", "attack", text), null);
  for (const text of ["", "1 1 0 1 0 x", "1 1 0 1 0 0 1"]) assert.equal(cellLook("Item", "jobs", text), null);
});
test("a search marks the letters of the class names it finds, and all six for a label that names no class", () => {
  const on = [true, false, false, true, false, false];
  assert.deepEqual(foundLetters(on, "Fighter, Archer", ["ARCH"]), [false, false, false, true, false, false]);
  assert.deepEqual(foundLetters(on, "Fighter, Archer", ["sword"]), Array(6).fill(false));
  assert.deepEqual(foundLetters(Array(6).fill(true), "All classes", ["all"]), Array(6).fill(true));
  assert.deepEqual(foundLetters(Array(6).fill(false), "No class", ["class"]), Array(6).fill(true));
});
test("the columns with a look get the width it needs", () => {
  assert.equal(lookWidth("Item", { key: "jobs", title: "Classes" }), 184);
  assert.equal(lookWidth("Item", { key: "jobs", title: "Fits" }), 0); // a lapis list shows its label
  assert.equal(lookWidth("Item", { key: "attack" }), 150);
  assert.equal(lookWidth("Skill", { key: "attack" }), 0);
});
