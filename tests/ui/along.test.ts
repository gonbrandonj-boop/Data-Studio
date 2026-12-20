// Models along a line (terrain/along.ts): fences, walls, a bridge's deck and rows of decorations, walked in equal steps
// along a straight or curved line and written as a rule's places.
import assert from "node:assert/strict";
import { test } from "node:test";
import { ALONG_KINDS, alongLine, curvedPoints, lengthOf, LINE_KINDS, pathOf, walk, type AlongRule } from "../../src/features/servermap/terrain/along.ts";

const flat = () => 10;
const rule = (part: Partial<AlongRule> = {}): AlongRule => ({ points: [[0, 0], [0, 40]], curved: false, step: 4, side: "middle", offset: 0, facing: "along", turnBy: 0, level: false, lift: 0, jitter: 0, ends: true, seed: 3, ...part });
const near = (a: number, b: number, by = 1e-4) => Math.abs(a - b) <= by;

test("a line is walked in equal steps by its length, round its corners, and to its end when asked", () => {
  const corner: [number, number][] = [[0, 0], [0, 10], [10, 10]];
  assert.equal(lengthOf(corner), 20);
  const steps = walk(corner, 4, false);
  assert.deepEqual(steps.map((s) => [s.x, s.z]), [[0, 0], [0, 4], [0, 8], [2, 10], [6, 10], [10, 10]]);
  assert.ok(near(steps[1]!.way, 0) && near(steps[4]!.way, Math.PI / 2), "the way the line runs: 0 towards +z, a quarter turn towards +x");
  // A last step that falls short of the end: the end is a place too only when asked.
  assert.equal(walk(corner, 6, false).length, 4);
  const ended = walk(corner, 6, true);
  assert.deepEqual([ended.length, ended[4]!.x, ended[4]!.z, ended[4]!.at], [5, 10, 10, 20]);
  assert.equal(walk(corner, 5, true).length, 5, "an end a step reaches is not placed twice");
  assert.deepEqual(walk([[1, 1]], 4, true), []);
  assert.deepEqual(walk([[1, 1], [1, 1]], 4, true), [], "a line of no length has no place");
  assert.ok(walk(corner, 0, false).length <= 20 / 0.25 + 1, "a step of 0 is the least step, not an endless walk");
});

test("fence pieces stand on the line, each turned the way it runs, and a setting gives the same places again", () => {
  const places = alongLine(rule(), flat);
  assert.equal(places.length, 11);
  assert.ok(places.every((p, k) => p.x === 0 && near(p.z, k * 4) && p.turn === 0 && p.lift === 0 && !p.hand && p.of === undefined));
  // A place's forward is (sin turn, 0, cos turn) (map_edit_ground.rs `rule`): along a line running to +x it is +x.
  const east = alongLine(rule({ points: [[0, 0], [40, 0]] }), flat);
  assert.ok(east.every((p) => near(Math.sin(p.turn), 1) && near(Math.cos(p.turn), 0)));
  assert.ok(alongLine(rule({ turnBy: 90 }), flat).every((p) => near(p.turn, Math.PI / 2)), "a model whose length is across its forward is turned by hand");
  assert.deepEqual(alongLine(rule({ facing: "random", jitter: 2 }), flat), alongLine(rule({ facing: "random", jitter: 2 }), flat));
  assert.notDeepEqual(alongLine(rule({ facing: "random", jitter: 2, seed: 4 }), flat), alongLine(rule({ facing: "random", jitter: 2 }), flat));
});

test("a row stands beside the line: on its left, its right or both, facing away from it", () => {
  // The line runs to +z: seen from above with +z up, its left is -x.
  const left = alongLine(rule({ side: "left", offset: 6, facing: "across" }), flat);
  assert.ok(left.length === 11 && left.every((p) => p.x === -6 && near(Math.sin(p.turn), -1)), "on the left, facing -x");
  const right = alongLine(rule({ side: "right", offset: 6, facing: "across" }), flat);
  assert.ok(right.every((p) => p.x === 6 && near(Math.sin(p.turn), 1)), "on the right, facing +x");
  const both = alongLine(rule({ side: "both", offset: 6 }), flat);
  assert.equal(both.length, 22);
  assert.deepEqual(both.slice(0, 2).map((p) => [p.x, p.z]), [[-6, 0], [6, 0]]);
  // Moved at random, a place stays within the jitter of its spot, and the others' draws are not moved by it.
  const shaken = alongLine(rule({ side: "left", offset: 6, jitter: 1.5 }), flat);
  assert.ok(shaken.every((p, k) => Math.hypot(p.x + 6, p.z - k * 4) <= 1.5 + 1e-4) && shaken.some((p) => p.x !== -6));
  // A place off the field is left out.
  const edge = alongLine(rule({ side: "both", offset: 6 }), (x) => (x < 0 ? null : 10));
  assert.ok(edge.length === 11 && edge.every((p) => p.x === 6));
});

