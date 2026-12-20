// The labels over the monster areas (drawShapes.ts): each is a draw call of its own, so before a view is drawn those it
// does not show are taken out of the picture, and the others are sized for it.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { drawSpawns, flatPixelOf, pixelOf, type BeforeView } from "../../src/features/servermap/drawShapes.ts";

/** A canvas that draws nothing: the labels' pictures are not looked at here, only where they stand and how large. */
function withCanvas<T>(run: () => T): T {
  const g = globalThis as { document?: unknown }, had = "document" in g, was = g.document;
  const pen = new Proxy({}, { get: (_t, name) => (name === "measureText" ? () => ({ width: 184 }) : () => undefined), set: () => true });
  g.document = { createElement: () => ({ width: 0, height: 0, getContext: () => pen }) };
  try {
    return run();
  } finally {
    if (had) g.document = was;
    else delete g.document;
  }
}

test("a label too far, behind the camera or outside the view is not drawn; the others are 15 pixels high", () => {
  // The camera at the game's (100, 50, 100) looks along the game's +z (the scene's -z).
  const camera = new THREE.PerspectiveCamera(60, 2, 1, 5000);
  camera.position.set(100, 50, -100);
  camera.lookAt(100, 50, -200);
  const marks = [
    { row: 0, at: [100, 50, 200] as [number, number, number], text: "Wolf x2" }, // straight ahead, 100 steps
    { row: 1, at: [100, 50, 20] as [number, number, number], text: "Boar x1" }, // behind
    { row: 2, at: [100, 50, 700] as [number, number, number], text: "Bear x1" }, // ahead, past the labels' reach
    { row: 3, at: [900, 50, 200] as [number, number, number], text: "Toad x3" }, // far off to the side
    { row: 4, at: [100, 50, 130] as [number, number, number], text: "Goblin x4" }, // ahead, 30 steps
  ];
  const drawn = withCanvas(() => drawSpawns(marks));
  const labels = drawn.group.children.filter((o): o is THREE.Sprite => o instanceof THREE.Sprite);
  assert.equal(labels.length, 5);
  // Until a view asks, none is in the picture.
  assert.deepEqual(labels.map((l) => l.visible), [false, false, false, false, false]);
  const aim = drawn.group.userData.beforeView as BeforeView;
  aim(camera, 400);
  assert.deepEqual(labels.map((l) => l.visible), [true, false, false, false, true]);
  // As high on the screen at every distance: 15 pixels of the view, and as wide as its words (200 by 40 here).
  const pixel = pixelOf(camera, 400);
  assert.ok(Math.abs(labels[0]!.scale.y - 15 * 100 * pixel) < 1e-9);
  assert.ok(Math.abs(labels[4]!.scale.y - 15 * 30 * pixel) < 1e-9);
  assert.ok(Math.abs(labels[0]!.scale.x - labels[0]!.scale.y * 5) < 1e-9);
  // The camera turned round: the one behind is the one seen.
  camera.lookAt(100, 50, 0);
  aim(camera, 400);
  assert.deepEqual(labels.map((l) => l.visible), [false, true, false, false, false]);
  // A label whose point is just under the view's lower edge still shows its words, which stand over the point.
  camera.lookAt(100, 50, -200);
  camera.updateMatrixWorld();
  const low = new THREE.Vector3(0, -1.02, 0.5).unproject(camera), edge = [{ row: 9, at: [low.x, low.y, -low.z] as [number, number, number], text: "Edge x1" }];
  const one = withCanvas(() => drawSpawns(edge)), label = one.group.children.find((o): o is THREE.Sprite => o instanceof THREE.Sprite)!;
  (one.group.userData.beforeView as BeforeView)(camera, 400);
  assert.equal(label.visible, true);

  // From above, flat: a view higher than twice the labels' reach draws none; a nearer one those inside it.
  const flat = new THREE.OrthographicCamera(-400, 400, 200, -200, 1, 5000);
  flat.position.set(100, 1000, -200);
  flat.lookAt(100, 0, -200);
  aim(flat, 400);
  assert.deepEqual(labels.map((l) => l.visible), [true, true, false, false, true]);
  assert.ok(Math.abs(labels[0]!.scale.y - 15 * flatPixelOf(flat, 400)) < 1e-9);
  flat.top = 600;
  flat.bottom = -600;
  flat.updateProjectionMatrix();
  aim(flat, 400);
  assert.deepEqual(labels.map((l) => l.visible), [false, false, false, false, false]);
});
