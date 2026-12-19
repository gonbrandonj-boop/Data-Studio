import { test } from "node:test";
import assert from "node:assert/strict";
import { fpsOf, readingsWith, type Reading } from "../../src/features/servermap/useStageStats.ts";

test("the pictures drawn in the last second are counted, and a still picture says 0", () => {
  assert.equal(fpsOf([]), null);
  assert.equal(fpsOf([{ at: 0, frame: 7 }]), null, "one reading counts nothing yet");
  assert.equal(fpsOf([{ at: 5, frame: 7 }, { at: 5, frame: 9 }]), null, "no time between them");
  let readings: Reading[] = [];
  // 60 pictures a second for 2 s, read twice a second; then nothing is drawn.
  for (let at = 0; at <= 2000; at += 500) readings = readingsWith(readings, { at, frame: at * 0.06 });
  assert.deepEqual(readings.map((r) => r.at), [1000, 1500, 2000], "the last second only");
  assert.equal(fpsOf(readings), 60);
  readings = readingsWith(readings, { at: 2500, frame: 120 });
  assert.equal(fpsOf(readings), 30, "half of the last second was still");
  readings = readingsWith(readings, { at: 3000, frame: 120 });
  assert.equal(fpsOf(readings), 0);
  // One picture drawn on demand is one, not a rate made up from it.
  readings = readingsWith(readingsWith(readings, { at: 3500, frame: 121 }), { at: 4000, frame: 121 });
  assert.equal(fpsOf(readings), 1);
  // A late timer: the count is over the time that passed.
  assert.equal(fpsOf([{ at: 0, frame: 0 }, { at: 2000, frame: 60 }]), 30);
});
