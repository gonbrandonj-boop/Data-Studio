import { test } from "node:test";
import assert from "node:assert/strict";
import { f32, heightAt } from "../../src/features/servermap/place.ts";
import { num } from "../../src/features/world/mapModel.ts";

test("the ground's height is exact on a sample, follows the drawn triangles between them, and ends at the map's edge", () => {
  const ground = { side: 3, heights: Float32Array.of(0, 4, 8, 2, 10, 0, 0, 0, 6) }; // samples are 2 apart
  assert.equal(heightAt(ground, 0, 0), 0);
  assert.equal(heightAt(ground, 2, 0), 4);
  assert.equal(heightAt(ground, 2, 2), 10);
  assert.equal(heightAt(ground, 4, 4), 6); // the last sample
  assert.equal(heightAt(ground, 0.5, 0.5), 1.5); // triangle 0, 4, 2
  assert.equal(heightAt(ground, 1, 1), 3); // on the edge both triangles share (4 and 2), not the mean of the four
  assert.equal(heightAt(ground, 1.5, 1.5), 6.5); // triangle 4, 2, 10
  for (const [x, z] of [[-0.1, 1], [1, -0.1], [4.1, 1], [1, 4.1], [NaN, 1]] as const) assert.equal(heightAt(ground, x, z), null);
});
test("a float JSON cannot hold arrives as its bits, and reads as the float it is", () => {
  assert.equal(f32(1.5), 1.5);
  assert.ok(Number.isNaN(f32("f32 7fc00000")));
  assert.ok(Number.isNaN(f32("f32 7fc00001")));
  assert.equal(f32("f32 7f800000"), Infinity);
  assert.equal(f32("f32 ff800000"), -Infinity);
  // Older JSON and anything else: not a number.
  assert.ok(Number.isNaN(f32(null)));
  assert.ok(Number.isNaN(f32("f32 7f80")));
  assert.equal(num("f32 7f800000"), Infinity);
  assert.equal(num(2), 2);
});
