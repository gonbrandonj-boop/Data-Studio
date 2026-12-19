// The axis widget without a picture: where a camera's turn puts the ends of the game's axes, and the view each gives.

import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { VIEW_NAMES, VIEW_TURNS, type ViewName } from "../../src/features/servermap/cameraViews.ts";
import { AXIS_ENDS, axisEnds, endName, endStrength, endTitle } from "../../src/features/servermap/overlays/axis.ts";

/** A camera turned as the stage turns it (MapStage: order YXZ, x = -down, y = round). */
const turned = (down: number, round: number) => new THREE.Quaternion().setFromEuler(new THREE.Euler(-down, round, 0, "YXZ"));
const near = (n: number) => Math.round(n * 1e6) / 1e6 + 0;
/** The plus ends of X, Y and Z in a view: [x to the right, y down, toward the viewer]. */
const plusEnds = (view: ViewName) => {
  const ends = axisEnds(turned(VIEW_TURNS[view].down, VIEW_TURNS[view].round));
  return Object.fromEntries(AXIS_ENDS.flatMap((e, i) => (e.plus ? [[e.axis, [near(ends[i]!.x), near(ends[i]!.y), near(ends[i]!.toward)]]] : [])));
};

test("each of the six views shows the game's axes where they are: X east, Y up, Z north", () => {
  assert.deepEqual(plusEnds("top"), { x: [1, 0, 0], y: [0, 0, 1], z: [0, -1, 0] }, "north is up in the picture, Y points at the viewer");
  assert.deepEqual(plusEnds("bottom"), { x: [1, 0, 0], y: [0, 0, -1], z: [0, 1, 0] }, "from below, Y points away");
  assert.deepEqual(plusEnds("front"), { x: [1, 0, 0], y: [0, -1, 0], z: [0, 0, -1] }, "from the south: north points away");
  assert.deepEqual(plusEnds("back"), { x: [-1, 0, 0], y: [0, -1, 0], z: [0, 0, 1] }, "from the north: east is to the left");
  assert.deepEqual(plusEnds("right"), { x: [0, 0, 1], y: [0, -1, 0], z: [1, 0, 0] }, "from the east: north is to the right");
  assert.deepEqual(plusEnds("left"), { x: [0, 0, -1], y: [0, -1, 0], z: [-1, 0, 0] });
});

test("the two ends of an axis are opposite, and an end is as long whichever way the camera is turned", () => {
  const ends = axisEnds(turned(0.6, 2.2));
  AXIS_ENDS.forEach((e, i) => {
    const other = ends[AXIS_ENDS.findIndex((o) => o.axis === e.axis && o.plus !== e.plus)]!, { x, y, toward } = ends[i]!;
    assert.deepEqual([near(x), near(y), near(toward)], [near(0 - other.x), near(0 - other.y), near(0 - other.toward)]);
    assert.equal(near(Math.hypot(x, y, toward)), 1);
  });
  // Looking north and down: east is to the right, up is up, north points away.
  const [x, y, z] = axisEnds(turned(0.6, 0));
  assert.ok(x!.x === 1 && y!.y < 0 && y!.toward > 0 && z!.y < 0 && z!.toward < 0);
});

test("a click on an end gives the view seen from that end, as VIEW_TURNS turns the camera", () => {
  for (const [i, end] of AXIS_ENDS.entries()) {
    const { down, round } = VIEW_TURNS[end.view], seen = axisEnds(turned(down, round))[i]!;
    assert.equal(near(seen.toward), 1, `${end.view}: the end clicked points at the viewer`);
    // The same, said without the widget: the camera looks against the end's way.
    const ahead = new THREE.Vector3(0, 0, -1).applyQuaternion(turned(down, round));
    assert.deepEqual(ahead.toArray().map(near), end.way.map((n) => near(0 - n)));
  }
  assert.deepEqual(AXIS_ENDS.map((e) => e.view).sort(), [...VIEW_NAMES].sort(), "each view once");
  const view = (axis: string, plus: boolean) => AXIS_ENDS.find((e) => e.axis === axis && e.plus === plus)!.view;
  assert.deepEqual([view("y", true), view("y", false), view("x", true), view("x", false), view("z", false), view("z", true)], ["top", "bottom", "right", "left", "front", "back"]);
});

test("an end is named by its view, and its tooltip says where that is seen from", () => {
  assert.deepEqual(AXIS_ENDS.map(endName), ["Right view", "Top view", "Back view", "Left view", "Bottom view", "Front view"]);
  assert.equal(endTitle(AXIS_ENDS[1]!), "Top view: from above (+Y)");
  assert.equal(endTitle(AXIS_ENDS[5]!), "Front view: from the south (-Z)");
});

test("an end that points away is drawn dimmer, never gone", () => {
  assert.equal(endStrength(1), 1);
  assert.equal(endStrength(0), 1);
  assert.ok(endStrength(-0.5) < 1 && endStrength(-1) < endStrength(-0.5) && endStrength(-1) > 0.3);
  assert.equal(endStrength(-7), endStrength(-1));
});
