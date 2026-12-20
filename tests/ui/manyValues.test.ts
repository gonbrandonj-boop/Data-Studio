// The Details panel of many things chosen at once: a value they share, or that they differ; the change that gives one
// of them a number typed for all; and the change that puts back what its file holds.
import { test } from "node:test";
import assert from "node:assert/strict";
import { moveBy, type Place } from "../../src/features/legacy/move3d.ts";
import { eulerOf, type Facing } from "../../src/features/legacy/turn3d.ts";
import { changeBack, changeTo, differs, manyValues, rowsKept, valueOf, type ManyThing } from "../../src/features/servermap/tools/manyValues.ts";

const v = (x: number, y: number, z: number) => ({ x, y, z });
const place = (x: number, y: number, z: number, forward = v(0, 0, 1), up = v(0, 1, 0)): Place => ({ position: v(x, y, z), forward, up });
const house = (x: number, y: number, z: number, name = "house.smod"): ManyThing => ({ spot: v(x, y, z), place: place(x, y, z), name, kind: "Buildings (client)" });
const npc = (x: number, z: number): ManyThing => ({ spot: v(x, 0, z), place: null, name: "Guard", kind: "NPCs (server)" });
const after = (t: ManyThing, c: ReturnType<typeof changeTo>) => moveBy(t.place!, c);
const close = (a: number, b: number, words: string) => assert.ok(Math.abs(a - b) < 1e-3, `${words}: ${a} is not ${b}`);

test("a value all of the chosen share is shown; one they differ in is mixed; one none of them has is none", () => {
  const m = manyValues([house(1, 2, 3), house(1, 5, 3, "HOUSE.smod"), house(1, 2, 3, "tower.smod")]);
  assert.equal(m.count, 3);
  assert.deepEqual([m.fields.x, m.fields.y.is, m.fields.z], [{ is: "same", value: 1 }, "mixed", { is: "same", value: 3 }]);
  assert.deepEqual(m.name, { is: "mixed", different: 2 }, "a file in two spellings is one file");
  assert.deepEqual(m.kinds, [["Buildings (client)", 3]]);
  assert.deepEqual([m.fields.yaw.is, m.fields.pitch.is, m.fields.roll.is], ["same", "same", "same"]);
  // Server rows have a place and no rotation the card types; the kinds are counted, the most first.
  const mixed = manyValues([npc(4, 4), npc(4, 5), house(4, 0, 4)]);
  assert.deepEqual(mixed.kinds, [["NPCs (server)", 2], ["Buildings (client)", 1]]);
  assert.deepEqual([mixed.fields.x.is, mixed.fields.z.is, mixed.fields.yaw.is], ["same", "mixed", "same"]);
  assert.deepEqual(manyValues([npc(1, 1), npc(2, 2)]).fields.yaw, { is: "none" });
  assert.deepEqual(manyValues([house(1, 1, 1), house(2, 2, 2)]).name, { is: "same", value: "house.smod" });
  // Two numbers the file holds alike are the same value, however they were read.
  assert.equal(manyValues([house(0.1, 0, 0), house(Math.fround(0.1), 0, 0)]).fields.x.is, "same");
});

test("a number typed for all gives each its own place that number, and turns each client place where it stands", () => {
  const a = house(10, 2, 30), b = house(-4, 7, 30);
  assert.deepEqual([after(a, changeTo(a, "x", 5)).position, after(b, changeTo(b, "x", 5)).position], [v(5, 2, 30), v(5, 7, 30)]);
  assert.deepEqual(after(b, changeTo(b, "y", 0)).position, v(-4, 0, 30));
  assert.deepEqual(changeTo(a, "z", 30), { dx: 0, dy: 0, dz: 0, turn: 0 }, "there already: a change of nothing");
  // A turned place and an upright one both end at the yaw, the pitch and the roll typed.
  const turned: ManyThing = { ...a, place: moveBy(a.place!, { dx: 0, dy: 0, dz: 0, turn: 0.7 }) };
  for (const t of [a, turned]) {
    close(valueOf({ ...t, place: after(t, changeTo(t, "yaw", 90)) }, "yaw")!, 90, "yaw");
    close(eulerOf(after(t, changeTo(t, "pitch", 20)) as Facing)!.pitch, 20, "pitch");
    close(eulerOf(after(t, changeTo(t, "roll", -15)) as Facing)!.roll, -15, "roll");
    assert.deepEqual(after(t, changeTo(t, "pitch", 20)).position, t.place!.position, "turned where it stands");
  }
  // A server row has no rotation here, and text that is no number changes nothing.
  assert.deepEqual(changeTo(npc(1, 1), "yaw", 90), { dx: 0, dy: 0, dz: 0, turn: 0 });
  assert.deepEqual(changeTo(a, "x", NaN), { dx: 0, dy: 0, dz: 0, turn: 0 });
  assert.equal(changeTo(npc(1, 1), "x", 4).dx, 3, "but it has a place");
});

test("a value is put back to what the file holds: one of x, y and z alone, or the stored forward and up", () => {
  const saved = place(10, 2, 30), moved: ManyThing = { ...house(12, 2, 31), place: moveBy(place(12, 2, 31), { dx: 0, dy: 0, dz: 0, turn: 0.5 }) };
  assert.deepEqual([differs(moved.place, "x", saved), differs(moved.place, "y", saved), differs(moved.place, "z", saved), differs(moved.place, "yaw", saved)], [true, false, true, true]);
  const x = after(moved, changeBack(moved, "x", saved));
  assert.deepEqual([x.position, x.forward], [v(10, 2, 31), moved.place!.forward], "x alone");
  const turn = after(moved, changeBack(moved, "roll", saved));
  assert.deepEqual([turn.position, turn.forward, turn.up], [v(12, 2, 31), saved.forward, saved.up], "the rotation alone, as stored");
  assert.deepEqual(changeBack(moved, "y", saved), { dx: 0, dy: 0, dz: 0, turn: 0 });
  // A stored basis that is no rotation is put back as it is stored: nothing is repaired by a reset.
  const odd = place(10, 2, 30, v(0, 0, 2), v(0, 0, 0));
  assert.deepEqual(after(moved, changeBack(moved, "yaw", odd)).up, v(0, 0, 0));
  // Nothing is known of a row whose file's place is not known, and nothing of a server row.
  assert.deepEqual(changeBack(moved, "x", null), { dx: 0, dy: 0, dz: 0, turn: 0 });
  assert.equal(differs(null, "x", saved), false);
});

test("a row's saved values are known by its number only while no row was added or taken out", () => {
  assert.equal(rowsKept([]), true);
  assert.equal(rowsKept([{ op: "set" }, { op: "rename" }, { op: "heights" }, { op: "ground" }, { op: "paint" }, { op: "line" }]), true);
  for (const op of ["add", "delete", "appendRow", "removeRow", "addBox", "scatter"]) assert.equal(rowsKept([{ op: "set" }, { op }]), false, op);
});
