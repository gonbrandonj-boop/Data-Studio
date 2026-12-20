// The foliage tool's rules (terrain/scatter.ts): a group of models taken by weight, ground a rule leaves out, what
// stands in the way, the erase brush, and a seed that gives the same places again.
import assert from "node:assert/strict";
import { test } from "node:test";
import { clearOf, erased, inArea, owed, randomOf, scatter, sharesOf, weighted, type ScatterRule } from "../../src/features/servermap/terrain/scatter.ts";

/** A field of 41 samples a side (80 units), all of it painted. */
const SIDE = 41;
const all = (): ScatterRule => ({ area: new Uint8Array(SIDE * SIDE).fill(1), side: SIDE, density: 400, spacing: 2, seed: 11 });

test("a group's models are taken as often as their weights say, and a weight of 0 never", () => {
  assert.equal(weighted([1, 1], 0.49), 0);
  assert.equal(weighted([1, 1], 0.5), 1);
  assert.equal(weighted([3, 0, 1], 0.74), 0);
  assert.equal(weighted([3, 0, 1], 0.76), 2);
  assert.equal(weighted([0, 0], 0.9), 0, "nothing to take: the rule's own model");
  assert.equal(weighted([0, 2], 0), 1);
  assert.equal(weighted([1, Number.NaN, -4], 0.999), 0, "a weight that is no number, or under 0, is never taken");

  const places = scatter({ ...all(), weights: [6, 3, 1, 0] }, []);
  assert.ok(places.length > 150, `${places.length} places`);
  const counts = [0, 1, 2, 3].map((k) => places.filter((s) => (s.of ?? 0) === k).length);
  assert.equal(counts[3], 0);
  // Each model holds its share to within one place, for many places and for few, whatever the seed.
  [0.6, 0.3, 0.1].forEach((share, k) => assert.ok(Math.abs(counts[k]! - share * places.length) < 1, `${counts}`));
  for (let seed = 1; seed <= 40; seed++) {
    const few = scatter({ ...all(), density: 20, seed, weights: [3, 1, 0] }, []), ones = few.filter((s) => s.of === 1).length;
    assert.ok(few.length >= 8 && Math.abs(ones - few.length / 4) < 1 && few.every((s) => s.of !== 2), `seed ${seed}: ${ones} of ${few.length}`);
  }
  assert.equal(owed([3, 1], [0, 0], 0.9), 0, "the first place is the heavier model's");
  assert.equal(owed([3, 1], [3, 0], 0), 1, "the one furthest behind its share is next");
  assert.equal(owed([1, 1], [0, 0], 0.4), 0);
  assert.equal(owed([1, 1], [0, 0], 0.6), 1, "equally far behind: the number drawn chooses");
  assert.equal(owed([0, 0], [5, 0], 0.5), 0);
  // A group changes no place's spot: the places are where one model's would be.
  assert.deepEqual(places.map((s) => [s.x, s.z, s.turn]), scatter(all(), []).map((s) => [s.x, s.z, s.turn]));
  // The first model's places carry no number: a rule of one model is written as it always was.
  assert.ok(places.every((s) => s.of === undefined || s.of > 0));
  assert.ok(scatter(all(), []).every((s) => !("of" in s)));
  // A rule run again keeps the shares its places have.
  assert.deepEqual(sharesOf(places, 4), counts);
  assert.deepEqual(sharesOf([], 3), [1, 1, 1], "none left: all alike");
  assert.deepEqual(sharesOf([{ of: 1, hand: true }], 2), [1, 1], "a place by hand is not the rule's own");
});

test("the same seed, area and settings give the same places; another seed gives others", () => {
  const rule = { ...all(), weights: [1, 2] };
  assert.deepEqual(scatter(rule, []), scatter(rule, []));
  assert.notDeepEqual(scatter({ ...rule, seed: 12 }, []), scatter(rule, []));
  assert.equal(randomOf(5)(), randomOf(5)());
});

test("a rule leaves out the ground its limits do not fit, and what it does place is as it would be without them", () => {
  const rule = all(), open = scatter(rule, []);
  // Only the west half fits (as a slope or a height would leave out the rest).
  const west = scatter({ ...rule, fits: (x) => x < 40 }, []);
  assert.ok(west.length > 20 && west.every((s) => s.x < 40));
  assert.ok(Math.abs(west.length - open.length / 2) < open.length * 0.1, `${west.length} of ${open.length}: the density is of the ground that fits`);
  assert.ok(west.every((s) => inArea(rule, s.x, s.z)));
  assert.equal(scatter({ ...rule, fits: () => false }, []).length, 0);
  // No two nearer than the spacing, with limits as without.
  for (const list of [open, west]) for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) assert.ok(Math.hypot(list[i]!.x - list[j]!.x, list[i]!.z - list[j]!.z) >= rule.spacing);
});

