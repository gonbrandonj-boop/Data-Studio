// A moving building's motion (a MANI row) as Episode 6's Game.exe steps and draws it: FORMAT_SPEC.md, "`.mani` motion".
import { test } from "node:test";
import assert from "node:assert/strict";
import { maniMatrix, maniWords, posed, started, stepped, turned, type ManiRule } from "../../src/features/servermap/anim/maniMotion.ts";
import { placed } from "../../src/features/servermap/clientModels.ts";

const zero = { x: 0, y: 0, z: 0 };
const still: ManiRule = {
  interval: 33, swing: 0, swingAxis: zero, swingLimit: 0, swingStep: 0, swingPause: 0, orbit: 0, orbitAxis: zero, orbitStep: 0, orbitRadius: 0,
  spin: 0, spinAxis: zero, spinStep: 0, move: 0, movePause: 0, moveDirection: zero, moveSpeed: 0, moveAcceleration: 0, moveDistance: 0,
};
const near = (a: number, b: number, eps = 1e-5) => assert.ok(Math.abs(a - b) < eps, `${a} is ${b}`);
const nearAll = (a: readonly number[], b: readonly number[], eps = 1e-5) => (assert.equal(a.length, b.length), a.forEach((v, i) => near(v, b[i]!, eps)));
/** A model that stands at the origin, looking along the game's z with y up: its scene matrix is the identity. */
const plain = { position: zero, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } };

test("a step is taken once the timer has reached the interval, and what is over is dropped", () => {
  const m = { ...still, spin: 1, spinAxis: { x: 0, y: 1, z: 0 }, spinStep: 0.5 };
  const s = started(m);
  // 16.7 ms a frame is 16 whole milliseconds: 16, 32, then 48 reaches 33.
  assert.deepEqual([16.7, 16.7, 16.7].map((ms) => stepped(m, s, ms)), [false, false, true]);
  assert.equal(s.timer, 0);
  near(s.spinAngle, 0.5);
  // A long frame takes one step, never two.
  assert.equal(stepped(m, s, 100), true);
  near(s.spinAngle, 1);
  assert.equal(s.timer, 0);
});

test("so the same motion is slower at 60 frames a second than at 30", () => {
  const m = { ...still, spin: 1, spinAxis: { x: 0, y: 1, z: 0 }, spinStep: 1 };
  const steps = (ms: number, frames: number) => {
    const s = started(m);
    let n = 0;
    for (let i = 0; i < frames; i++) if (stepped(m, s, ms)) n++;
    return n;
  };
  assert.equal(steps(1000 / 30, 30), 30);
  assert.equal(steps(1000 / 60, 60), 20);
});

test("a spin and an orbit go back to 0 once they reach 360", () => {
  const m = { ...still, spin: 1, spinStep: 100, orbit: 1, orbitStep: 180 };
  const s = started(m);
  for (let i = 0; i < 3; i++) stepped(m, s, 33);
  assert.deepEqual([s.spinAngle, s.orbitAngle], [300, 180], "the orbit reached 360 on its second step and began again");
  stepped(m, s, 33);
  assert.deepEqual([s.spinAngle, s.orbitAngle], [0, 0], "400 is past 360: 0, not 40");
});

test("a swing turns back at its limit and waits there, counting only on the frames that step", () => {
  const m = { ...still, swing: 1, swingAxis: { x: 0, y: 0, z: 1 }, swingLimit: 0.25, swingStep: 0.125, swingPause: 60 };
  const s = started(m);
  near(s.swingStep, 0.125);
  stepped(m, s, 33);
  assert.deepEqual([s.swingAngle, s.swingBack, s.swingPause], [0.125, false, 0]);
  stepped(m, s, 33);
  assert.deepEqual([s.swingAngle, s.swingBack, s.swingPause], [0.25, true, 60], "at the limit it turns and waits");
  // A frame too short to step does not count the wait down.
  assert.equal(stepped(m, s, 10), false);
  assert.equal(s.swingPause, 60);
  stepped(m, s, 23); // the step of 10 + 23 ms takes this frame's 23 off
  assert.deepEqual([s.swingAngle, s.swingPause], [0.25, 37]);
  stepped(m, s, 40);
  assert.equal(s.swingPause, -3);
  stepped(m, s, 33);
  assert.deepEqual([s.swingAngle, s.swingBack], [0.125, true], "then it goes down");
  for (let i = 0; i < 3; i++) stepped(m, s, 33);
  assert.deepEqual([s.swingAngle, s.swingBack, s.swingPause], [-0.25, false, 60]);
});