test("a bridge's deck runs straight from the height of the line's first point to its last, over the valley between", () => {
  // A valley: 20 at both banks, 0 in the middle.
  const valley = (_x: number, z: number) => Math.abs(z - 20);
  const deck = alongLine(rule({ level: true, lift: 0.5 }), valley);
  assert.ok(deck.every((p) => near(valley(p.x, p.z) + p.lift, 20.5)), "ground and lift together are the deck's height everywhere");
  assert.equal(deck[5]!.lift, 20.5);
  // Banks of different heights: the deck slopes evenly from one to the other.
  const slope = (_x: number, z: number) => (z < 5 ? 30 : z > 35 ? 10 : 0);
  const sloped = alongLine(rule({ level: true }), slope);
  assert.ok(sloped.every((p) => near(slope(p.x, p.z) + p.lift, 30 - (p.z / 40) * 20)));
  // Without a deck every piece stands on the ground.
  assert.ok(alongLine(rule({ lift: 1 }), valley).every((p) => p.lift === 1));
});

test("a curved line passes through its points, and a line keeps at most the points it may", () => {
  const points: [number, number][] = [[0, 0], [20, 20], [40, 0], [60, 20]];
  const curve = pathOf(points, true), straight = pathOf(points, false);
  assert.deepEqual(straight, points);
  assert.ok(curve.length > 50 && lengthOf(curve) > lengthOf(straight));
  for (const [x, z] of points) assert.ok(curve.some((c) => Math.hypot(c[0] - x, c[1] - z) < 1e-6), `the curve passes through ${x}, ${z}`);
  assert.deepEqual(pathOf(points.slice(0, 2), true), points.slice(0, 2), "two points are a straight line either way");
  // Pieces along the curve leave the straight stretches' places.
  const onCurve = alongLine(rule({ points, curved: true }), flat), onLine = alongLine(rule({ points }), flat);
  assert.notDeepEqual(onCurve.map((p) => [p.x, p.z]), onLine.map((p) => [p.x, p.z]));
  assert.ok(onCurve.every((p, k) => k === 0 || Math.hypot(p.x - onCurve[k - 1]!.x, p.z - onCurve[k - 1]!.z) <= 4 + 1e-3), "no two neighbours further apart than the step");
  // The points a curved road keeps: the clicked ones among them, in order, never more than the most.
  const kept = curvedPoints(points, 256);
  assert.ok(kept.length <= 256 && kept.length > points.length);
  let from = 0;
  for (const [x, z] of points) {
    const at = kept.findIndex((k, i) => i >= from && k[0] === x && k[1] === z);
    assert.ok(at >= from, `${x}, ${z} is kept`);
    from = at + 1;
  }
  const many: [number, number][] = Array.from({ length: 100 }, (_, i) => [i * 30, (i % 2) * 30]);
  assert.ok(curvedPoints(many, 256).length <= 256);
  assert.equal(curvedPoints(many, 100).length, 100, "no room for more: the points as they are");
  assert.deepEqual(curvedPoints(points.slice(0, 2), 256), points.slice(0, 2));
});

test("a group's models are taken by their weights or one after the other", () => {
  const weighed = alongLine(rule({ points: [[0, 0], [0, 400]], weights: [3, 1, 0] }), flat);
  const count = (k: number) => weighed.filter((p) => (p.of ?? 0) === k).length;
  assert.equal(weighed.length, 101);
  assert.ok(Math.abs(count(1) - 101 / 4) < 1 && count(2) === 0, `${count(0)}, ${count(1)}, ${count(2)}`);
  // Post, panel, post, panel: in turn, a model of weight 0 left out.
  const turn = alongLine(rule({ weights: [1, 1, 0, 1], inTurn: true }), flat);
  assert.deepEqual(turn.slice(0, 7).map((p) => p.of ?? 0), [0, 1, 3, 0, 1, 3, 0]);
  // On both sides the two places of a step are of the same model.
  assert.deepEqual(alongLine(rule({ weights: [1, 1], inTurn: true, side: "both", offset: 5 }), flat).slice(0, 6).map((p) => p.of ?? 0), [0, 0, 1, 1, 0, 0]);
  // A group moves no place: the spots are those of one model.
  assert.deepEqual(weighed.map((p) => [p.x, p.z, p.turn]), alongLine(rule({ points: [[0, 0], [0, 400]] }), flat).map((p) => [p.x, p.z, p.turn]));
});

test("the kinds are settings to begin with: a bridge is level, a row stands on both sides", () => {
  assert.ok(ALONG_KINDS.bridge.level && !ALONG_KINDS.fence.level && ALONG_KINDS.row.side === "both" && ALONG_KINDS.row.offset > 0);
  assert.ok(LINE_KINDS.river.depth > LINE_KINDS.road.depth && LINE_KINDS.path.width < LINE_KINDS.road.width);
});
