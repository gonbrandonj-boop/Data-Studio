// Turning a place about any axis (features/legacy/turn3d.ts): the stored vectors keep their lengths and their angle,
// yaw, pitch and roll are read from the game's basis and each is changed alone, a facing the game makes no basis of is
// named and repaired, and a change carries a turn, a pivot, a grid and an angle step (move3d `moveBy`).
import assert from "node:assert/strict";
import test from "node:test";
import { angleSpin, axesOf, basisOf, basisWhy, between, carried, cross, dot, eulerOf, lengthOf, ontoNormal, quatOf, quatTimes, repaired, rotated, slopeNormal, spinOf, spun, WORLD, X, Y, Z } from "../../src/features/legacy/turn3d.ts";
import { moveBy, placeOp, turned } from "../../src/features/legacy/move3d.ts";

const near = (a: number, b: number, eps = 1e-9) => assert.ok(Math.abs(a - b) <= eps, `${a} is not ${b}`);
const nearV = (a: { x: number; y: number; z: number }, b: { x: number; y: number; z: number }, eps = 1e-9) => (near(a.x, b.x, eps), near(a.y, b.y, eps), near(a.z, b.z, eps));
const QUARTER = Math.PI / 2, level = { forward: Z, up: Y };

test("a turn about the vertical is move3d's turn: clockwise seen from above", () => {
  const p = { position: { x: 1, y: 2, z: 3 }, forward: { x: 0.3, y: 0.1, z: 0.9 }, up: { x: 0, y: 1, z: 0 } };
  for (const angle of [0.1, 1, -2.5, QUARTER]) {
    const a = spun(p, { axis: Y, angle }), b = turned(p, angle);
    nearV(a.forward, b.forward!, 1e-12);
    nearV(a.up, b.up!, 1e-12);
  }
  nearV(spun(level, { axis: Y, angle: QUARTER }).forward, X); // +z to +x: yaw grows
});

test("a turn keeps the stored lengths and the angle between forward and up, whatever they were", () => {
  const p = { forward: { x: 0.2, y: -0.4, z: 1.7 }, up: { x: 0.3, y: 2.2, z: 0.1 } }; // not one long, not at a right angle
  const q = spun(p, { axis: { x: 1, y: 2, z: -3 }, angle: 1.234 });
  near(lengthOf(q.forward), lengthOf(p.forward), 1e-12);
  near(lengthOf(q.up), lengthOf(p.up), 1e-12);
  near(dot(q.forward, q.up), dot(p.forward, p.up), 1e-12);
  assert.equal(spun(p, { axis: Y, angle: 0 }), p); // no turn: the same vectors, so no cell is written
});

test("quaternions: two turns in a row are one, and a quaternion gives its turn back", () => {
  const a = quatOf({ axis: X, angle: 0.7 }), b = quatOf({ axis: Y, angle: -1.1 }), v = { x: 0.3, y: -2, z: 5 };
  nearV(rotated(quatTimes(a, b), v), rotated(a, rotated(b, v)), 1e-12);
  const s = spinOf(quatOf({ axis: { x: 0, y: 0, z: 2 }, angle: 0.5 }));
  nearV(s.axis, Z);
  near(s.angle, 0.5);
  assert.deepEqual(quatOf({ axis: { x: 0, y: 0, z: 0 }, angle: 1 }), [0, 0, 0, 1]);
});

test("the basis is the scene loader's: right = up x forward, up = forward x right", () => {
  const b = basisOf({ forward: { x: 0, y: 0, z: 2 }, up: { x: 0.5, y: 3, z: 9 } })!; // up leans: only its part across forward counts
  nearV(b.z, Z);
  nearV(b.x, cross(b.y, b.z));
  near(b.y.z, 0);
  assert.equal(basisOf({ forward: { x: 0, y: 0, z: 0 }, up: Y }), null);
  assert.equal(basisOf({ forward: Y, up: { x: 0, y: 5, z: 0 } }), null);
});

test("yaw, pitch and roll are read from the basis, and each is changed alone", () => {
  assert.deepEqual(eulerOf(level), { yaw: 0, pitch: 0, roll: 0 });
  let p = level;
  for (const [which, by] of [["yaw", 30], ["pitch", 20], ["roll", -40], ["yaw", -75], ["pitch", -35], ["roll", 10]] as const) {
    const was = eulerOf(p)!, next = spun(p, angleSpin(p, which, by)!), now = eulerOf(next)!;
    for (const k of ["yaw", "pitch", "roll"] as const) near(now[k], was[k] + (k === which ? by : 0), 1e-9);
    p = next;
  }
  near(eulerOf({ forward: X, up: Y })!.yaw, 90);
  near(eulerOf({ forward: { x: 0, y: 1, z: 1 }, up: Y })!.pitch, 45);
  assert.equal(eulerOf({ forward: Y, up: Y }), null);
  // Upright: the yaw is the up's, and there is no roll.
  const up = eulerOf({ forward: Y, up: { x: 0, y: 0, z: -1 } })!;
  near(up.pitch, 90);
  near(up.roll, 0);
});

