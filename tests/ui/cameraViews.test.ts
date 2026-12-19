// The edited view's camera without a picture: the six views' turns, the size of an orthographic picture, an orbit.

import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { VIEW_NAMES, VIEW_TURNS, awayAt, halfAt, lensWords, orbited, speedWithin, speedWords, viewOf } from "../../src/features/servermap/cameraViews.ts";

/** Where a camera turned as the stage turns it (MapStage: order YXZ, x = -down, y = round) looks, and what is up. */
const turned = (down: number, round: number) => {
  const e = new THREE.Euler(-down, round, 0, "YXZ"), near = (v: THREE.Vector3) => v.toArray().map((n) => Math.round(n * 1e6) / 1e6 + 0);
  return { ahead: near(new THREE.Vector3(0, 0, -1).applyEuler(e)), up: near(new THREE.Vector3(0, 1, 0).applyEuler(e)) };
};

test("each of the six views looks along its axis, in three.js's space (x east, y up, z south)", () => {
  const looks = Object.fromEntries(VIEW_NAMES.map((v) => [v, turned(VIEW_TURNS[v].down, VIEW_TURNS[v].round)]));
  assert.deepEqual(looks.top, { ahead: [0, -1, 0], up: [0, 0, -1] }, "down, north up");
  assert.deepEqual(looks.bottom!.ahead, [0, 1, 0]);
  assert.deepEqual(looks.front, { ahead: [0, 0, -1], up: [0, 1, 0] }, "from the south, to the north");
  assert.deepEqual(looks.back!.ahead, [0, 0, 1]);
  assert.deepEqual(looks.right!.ahead, [-1, 0, 0], "from the east");
  assert.deepEqual(looks.left!.ahead, [1, 0, 0], "from the west");
});

test("a turn is a view only when it is that view's, whichever way round it was reached", () => {
  for (const v of VIEW_NAMES) assert.equal(viewOf(VIEW_TURNS[v].down, VIEW_TURNS[v].round), v);
  assert.equal(viewOf(0, -Math.PI), "back", "half a turn the other way is the same turn");
  assert.equal(viewOf(0, 2 * Math.PI), "front");
  assert.equal(viewOf(0.02, 0), null, "a little off the axis is a free view");
  assert.equal(viewOf(Math.PI / 2, 0.5), null);
});

test("an orthographic picture shows what a perspective one shows at that distance, and back", () => {
  assert.ok(Math.abs(halfAt(100, 90) - 100) < 1e-9);
  for (const [away, fov] of [[10, 45], [640, 60], [3, 75]] as const) assert.ok(Math.abs(awayAt(halfAt(away, fov), fov) - away) < 1e-9);
});

test("an orbit keeps the camera as far from its point and brings it round with the turn", () => {
  const pivot = new THREE.Vector3(10, 0, -20), from = new THREE.Vector3(10, 0, 30);
  const was = new THREE.Quaternion().setFromEuler(new THREE.Euler(0, 0, 0, "YXZ")), now = new THREE.Quaternion().setFromEuler(new THREE.Euler(0, Math.PI / 2, 0, "YXZ"));
  const to = orbited(from, pivot, was, now);
  assert.ok(Math.abs(to.distanceTo(pivot) - 50) < 1e-9);
  assert.deepEqual(to.toArray().map((n) => Math.round(n * 1e6) / 1e6 + 0), [60, 0, -20], "a quarter turn to the left: now east of it, looking west");
  // What was straight ahead still is.
  const ahead = new THREE.Vector3(0, 0, -1).applyQuaternion(now), toPivot = pivot.clone().sub(to).normalize();
  assert.ok(ahead.distanceTo(toPivot) < 1e-9);
  assert.deepEqual(from.toArray(), [10, 0, 30], "the place given is not changed");
});

test("the speed stays within its bounds, and the words say the view", () => {
  assert.equal(speedWithin(1000), 20);
  assert.equal(speedWithin(0), 0.05);
  assert.equal(speedWithin(Number.NaN), 1);
  assert.equal(speedWords(1), "1×");
  assert.equal(speedWords(1.5625), "1.6×");
  assert.equal(lensWords({ projection: "perspective", view: null, walk: false }), "Perspective");
  assert.equal(lensWords({ projection: "orthographic", view: "top", walk: false }), "Top (orthographic)");
  assert.equal(lensWords({ projection: "orthographic", view: null, walk: false }), "Orthographic");
  assert.equal(lensWords({ projection: "perspective", view: null, walk: true }), "Walking");
});