test("a rule keeps clear of what stands on the map: its footprint and a margin more", () => {
  const house = { x: 40, z: 40, r: 10 }, post = { x: 10, z: 10, r: 0 };
  const clear = clearOf([house, post], 2);
  assert.equal(clear(40, 40), false);
  assert.equal(clear(51.9, 40), false, "inside the margin");
  assert.equal(clear(52.1, 40), true);
  assert.equal(clear(10, 11.9), false, "a thing whose size is not known is kept clear of by the margin alone");
  assert.equal(clear(10, 12.1), true);
  assert.equal(clearOf([], 5)(1, 1), true);
  const places = scatter({ ...all(), fits: clear }, []);
  assert.ok(places.length > 50);
  assert.ok(places.every((s) => Math.hypot(s.x - 40, s.z - 40) >= 12 && Math.hypot(s.x - 10, s.z - 10) >= 2));
  // Many things, far apart and of many sizes: the grid finds what a plain search finds.
  const random = randomOf(3), many = Array.from({ length: 300 }, () => ({ x: random() * 80, z: random() * 80, r: random() * 6 }));
  const quick = clearOf(many, 1);
  for (let k = 0; k < 500; k++) {
    const x = random() * 80, z = random() * 80;
    assert.equal(quick(x, z), many.every((o) => Math.hypot(o.x - x, o.z - z) >= o.r + 1), `${x}, ${z}`);
  }
});

test("the erase brush takes the places under it and leaves the list alone when none is", () => {
  const places = [{ x: 1, z: 1 }, { x: 5, z: 5 }, { x: 9, z: 9 }];
  assert.deepEqual(erased(places, 5, 5, 4), [places[0], places[2]]);
  assert.equal(erased(places, 30, 30, 4), places, "nothing under the brush: the same list, so no edit is made");
  assert.deepEqual(erased(places, 5, 5, 40), []);
});

// ---- what the picture draws of a rule ---------------------------------------------------------------------------------

import { placingLists, ruledLayer, ruledRows, type PlacingDoc } from "../../src/features/servermap/clientModels.ts";
import { Places } from "../../src/features/servermap/livePlaces.ts";

test("a rule's places are drawn as the save writes them: each model's in its own list, on the ground, turned", () => {
  const rules = [
    { rule: "wood", list: "place2", name: "Oak.SMOD", more: [{ list: "place3", name: "fern.smod" }], places: [{ x: 4, z: 6, lift: 0.5, turn: Math.PI / 2, hand: false }, { x: 8, z: 2, lift: 0, turn: 0, hand: true, of: 1 }, { x: 999, z: 999, lift: 0, turn: 0, hand: false }] },
    { rule: "none", list: "place2", name: "pine.smod", places: [] },
  ];
  const floor = (x: number, z: number) => (x > 100 ? null : x + z);
  const rows = ruledRows(rules, floor);
  assert.deepEqual(rows.map((r) => [r.rule, r.list, r.name, r.rows.length]), [["wood", 2, "Oak.SMOD", 1], ["wood", 3, "fern.smod", 1]], "a place off the ground and a rule without places draw nothing");
  const first = rows[0]!.rows[0]!;
  assert.deepEqual(first.position, { x: 4, y: 10.5, z: 6 });
  assert.ok(Math.abs(first.forward.x - 1) < 1e-6 && Math.abs(first.forward.z) < 1e-6 && first.forward.y === 0, "forward is (sin, 0, cos) of the turn, as map_edit_ground.rs writes it");
  assert.deepEqual(first.up, { x: 0, y: 1, z: 0 });

  // They are layers of their own in the picture: the file's rows keep their numbers, and nothing chooses them as rows.
  const doc: PlacingDoc = { placements: Array.from({ length: 7 }, () => ({ names: [], rows: [] })), objects: [], ruled: rows };
  const lists = placingLists(doc).filter((l) => l.layer.startsWith("rule:"));
  assert.deepEqual(lists.map((l) => [l.layer, l.group, l.count, l.file(0)]), [[ruledLayer("wood", 0), "tree", 1, "entity\\tree\\oak.smod"], [ruledLayer("wood", 1), "grass", 1, "entity\\grass\\fern.smod"]]);

  // Taken away (or undone), a rule's places leave the picture; the others stay.
  const places = new Places();
  places.sync(doc);
  assert.ok(places.placeOf(ruledLayer("wood", 0), 0)?.batch);
  assert.equal(places.drawn("tree", () => true), 1);
  places.sync({ ...doc, ruled: rows.slice(1) });
  assert.equal(places.drawn("tree", () => true), 0);
  assert.equal(places.drawn("grass", () => true), 1);
  assert.equal(places.placeOf(ruledLayer("wood", 0), 0), undefined);
  assert.ok(places.placeOf(ruledLayer("wood", 1), 0)?.batch, "a model keeps its layer when another of its rule has no place left");
  places.sync({ ...doc, ruled: undefined });
  assert.equal(places.drawn("grass", () => true), 0);
});