test("a facing the game makes no basis of is named, and repaired to one it makes", () => {
  assert.equal(basisWhy(level), null);
  assert.equal(basisWhy({ forward: { x: 0.2, y: 0, z: 3 }, up: { x: 0, y: 0.5, z: 0.5 } }), null); // odd, but the game draws it
  assert.match(basisWhy({ forward: { x: 0, y: 0, z: 0 }, up: Y })!, /forward has no length/);
  assert.match(basisWhy({ forward: Z, up: { x: 0, y: 0, z: 4 } })!, /along its forward/);
  assert.match(basisWhy({ forward: { x: NaN, y: 0, z: 1 }, up: Y })!, /not a number/);
  assert.deepEqual(repaired({ forward: { x: 0, y: 0, z: 0 }, up: { x: 0, y: 0, z: 0 } }), { forward: Z, up: Y });
  assert.deepEqual(repaired({ forward: { x: 3, y: 0, z: 0 }, up: { x: 6, y: 0, z: 0 } }), { forward: { x: 3, y: 0, z: 0 }, up: Y }); // its forward stays
  assert.deepEqual(repaired({ forward: { x: 0, y: -2, z: 0 }, up: Y }), { forward: { x: 0, y: -2, z: 0 }, up: Z });
  for (const bad of [{ forward: { x: NaN, y: 0, z: 0 }, up: Y }, { forward: Y, up: Y }, { forward: Z, up: Z }]) assert.equal(basisWhy(repaired(bad)), null);
});

test("a place's own directions need a basis; the world's are used without one", () => {
  const p = spun(level, { axis: Y, angle: QUARTER });
  nearV(axesOf(p, true).z, X);
  assert.equal(axesOf(p, false), WORLD);
  assert.equal(axesOf({}, true), WORLD);
  assert.equal(axesOf({ forward: Y, up: Y }, true), WORLD);
});

test("the turn between two directions, and onto a slope's normal", () => {
  const s = between(Y, X);
  nearV(rotated(quatOf(s), Y), X);
  near(between(Y, Y).angle, 0);
  nearV(rotated(quatOf(between(Y, { x: 0, y: -1, z: 0 })), Y), { x: 0, y: -1, z: 0 });
  const slope = { x: 0.6, y: 0.8, z: 0 }, turnedOn = spun(level, ontoNormal(level, slope)!);
  nearV(basisOf(turnedOn)!.y, slope);
  assert.equal(ontoNormal({ forward: Y, up: Y }, slope), null);
});

test("a field's normal leans away from where the ground rises", () => {
  nearV(slopeNormal(() => 5, 10, 10, 1)!, Y);
  const n = slopeNormal((x) => x, 10, 10, 1)!; // rises to the east by one in one
  near(n.x, -Math.SQRT1_2);
  near(n.y, Math.SQRT1_2);
  assert.equal(slopeNormal(() => null, 0, 0, 1), null);
  assert.ok(slopeNormal((x) => (x < 0 ? null : 3), 0, 0, 1)); // at the edge: the height there stands in
});

test("a point is carried round a pivot", () => {
  nearV(carried({ x: 2, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }, { axis: Y, angle: QUARTER }), { x: 1, y: 0, z: -1 });
  const p = { x: 4, y: 5, z: 6 };
  assert.equal(carried(p, X, { axis: Y, angle: 0 }), p);
});

