// The small map of the 3D picture without a picture: a point of the map in it and back, the arrow keys' step, the wedge.

import { test } from "node:test";
import assert from "node:assert/strict";
import { KEY_STEP, MINIMAP_SIZE, fitOf, stepped, toPixel, toWorld, wedgeOf } from "../../src/features/servermap/overlays/minimapSpace.ts";

const near = (a: readonly number[], b: readonly number[]) => assert.ok(a.length === b.length && a.every((n, i) => Math.abs(n - b[i]!) < 1e-9), `${a} is not ${b}`);

test("north is up and east right: the map's corners are the picture's", () => {
  const f = fitOf(1024, MINIMAP_SIZE, MINIMAP_SIZE)!;
  assert.deepEqual(toPixel(f, 0, 0), [0, 180], "south-west: lower left");
  assert.deepEqual(toPixel(f, 1024, 0), [180, 180], "south-east: lower right");
  assert.deepEqual(toPixel(f, 0, 1024), [0, 0], "north-west: upper left");
  assert.deepEqual(toPixel(f, 1024, 1024), [180, 0], "north-east: upper right");
  assert.deepEqual(toPixel(f, 512, 512), [90, 90]);
  assert.deepEqual(toWorld(f, 0, 180), [0, 0]);
  assert.deepEqual(toWorld(f, 180, 0), [1024, 1024]);
});

test("a point of the map goes to the picture and comes back the same", () => {
  for (const [side, width, height] of [[1024, 180, 180], [2048, 360, 360], [600, 240, 180], [333, 97, 211]] as const) {
    const f = fitOf(side, width, height)!;
    for (const [x, z] of [[0, 0], [side, side], [side / 3, side / 7], [1, side - 1]] as const) near(toWorld(f, ...toPixel(f, x, z)), [x, z]);
  }
});

test("a pixel beside the map's square is the nearest point of its edge", () => {
  const f = fitOf(1024, 180, 180)!;
  assert.deepEqual(toWorld(f, -50, 90), [0, 512], "left of it: the west edge");
  assert.deepEqual(toWorld(f, 500, 90), [1024, 512]);
  assert.deepEqual(toWorld(f, 90, -1e6), [512, 1024], "above it: the north edge");
  assert.deepEqual(toWorld(f, 90, 1e6), [512, 0]);
  assert.deepEqual(toWorld(f, -1, 181), [0, 0], "beyond a corner: that corner");
  // The camera may stand beside the map: its place in the picture is not moved onto it.
  assert.deepEqual(toPixel(f, -1024, 2048), [-180, -180]);
});

test("in a picture that is not square the map's square stands in its middle, as large as it goes", () => {
  const wide = fitOf(100, 300, 200)!;
  assert.deepEqual(wide, { side: 100, scale: 2, left: 50, top: 0 });
  assert.deepEqual(toPixel(wide, 0, 100), [50, 0]);
  assert.deepEqual(toPixel(wide, 100, 0), [250, 200]);
  assert.deepEqual(toWorld(wide, 10, 100), [0, 50], "the bar beside the square is its edge");
  assert.deepEqual(fitOf(100, 200, 300), { side: 100, scale: 2, left: 0, top: 50 });
});

test("no side or no picture maps nothing", () => {
  for (const side of [0, -5, Number.NaN, Infinity]) assert.equal(fitOf(side, 180, 180), null, String(side));
  assert.equal(fitOf(1024, 0, 180), null);
  assert.equal(fitOf(1024, 180, Number.NaN), null);
});

test("an arrow key steps a share of the map's side, north up, and stays on the map", () => {
  const side = 1000, step = side * KEY_STEP, at = { x: 500, z: 500 };
  assert.deepEqual(stepped(side, at, "ArrowUp"), [500, 500 + step], "up is north: z counts up");
  assert.deepEqual(stepped(side, at, "ArrowDown"), [500, 500 - step]);
  assert.deepEqual(stepped(side, at, "ArrowRight"), [500 + step, 500], "right is east");
  assert.deepEqual(stepped(side, at, "ArrowLeft"), [500 - step, 500]);
  assert.deepEqual(stepped(side, { x: 990, z: 5 }, "ArrowRight"), [1000, 5]);
  assert.deepEqual(stepped(side, { x: 990, z: 5 }, "ArrowDown"), [990, 0]);
  assert.deepEqual(stepped(side, { x: -400, z: 5000 }, "ArrowLeft"), [0, 1000], "a camera looking beside the map comes onto it");
  for (const key of ["a", "Enter", "constructor", "toString"]) assert.equal(stepped(side, at, key), null, key);
  assert.equal(stepped(0, at, "ArrowUp"), null);
  assert.equal(stepped(Number.NaN, at, "ArrowUp"), null);
});

test("the wedge points from the camera to what it looks at, as wide there as the view", () => {
  // From the south looking north (up the picture), a view 90 degrees wide: as far to each side as it is long.
  assert.deepEqual(wedgeOf([90, 150], [90, 50], 1), [[90, 150], [190, 50], [-10, 50]]);
  const [from, a, b] = wedgeOf([10, 20], [70, 100], 0.5);
  assert.deepEqual(from, [10, 20]);
  near([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], [70, 100]); // what is looked at is the middle of its far side
  near([(a[0] - b[0]) * 60 + (a[1] - b[1]) * 80], [0]); // which lies across the way it looks
  near([Math.hypot(a[0] - b[0], a[1] - b[1])], [100]); // length 100, half as wide as 0.5 of it, on both sides
  assert.deepEqual(wedgeOf([5, 5], [5, 5], 1), [[5, 5], [5, 5], [5, 5]], "straight down: one point");
});
