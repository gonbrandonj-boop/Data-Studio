// The handles of a place in 3D (features/legacy/gizmo3d.ts): which one is under the pointer, and what a drag of it does.
import assert from "node:assert/strict";
import test from "node:test";
import { across, alongAxis, dragOf, gripAt, onPlane, onSurface, type Drag } from "../../src/features/legacy/gizmo3d.ts";
import { axesOf, cross, spun, WORLD, X, Y, Z } from "../../src/features/legacy/turn3d.ts";
import type { Ray, Screen } from "../../src/features/legacy/move3d.ts";

type V3 = { x: number; y: number; z: number };
const near = (a: number, b: number, eps = 1e-9) => assert.ok(Math.abs(a - b) <= eps, `${a} is not ${b}`);
/** A camera straight above, ten pixels a step: +x to the right, +z up the screen. */
const top = { view: { x: 0, y: -1, z: 0 }, screen: ((p: V3) => ({ x: p.x * 10, y: -p.z * 10 })) as Screen, ray: (x: number, y: number): Ray => ({ from: { x: x / 10, y: 100, z: -y / 10 }, way: { x: 0, y: -1, z: 0 } }) };
/** A camera at the side, looking along +z: +x to the right, +y up the screen. */
const side = { view: Z, screen: ((p: V3) => ({ x: p.x * 10, y: -p.y * 10 })) as Screen, ray: (x: number, y: number): Ray => ({ from: { x: x / 10, y: -y / 10, z: -100 }, way: Z }) };
const drag = (cam: typeof top, a: [number, number], b: [number, number]): Drag => ({ from: cam.ray(...a), to: cam.ray(...b), down: { x: a[0], y: a[1] }, now: { x: b[0], y: b[1] } });
const AT = { x: 0, y: 0, z: 0 }, SIZE = 10, ALL = { move: true, turn: true }, MOVE = { move: true, turn: false }, TURN = { move: false, turn: true };

test("the directions across an axis turn the way a turn about it does", () => {
  for (const k of [X, Y, Z, { x: 0.6, y: 0.8, z: 0 }]) {
    const [e1, e2] = across(k), back = cross(e1, e2);
    near(back.x, k.x), near(back.y, k.y), near(back.z, k.z);
  }
  assert.deepEqual(across(Y), [Z, X]); // from +z towards +x: clockwise seen from above, as the yaw
});

test("from above: the middle, the arrows that are seen, the ground's square and the rings", () => {
  const at = (x: number, y: number, shown = ALL) => gripAt({ x, y }, AT, SIZE, WORLD, shown, top.screen);
  assert.equal(at(0, 0), "free");
  assert.equal(at(60, 2), "x");
  assert.equal(at(-3, -60), "z");
  assert.equal(at(40, -40), "xz");
  assert.equal(at(0, 80), "rx"); // the ring about x is a line down the screen; the ring about y is the circle
  assert.equal(at(57, 57), "ry");
  assert.equal(at(57, 57, MOVE), null);
  assert.equal(at(60, 2, TURN), "rz"); // with no arrow there, the ring about z, a line across the screen
  assert.equal(at(30, 30, TURN), null);
  assert.equal(at(200, 200), null);
});

test("an arrow seen end on, and a square seen on edge, are no handles: the press is the middle's", () => {
  // From above the vertical arrow lies on the middle, and the two upright squares are lines.
  assert.equal(gripAt({ x: 0, y: 0 }, AT, SIZE, WORLD, MOVE, top.screen), "free");
  assert.equal(gripAt({ x: 40, y: 0 }, AT, SIZE, WORLD, MOVE, top.screen), "x"); // not the xy square
  // From the side the vertical arrow is there, and the upright square.
  assert.equal(gripAt({ x: 1, y: -60 }, AT, SIZE, WORLD, MOVE, side.screen), "y");
  assert.equal(gripAt({ x: 40, y: -40 }, AT, SIZE, WORLD, MOVE, side.screen), "xy");
});