test("a move goes to its far end, is put on it, and comes back from there at the file's speed", () => {
  const m = { ...still, move: 1, moveDirection: { x: 0, y: 2, z: 0 }, moveDistance: 1.5, moveSpeed: 1, moveAcceleration: 2, movePause: 50 };
  const s = started(m);
  assert.deepEqual(s.to, [0, 3, 0], "the direction as stored, times the distance");
  assert.equal(s.speed, 1);
  stepped(m, s, 33);
  assert.deepEqual([s.at, s.speed], [[0, 1, 0], 2], "one step of a unit way times the speed; then the speed times the acceleration");
  stepped(m, s, 33);
  assert.deepEqual([s.at, s.speed, s.movePause], [[0, 3, 0], 4, 0], "exactly at the end is not past it");
  stepped(m, s, 33);
  assert.deepEqual([s.at, s.from, s.to, s.speed, s.movePause], [[0, 3, 0], [0, 3, 0], [0, 0, 0], 1, 50], "past it: on the end, the ends changed, waiting");
  stepped(m, s, 33);
  stepped(m, s, 33);
  assert.deepEqual([s.at, s.movePause], [[0, 3, 0], -16]);
  stepped(m, s, 33);
  assert.deepEqual(s.at, [0, 2, 0], "back towards the row's position");
});

test("a move between two ends that are the same place draws nothing, as in the game", () => {
  const m = { ...still, move: 1, moveSpeed: 1, moveAcceleration: 1 };
  const s = started(m);
  assert.ok(maniMatrix(m, s, plain), "before its first step it stands on the row");
  stepped(m, s, 33);
  assert.ok(Number.isNaN(s.at[0]));
  assert.equal(maniMatrix(m, s, plain), null);
});

test("the rotation is the game's own matrix of the quaternion, also for an axis that is not a unit one", () => {
  // A quarter turn about y: a row vector along x comes out along z.
  nearAll(turned({ x: 0, y: 1, z: 0 }, Math.PI / 2), [0, 0, 1, 0, 1, 0, -1, 0, 0]);
  // Nothing makes the axis a unit one: with (1, 0, 1) and half a turn the quaternion is (1, 0, 1, 0).
  nearAll(turned({ x: 1, y: 0, z: 1 }, Math.PI), [-1, 0, 2, 0, -3, 0, 2, 0, -1]);
});

test("swing comes before spin, the orbit's arm is (0, 0, 1) turned, and the move is added to it", () => {
  const x = { x: 1, y: 0, z: 0 }, y = { x: 0, y: 1, z: 0 };
  const m = { ...still, swing: 1, swingAxis: x, spin: 1, spinAxis: y, orbit: 1, orbitAxis: y, orbitRadius: 4, move: 1 };
  const s = { ...started(m), swingAngle: Math.PI / 2, spinAngle: Math.PI / 2, orbitAngle: Math.PI / 2, at: [1, 2, 3] as [number, number, number] };
  const { turn, offset } = posed(m, s);
  // (1, 0, 0) is left by the swing about x, then turned onto z by the spin about y.
  nearAll(turn.slice(0, 3), [0, 0, 1]);
  // (0, 1, 0) is turned by the swing first, onto -z (the game's matrix times a row vector), which the spin then takes
  // to x. Spin first would leave it on -z.
  nearAll(turn.slice(3, 6), [1, 0, 0]);
  nearAll(offset, [-4 + 1, 2, 3], 1e-5);
  nearAll(posed({ ...m, orbit: 0, move: 0 }, s).offset, [0, 0, 0]);
  nearAll(posed({ ...m, move: 0 }, started(m)).offset, [0, 0, 4]);
});

test("the scene's matrix is the still model's times the rotation, with z negated on both sides", () => {
  const m = { ...still, spin: 1, spinAxis: { x: 0, y: 1, z: 0 } };
  nearAll(maniMatrix(m, started(m), plain)!, placed(plain)!);
  // A quarter turn about y takes the game's x to its z: the scene's x to its -z.
  const quarter = maniMatrix(m, { ...started(m), spinAngle: Math.PI / 2 }, plain)!;
  nearAll(quarter.slice(0, 3), [0, 0, -1]);
  nearAll(quarter.slice(8, 11), [1, 0, 0]);
  // The orbit moves the place, not the model: 2 along the game's z is -2 along the scene's.
  const round = { ...still, orbit: 1, orbitAxis: { x: 0, y: 1, z: 0 }, orbitRadius: 2 };
  nearAll(maniMatrix(round, started(round), { ...plain, position: { x: 10, y: 5, z: 7 } })!.slice(12, 15), [10, 5, -9]);
  assert.equal(maniMatrix(m, started(m), { ...plain, forward: zero }), null, "a row that gives no direction draws nothing");
});

test("a motion is said in words", () => {
  assert.equal(maniWords(still), "stands still");
  assert.equal(maniWords({ ...still, spin: 1, move: 1 }), "spins, moves to and fro");
});
