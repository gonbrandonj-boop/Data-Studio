import { test } from "node:test";
import assert from "node:assert/strict";
import { distanceOf, drawnBox, FOV, groundOf, riseOf } from "../../src/components/stage.ts";

/** How much of the half view a point takes, when the camera looks level at the model's middle: above 1 it is cut off. */
const reach = (off: number, near: number, distance: number, aspect = 1) => off / ((distance - near) * Math.tan((FOV * Math.PI) / 360) * aspect);

test("a model stays whole while it turns, in a wide and in a narrow stage", () => {
  const sizes = [[0.1, 1.5, 0.6, true], [22, 19, 42, false], [0.6, 1.9, 0.6, false], [0.9, 0.4, 1, true], [4, 1.2, 4, false]] as const; // a sword, a dragon, a character, a shield, a spider
  for (const [x, y, z, held] of sizes)
    for (const aspect of [0.45, 0.67, 1.1, 2]) {
      const distance = distanceOf({ x, y, z }, aspect, held), across = Math.hypot(x, z) / 2;
      for (let a = 0; a < Math.PI * 2; a += 0.1) {
        assert.ok(reach(Math.abs(Math.sin(a)) * across, Math.cos(a) * across, distance, aspect) <= 1, `${x} ${y} ${z} is cut at its side, aspect ${aspect}`);
        assert.ok(reach(y / 2, Math.cos(a) * across, distance) <= 1, `${x} ${y} ${z} is cut at its top, aspect ${aspect}`);
      }
    }
});
test("a sword fills most of the stage's height", () => assert.ok(reach(0.75, 0, distanceOf({ x: 0.1, y: 1.5, z: 0.6 }, 1.1, true)) > 0.7));
test("a held item that lies flat, as a shield does, is looked at from above, and fits a wide stage too; a low, wide body is not", () => {
  const shield = { x: 0.9, y: 0.4, z: 1.1 };
  assert.ok(riseOf(shield, true) > 1);
  assert.ok(riseOf({ x: 0.1, y: 1.5, z: 0.6 }, true) < 0.2);
  for (const body of [{ x: 22, y: 19, z: 42 }, { x: 8.3, y: 5.4, z: 11.3 }, { x: 4, y: 1.2, z: 4 }]) assert.ok(riseOf(body, false) < 0.2);
  assert.ok(reach(Math.hypot(0.9, 1.1) / 2, 0, distanceOf(shield, 2, true)) <= 1);
});
test("a flying monster keeps its height over the floor; a part on its own stands on it", () => {
  assert.equal(groundOf(0.51, 2.87), 0);
  assert.equal(groundOf(1.6, 1.9), 1.6); // hair, at the height of a head
  assert.equal(groundOf(-0.4, 1.7), -0.4);
});
test("a picture is cut to what is drawn, its soft shadow too", () => {
  const rgba = new Uint8ClampedArray(6 * 4 * 4);
  const draw = (x: number, y: number, alpha: number) => (rgba[(y * 6 + x) * 4 + 3] = alpha);
  assert.equal(drawnBox(rgba, 6), null);
  draw(2, 1, 255), draw(4, 2, 20), draw(0, 0, 1);
  assert.deepEqual(drawnBox(rgba, 6), { x: 2, y: 1, w: 3, h: 2 });
});