test("an arrow moves along its axis only, a square in its plane, the middle across the view", () => {
  const of = (grip: Parameters<typeof dragOf>[0], cam: typeof top, a: [number, number], b: [number, number], axes = WORLD) => dragOf(grip, drag(cam, a, b), AT, axes, cam.view, cam.screen, SIZE);
  assert.deepEqual(of("x", top, [50, 0], [70, 33]), { dx: 2, dy: 0, dz: 0, turn: 0 });
  assert.deepEqual(of("z", top, [0, -50], [9, -20]), { dx: 0, dy: 0, dz: -3, turn: 0 });
  assert.equal(of("y", top, [0, 0], [10, 10]), null); // the ray runs along it
  assert.deepEqual(of("y", side, [0, -50], [30, -80]), { dx: 0, dy: 3, dz: 0, turn: 0 });
  assert.deepEqual(of("xz", top, [40, -40], [60, -10]), { dx: 2, dy: 0, dz: -3, turn: 0 });
  assert.equal(of("xy", top, [40, -40], [60, -10]), null); // on edge
  assert.deepEqual(of("free", top, [0, 0], [-20, 50]), { dx: -2, dy: 0, dz: -5, turn: 0 });
  assert.deepEqual(of("free", side, [0, 0], [10, -20]), { dx: 1, dy: 2, dz: 0, turn: 0 }); // from the side it lifts
});

test("a place's own arrows move it along its own directions", () => {
  const own = axesOf(spun({ forward: Z, up: Y }, { axis: Y, angle: Math.PI / 2 }), true); // it faces +x: its z is the world's x
  const c = dragOf("z", drag(top, [50, 0], [80, 40]), AT, own, top.view, top.screen, SIZE)!;
  near(c.dx, 3), near(c.dz, 0), near(c.dy, 0);
});

test("a ring turns by the angle the pointer goes round it; about the world's vertical it is the plain turn", () => {
  const quarter = dragOf("ry", drag(top, [0, -80], [80, 0]), AT, WORLD, top.view, top.screen, SIZE)!; // from +z to +x
  near(quarter.turn, Math.PI / 2);
  assert.equal(quarter.spin, undefined);
  const roll = dragOf("rz", drag(side, [80, 0], [0, -80]), AT, WORLD, side.view, side.screen, SIZE)!; // from +x to +y, about +z
  near(roll.spin!.angle, Math.PI / 2);
  assert.deepEqual(roll.spin!.axis, Z);
  assert.equal(roll.turn, 0);
});

test("a ring seen on edge is turned by the pointer's way along its line", () => {
  // From above the ring about x is a line down the screen; its near side goes towards +z for a positive turn.
  const c = dragOf("rx", drag(top, [0, 60], [0, 20]), AT, WORLD, top.view, top.screen, SIZE)!;
  near(c.spin!.angle, 0.5);
  assert.deepEqual(c.spin!.axis, X);
  near(dragOf("rx", drag(top, [0, 60], [30, 60]), AT, WORLD, top.view, top.screen, SIZE)!.spin!.angle, 0); // across it: nothing
});

test("the nearest point along an axis, and where a ray meets a plane", () => {
  near(alongAxis(top.ray(30, 5), AT, X)!, 3);
  assert.equal(alongAxis(top.ray(0, 0), AT, Y), null);
  assert.deepEqual(onPlane(top.ray(30, -20), { x: 0, y: 4, z: 0 }, Y), { x: 3, y: 4, z: 2 });
  assert.equal(onPlane(top.ray(30, -20), AT, X), null);
  assert.equal(onPlane({ from: { x: 0, y: -5, z: 0 }, way: { x: 0, y: -1, z: 0 } }, AT, Y), null); // behind the camera
});

test("over the ground a place follows the pointer and keeps its height over the floor", () => {
  const floor = (x: number) => x; // rises to the east
  assert.deepEqual(onSurface({ x: 10, y: 12, z: 10 }, { x: 10, y: 10, z: 10 }, { x: 14, y: 14, z: 13 }, floor), { dx: 4, dy: 4, dz: 3, turn: 0 });
  assert.equal(onSurface(AT, AT, null, floor), null);
  assert.equal(onSurface(AT, AT, { x: 1, y: 0, z: 1 }, () => null)!.dy, 0); // no floor known: its height stays
});

test("inside a square the square is meant, though an arrow crosses it; right on the arrow, the arrow", () => {
  // A camera above and a little aside: the upright arrow runs from (6, -6) to (30, -30) on the screen, into the ground's
  // square (25 to 50 pixels along +x and +z).
  const slant: Screen = (p) => ({ x: 10 * (p.x + 0.3 * p.y), y: -10 * (p.z + 0.3 * p.y) });
  const at = (x: number, y: number) => gripAt({ x, y }, AT, SIZE, WORLD, MOVE, slant);
  assert.equal(at(18, -18), "y", "on the arrow, outside the square");
  assert.equal(at(28, -28), "y", "right on the arrow, inside the square");
  assert.equal(at(31, -36), "xz", "six pixels from the arrow's end, but inside the square");
  assert.equal(at(45, -45), "xz");
  assert.equal(at(14, -22), "y", "outside the square the arrow has its eight pixels");
});
