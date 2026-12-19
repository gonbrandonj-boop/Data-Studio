// The measure tool without a map: the distances of a path of points, what is refused, and the words.

import { test } from "node:test";
import assert from "node:assert/strict";
import { added, copyWords, isPlace, measured, placeWords, riseWords, spanOf, stepsWords, type Point } from "../../src/features/servermap/measure/measure.ts";

const at = (x: number, y: number, z: number): Point => ({ x, y, z });
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test("a piece on level ground is as long over the map as it is straight: 3, 4, 5", () => {
  assert.deepEqual(spanOf(at(0, 0, 0), at(3, 0, 4)), { straight: 5, flat: 5, rise: 0 });
  assert.deepEqual(spanOf(at(10, 7, -20), at(13, 7, -24)), { straight: 5, flat: 5, rise: 0 }, "wherever it lies, and to the south too");
});

test("a piece up a slope: 3 over the map and 4 up is 5 straight, and down it is as long", () => {
  assert.deepEqual(spanOf(at(0, 0, 0), at(3, 4, 0)), { straight: 5, flat: 3, rise: 4 });
  assert.deepEqual(spanOf(at(3, 4, 0), at(0, 0, 0)), { straight: 5, flat: 3, rise: -4 });
  const all = spanOf(at(0, 0, 0), at(2, 3, 6))!;
  near(all.straight, 7);
  near(all.flat, Math.sqrt(40));
  assert.equal(all.rise, 3);
});

test("a piece straight up has no length over the map", () => {
  assert.deepEqual(spanOf(at(1, 2, 3), at(1, 7, 3)), { straight: 5, flat: 0, rise: 5 });
  assert.deepEqual(spanOf(at(1, 2, 3), at(1, 2, 3)), { straight: 0, flat: 0, rise: 0 }, "a point clicked twice");
});

test("the whole path sums its pieces, and its height is the last point's over the first's", () => {
  const whole = measured([at(0, 0, 0), at(3, 0, 4), at(3, 12, 4), at(3, 2, 4)])!;
  assert.deepEqual(whole.spans, [{ straight: 5, flat: 5, rise: 0 }, { straight: 12, flat: 0, rise: 12 }, { straight: 10, flat: 0, rise: -10 }]);
  assert.deepEqual(whole.total, { straight: 27, flat: 5, rise: 2 });
  // Round a square and back: a long way, to where it started.
  const round = measured([at(0, 1, 0), at(8, 1, 0), at(8, 1, 8), at(0, 1, 8), at(0, 1, 0)])!;
  assert.deepEqual(round.total, { straight: 32, flat: 32, rise: 0 });
});

test("no point and one point have no pieces and a whole of nothing", () => {
  for (const path of [[], [at(5, 6, 7)]]) assert.deepEqual(measured(path), { spans: [], total: { straight: 0, flat: 0, rise: 0 } });
  assert.equal(copyWords([]), null);
  assert.equal(copyWords([at(5, 6, 7)]), null, "one point is no distance");
});

test("a point that is no place is refused, and the path stays the list it was", () => {
  const path = added(added([], at(1, 2, 3)), at(4, 5, 6));
  assert.deepEqual(path, [at(1, 2, 3), at(4, 5, 6)]);
  for (const bad of [at(Number.NaN, 0, 0), at(0, Number.NaN, 0), at(0, 0, Number.NaN), at(Infinity, 0, 0), at(0, -Infinity, 0), at(0, 0, Infinity)]) {
    assert.equal(isPlace(bad), false);
    assert.equal(added(path, bad), path, "the same list: nothing was added");
    assert.equal(spanOf(at(0, 0, 0), bad), null);
    assert.equal(spanOf(bad, at(0, 0, 0)), null);
    assert.equal(measured([at(0, 0, 0), bad]), null);
    assert.equal(measured([bad]), null, "also alone");
    assert.equal(copyWords([at(0, 0, 0), bad]), null);
  }
  assert.equal(spanOf(at(-1e308, 0, 0), at(1e308, 0, 0)), null, "too far apart to count is no distance either");
});

test("a point where the last one is already is refused: a double click adds one point", () => {
  const path = added(added([], at(1, 2, 3)), at(4, 5, 6));
  assert.equal(added(path, at(4, 5, 6)), path);
  assert.deepEqual(added(path, at(1, 2, 3)), [at(1, 2, 3), at(4, 5, 6), at(1, 2, 3)], "back to an earlier point is a piece like any other");
  assert.equal(added(path, at(4, 5, 6.01)).length, 3);
});

test("a point added is a copy: what was given can change without the path changing", () => {
  const given = at(1, 2, 3), path = added([], given);
  given.x = 99;
  assert.deepEqual(path, [at(1, 2, 3)]);
});

test("steps are said to a hundredth, a height with its sign, and never a minus nothing", () => {
  assert.equal(stepsWords(5), "5.00");
  assert.equal(stepsWords(12.345), "12.35");
  assert.equal(stepsWords(2048), "2048.00");
  assert.equal(stepsWords(-3.2), "-3.20");
  assert.equal(stepsWords(-0.001), "0.00");
  assert.equal(stepsWords(-0), "0.00");
  for (const none of [Number.NaN, Infinity, -Infinity]) assert.equal(stepsWords(none), "?");
  assert.equal(riseWords(3.2), "+3.20");
  assert.equal(riseWords(-1.05), "-1.05");
  assert.equal(riseWords(0), "0.00");
  assert.equal(riseWords(0.001), "0.00", "too little to show has no sign");
  assert.equal(riseWords(Number.NaN), "?");
  assert.equal(placeWords(at(12.5, 3, 880.254)), "x 12.50, y 3.00, z 880.25");
});

test("Copy says the whole path and its two ends", () => {
  assert.equal(
    copyWords([at(0, 0, 0), at(3, 0, 4), at(3, 12, 4)]),
    ["Measured path: 3 points, 2 segments, in the game's steps", "Straight: 17.00", "Over the map: 5.00", "Height difference: +12.00", "From: x 0.00, y 0.00, z 0.00", "To: x 3.00, y 12.00, z 4.00"].join("\n"),
  );
  assert.equal(
    copyWords([at(0, 5, 0), at(3, 1, 4)]),
    ["Measured path: 2 points, 1 segment, in the game's steps", "Straight: 6.40", "Over the map: 5.00", "Height difference: -4.00", "From: x 0.00, y 5.00, z 0.00", "To: x 3.00, y 1.00, z 4.00"].join("\n"),
  );
});
