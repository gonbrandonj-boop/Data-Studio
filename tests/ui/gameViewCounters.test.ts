import { test } from "node:test";
import assert from "node:assert/strict";
import type { GameViewCounters, GameViewState } from "../../src/lib/api.ts";
import { heard, reloadHeard, withReload, type Seen } from "../../src/features/gameview/gameView.ts";

// The view tool's counters as the page hears them: an object in a `game-view-state` event, kept beside the state of
// the start they are of.
const counters = (start: number, more: Partial<GameViewCounters> = {}): GameViewCounters => ({
  start, seq: 7, frame_us: 812, draw_calls: 212, instances_drawn: 4166, instances: 13625,
  triangles_drawn: 2208020, textures: 500, texture_bytes: 173254504, mesh_bytes: 64602552, ...more,
});
const counted = (c: GameViewCounters): GameViewState => ({ state: "ready", counters: c });
const ready: Seen = { revision: 2, answered: true, state: "ready", reason: null };

test("the tool's counters are kept beside the state of the start they are of, and change nothing else", () => {
  const first = counters(2), seen = heard(ready, counted(first));
  assert.deepEqual(seen, { ...ready, counters: first });
  // Newer ones take their place.
  const next = counters(2, { seq: 8, gpu_us: 1934, pick_us: 41 });
  assert.deepEqual(heard(seen, counted(next)).counters, next);
  // Another start's are not this one's: nothing changes, not even the object.
  assert.equal(heard(seen, counted(counters(3))), seen);
  assert.equal(heard(seen, counted(counters(1))), seen);
  // Before this start's first frame they are kept too, and its state stays what it was.
  for (const state of ["starting", "updating"] as const) {
    const waiting: Seen = { ...ready, state };
    assert.deepEqual(heard(waiting, counted(first)), { ...waiting, counters: first });
  }
  // The start's own news keeps them.
  assert.deepEqual(heard(seen, { state: "ready", revision: 2 }), seen);
});

test("a value the tool did not measure is absent in what the page keeps, never 0", () => {
  const none = heard(ready, counted(counters(2))).counters!;
  assert.equal("gpu_us" in none, false);
  assert.equal("pick_us" in none, false);
  assert.equal(none.gpu_us, undefined);
  // A measured 0 is a measurement.
  const zero = heard(ready, counted(counters(2, { gpu_us: 0 }))).counters!;
  assert.equal(zero.gpu_us, 0);
  assert.equal("pick_us" in zero, false);
});

test("a stopped tool's counters go with it, and none are taken after", () => {
  const seen = heard(ready, counted(counters(2)));
  const stopped = heard(seen, { state: "stopped", reason: "The view tool stopped" });
  assert.deepEqual(stopped, { revision: 2, answered: true, state: "stopped", reason: "The view tool stopped" });
  assert.equal("counters" in stopped, false);
  assert.equal(heard(stopped, counted(counters(2))), stopped);
});

test("an event with counters is no news of a reload", () => {
  // The page's reload 9 is under way: counters of the picture before it do not end it, and none start one.
  const e = counted(counters(2));
  assert.equal(reloadHeard(true, 9, e), true);
  assert.equal(reloadHeard(false, 9, e), false);
  assert.equal(reloadHeard(false, null, e), false);
  // The box still shows the studio's picture during the reload, with the counters kept.
  const seen = heard(ready, e);
  assert.deepEqual(withReload(seen, true), { ...seen, state: "updating" });
});