test("a change turns about any axis, about a pivot, and snaps to its grid and its angle step", () => {
  const p = { position: { x: 10, y: 0, z: 0 }, forward: Z, up: Y }, none = { dx: 0, dy: 0, dz: 0, turn: 0 };
  // A pitch of a quarter: the forward goes down (a positive turn about +x), the place stays.
  const pitched = moveBy(p, { ...none, spin: { axis: X, angle: QUARTER } });
  nearV(pitched.forward!, { x: 0, y: -1, z: 0 });
  assert.deepEqual(pitched.position, p.position);
  // About a pivot the place goes round it, and faces the new way.
  const round = moveBy(p, { ...none, turn: QUARTER, about: { x: 0, y: 0, z: 0 } });
  nearV(round.position, { x: 0, y: 0, z: -10 });
  nearV(round.forward!, X);
  // Snap: the grid given, and the angle step given; without them whole steps and 15 degrees, as before.
  assert.equal(moveBy(p, { ...none, dx: 0.6, snap: true, grid: 0.5 }).position.x, 10.5);
  assert.equal(moveBy(p, { ...none, dx: 0.6, snap: true }).position.x, 11);
  assert.equal(moveBy(p, { ...none, dx: 0.6 }).position.x, 10.6);
  assert.equal(moveBy(p, { ...none, dz: 0, dx: 0.2, snap: true, grid: 5 }).position.z, 0); // an axis not moved stays off the grid
  nearV(moveBy(p, { ...none, turn: 0.8, snap: true, step: QUARTER }).forward!, X);
  nearV(moveBy(p, { ...none, spin: { axis: X, angle: 0.3 }, snap: true, step: QUARTER }).forward!, Z);
  near(Math.atan2(moveBy(p, { ...none, turn: 0.3, snap: true }).forward!.x, 1), 0.25, 0.02); // 15 degrees
});

test("a turn about any axis is one edit of the row's forward and up cells, as the 32-bit numbers the file holds", () => {
  const p = { position: { x: 1, y: 2, z: 3 }, forward: Z, up: Y };
  const op = placeOp("place0", 4, p, moveBy(p, { dx: 0, dy: 0, dz: 0, turn: 0, spin: { axis: X, angle: 0.5 } }));
  assert.ok(op && op.op === "set");
  const cells = [op, ...(op.also ?? [])].map((c) => c.column).sort();
  assert.deepEqual(cells, ["forwardY", "forwardZ", "upY", "upZ"]);
  assert.equal(Number((op as { value: string }).value), Math.fround(Number((op as { value: string }).value)));
  assert.equal(placeOp("place0", 4, p, moveBy(p, { dx: 0, dy: 0, dz: 0, turn: 0, spin: { axis: X, angle: 0 } })), null);
});

test("a repair is one change that writes the forward and up given, on a place that has them", () => {
  const broken = { position: { x: 1, y: 2, z: 3 }, forward: { x: 0, y: 0, z: 2 }, up: { x: 0, y: 0, z: 0 } };
  assert.ok(basisWhy(broken));
  const fixed = moveBy(broken, { dx: 0, dy: 0, dz: 0, turn: 0, facing: repaired(broken) });
  assert.deepEqual(fixed.position, broken.position);
  assert.deepEqual(fixed.forward, { x: 0, y: 0, z: 2 }, "a forward with a direction is kept as stored, not made one long");
  assert.deepEqual(fixed.up, { x: 0, y: 1, z: 0 });
  assert.equal(basisWhy({ forward: fixed.forward, up: fixed.up }), null);
  assert.deepEqual(placeOp("place0", 4, broken, fixed), { op: "set", list: "place0", row: 4, column: "upY", value: "1" }, "only the cell that changes is written");
  // A sound has no facing: a `facing` on its change writes nothing.
  const sound = { position: { x: 1, y: 2, z: 3 } };
  assert.deepEqual(moveBy(sound, { dx: 0, dy: 0, dz: 0, turn: 0, facing: repaired(broken) }), sound);
});

test("a repair leaves a facing the game makes a basis of, also from a forward too short to keep", () => {
  for (const forward of [{ x: 1e-6, y: 1e-6, z: 0 }, { x: 0, y: 1.2e-6, z: 0 }, { x: 0, y: 0, z: 0 }, { x: NaN, y: 0, z: 1 }, { x: 0, y: 5, z: 0 }, { x: 3, y: 0, z: 0 }]) {
    const made = repaired({ forward, up: { x: 0, y: 0, z: 0 } });
    assert.ok(basisOf(made), `forward ${JSON.stringify(forward)}`);
    assert.equal(basisWhy(made), null);
  }
  // A forward with a direction is kept as it is stored, whatever its length.
  assert.deepEqual(repaired({ forward: { x: 3, y: 0, z: 0 }, up: { x: 3, y: 0, z: 0 } }), { forward: { x: 3, y: 0, z: 0 }, up: { x: 0, y: 1, z: 0 } });
  assert.deepEqual(repaired({ forward: { x: 0, y: 5, z: 0 }, up: { x: 0, y: 0, z: 0 } }), { forward: { x: 0, y: 5, z: 0 }, up: { x: 0, y: 0, z: 1 } });
});
