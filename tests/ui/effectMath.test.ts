// An effect's numbers against values worked out by hand, and the view that plays them.
import { readFileSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";
import { BufferGeometry } from "three";
import { crateSource } from "./crateSource.ts";
import { fill } from "../../src/features/effectBuffers.ts";
import { ENDLESS, Emitter, LONGEST, MOST_PARTS, MOST_PICTURES, MOST_VERTICES, NO_KEYS_SIZE, Play, TICK, basisOf, broken, bytesOf, crtRandom, isLong, lengthOf, meshAt, meshClock, shapeOf, type Basis, type EffectMesh, type EftRecord } from "../../src/features/effectMath.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const near = (got: ArrayLike<number>, want: number[], what = "") => {
  assert.equal(got.length, want.length, what);
  want.forEach((w, i) => assert.ok(Math.abs(got[i]! - w) < 1e-6, `${what}[${i}]: ${got[i]} is not ${w}`));
};
const record = (over: Partial<EftRecord> = {}): EftRecord => ({
  ...{ randomizeVelocity: [0, 0, 0], continueEmission: 1, motionMode: 0, animationLoop: 0, meshAnimation: 0, frameInterval: 1 },
  ...{ minimumRate: 10, maximumRate: 10, minimumLifetime: 1, maximumLifetime: 1, emissionDuration: 1, angularSpeed: 0 },
  ...{ spawnHalfExtents: [0, 0, 0], acceleration: [0, 0, 0], position: [0, 0, 0], minimumVelocity: [0, 0, 0], maximumVelocity: [0, 0, 0] },
  ...{ baseAxis: 0, accelerationEnabled: 0, attractionEnabled: 0, attractionTarget: [0, 0, 0], attractionStrength: 0 },
  ...{ randomSpin: 0, spinEnabled: 0, spinSpeed: 0, rotationAxis: 0, colorKeys: [], velocityKeys: [], sizeKeys: [], alternateUv: 0 },
  ...{ initialAngleAxis: 0, minimumAngleDegrees: 0, maximumAngleDegrees: 0, textureIds: [] },
  ...over,
});
const none = () => assert.fail("no chance is taken here");
/** Chances given one by one. */
const chances = (...row: number[]) => () => row.shift() ?? assert.fail("one chance too many");
const emitter = (over: Partial<EftRecord>, random: () => number = none, mesh: EffectMesh | null = null, delay = 0) => new Emitter({ record: record(over), delay, mesh }, random);
/** One picture is born in the first step. */
const ONE = { minimumRate: 1, maximumRate: 1, emissionDuration: 0.5, continueEmission: 0 };
const CAMERA: Basis = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

test("the chances are the C runtime's rand()", () => {
  const random = crtRandom(1);
  assert.deepEqual([random(), random(), random(), random(), random()], [41, 18467, 6334, 26500, 19169]);
});

test("a sample goes up from its first number by the distance, whichever is larger, and two alike take no chance", () => {
  const e = emitter({}, chances(32767, 0, 16383.5));
  assert.equal(e.sample(5, 3), 7); // not down to 3
  assert.equal(e.sample(5, 3), 5);
  assert.equal(e.sample(2, 4), 3);
  assert.equal(e.sample(4, 4), 4);
});

test("births: the rate times the step, its rest carried once above one, at most 200 a step", () => {
  const e = emitter({ minimumLifetime: 0, maximumLifetime: 0 });
  const counts = [0.25, 0.25, 0.25, 0.25].map((s) => (e.update(s), e.particles.length));
  // 2.5 a step: the rest is 0.5, 1 (not above one), 1.5 (one more, 0.5 left), 1.
  assert.deepEqual(counts, [2, 4, 7, 9]);
  const many = emitter({ minimumRate: 1000, maximumRate: 1000 });
  many.update(0.5);
  assert.equal(many.particles.length, 200);
});

test("a rate of one to one is one picture once the time is over, and the emitter ends with its last picture", () => {
  const e = emitter(ONE);
  e.update(0.25);
  assert.equal(e.particles.length, 0);
  e.update(0.25);
  assert.equal(e.particles.length, 1);
  assert.equal(e.particles[0]!.age, 0); // newborns do not move in their own step
  for (let i = 0; i < 4; i++) e.update(0.25);
  assert.deepEqual([e.particles.length, e.active], [1, true]); // age 1 is not above its life of 1
  e.update(0.25);
  assert.deepEqual([e.particles.length, e.active], [0, false]);
});

test("a start delay: the step that ends it moves nothing either", () => {
  const e = emitter({ ...ONE, emissionDuration: 0.25 }, none, null, 0.25);
  e.update(0.25);
  assert.equal(e.particles.length, 0);
  e.update(0.25);
  assert.equal(e.particles.length, 1);
});

/** The one picture of `over`, after each step of `steps`. */
function after(over: Partial<EftRecord>, steps: number[], random: () => number = none) {
  const e = emitter({ ...ONE, minimumLifetime: 9, maximumLifetime: 9, ...over }, random);
  e.update(0.5);
  for (const s of steps) e.update(s);
  return e.particles[0]!;
}

test("motion: straight on, with the pull of acceleration felt one step later", () => {
  const p = after({ minimumVelocity: [2, 0, 0], maximumVelocity: [2, 0, 0], accelerationEnabled: 1, acceleration: [0, -8, 0] }, [0.5, 0.5]);
  near(p.position, [2, -2, 0]); // 2 × 0.5 twice; the fall: 0, then -4 × 0.5
  near(p.velocity, [2, -8, 0]);
});

test("motion: the three orbits turn the velocity, add it again by the step, and leave the place alone", () => {
  // A quarter turn in half a second.
  const orbit = (motionMode: number, v: [number, number, number]) => after({ motionMode, angularSpeed: Math.PI, minimumVelocity: v, maximumVelocity: v }, [0.5]);
  near(orbit(1, [4, 0, 0]).velocity, [2, 0, 4]); // x to z, and 4 × 0.5 more x
  near(orbit(2, [4, 0, 0]).velocity, [2, -4, 0]);
  near(orbit(3, [0, 0, 4]).velocity, [0, 4, 2]);
  near(orbit(1, [4, 0, 0]).position, [0, 0, 0]);
  near(orbit(4, [4, 0, 0]).velocity, [4, 0, 0]); // any other mode does not move
});

test("sizes go from key to key, stop at the one aimed at, and the last key sets its own", () => {
  const sizeKeys = [{ minimum: 1, maximum: 1, time: 0 }, { minimum: 3, maximum: 3, time: 1 }];
  const sizes = [1, 2, 3, 4, 5].map((n) => after({ sizeKeys }, Array(n).fill(0.25)).size);
  near(sizes, [1.5, 2, 2.5, 3, 3]);
  assert.equal(after({}, [0.25]).size, 0.3); // no keys
});

test("velocity keys make it grow by the step times the key, the key itself moving on", () => {
  const velocityKeys = [{ value: 1, time: 0 }, { value: 3, time: 1 }];
  const p = after({ velocityKeys, minimumVelocity: [8, 0, 0], maximumVelocity: [8, 0, 0] }, [0.5]);
  near(p.velocity, [16, 0, 0]); // growth 1 + 2 × 0.5 = 2: 8 + 8 × 0.5 × 2
});

test("a pull goes to its target at its strength, and is nothing on the target itself", () => {
  const pull = { attractionEnabled: 1, attractionTarget: [0, 3, 4] as [number, number, number], attractionStrength: 10 };
  near(after(pull, [0.5]).velocity, [0, 3, 4]); // 5 away: (0, 0.6, 0.8) × 10 × 0.5
  near(after({ ...pull, position: [0, 3, 4] }, [0.5]).velocity, [0, 0, 0]);
});

test("colours: one key a step, the slope kept after the last, and unseen at first without any", () => {
  const colorKeys = [{ rgba: [1, 0, 0, 1] as [number, number, number, number], time: 0 }, { rgba: [0, 1, 0, 0] as [number, number, number, number], time: 1 }];
  near(after({ colorKeys }, [0.25]).rgba, [0.75, 0.25, 0, 0.75]);
  near(after({ colorKeys }, [0.5, 0.5, 0.5]).rgba, [-0.5, 1.5, 0, -0.5]);
  near(after({ minimumLifetime: 4, maximumLifetime: 4 }, [1]).rgba, [0.25, 0.25, 0.25, 0.25]);
  assert.deepEqual(bytesOf([1.5, 1, 0.5, -0.2]), [255, 255, 128, 0]);
});

test("a picture list: the next picture once the interval is passed, round again only when it loops", () => {
  const frames = (animationLoop: number) => {
    const e = emitter({ animationLoop, frameInterval: 0.25, textureIds: [4, 5] });
    return [0.25, 0.25, 0.25, 0.25].map((s) => (e.update(s), e.frame));
  };
  assert.deepEqual(frames(1), [0, 1, 1, 0]); // a quarter is not above a quarter
  assert.deepEqual(frames(0), [0, 1, 1, 1]);
});

const MESH: EffectMesh = {
  frames: [{ key: 0, positions: [0, 0, 0, 1, 0, 0], uvs: [0, 0, 1, 0] }, { key: 10, positions: [0, 0, 0, 1, 10, 0], uvs: [0, 0, 1, 1] }],
  indices: [0, 1, 1],
};

test("a mesh's clock: 30 keys a second, above its last key back to none or held there", () => {
  assert.equal(meshClock(0, 0.1, 10, true), 3);
  assert.equal(meshClock(7, 0.1, 10, true), 10);
  assert.equal(meshClock(8, 0.1, 10, true), 0);
  assert.equal(meshClock(8, 0.1, 10, false), 10);
  near(meshAt(MESH, 2.5, 2).positions, [0, 0, 0, 2, 5, 0]);
  near(meshAt(MESH, 2.5, 2).uvs, [0, 0, 1, 0.25]); // not made larger
  near(meshAt(MESH, 12, 1).positions, [0, 0, 0, 1, 10, 0]);
});

test("a moving mesh is the path its pictures are born on; a still one is drawn on each", () => {
  const path = emitter({ ...ONE, meshAnimation: 1, emissionDuration: 0.1 }, none, MESH);
  path.update(0.1);
  near(path.particles[0]!.position, [1, 3, 0]); // its last vertex at key 3
  assert.equal(shapeOf(path, CAMERA).indices.length, 6);
  const each = emitter({ ...ONE, sizeKeys: [{ minimum: 2, maximum: 2, time: 0 }] }, none, MESH);
  each.update(0.5);
  const shape = shapeOf(each, CAMERA);
  near(shape.positions, [0, 0, 0, 2, 0, 0]);
  assert.deepEqual(shape.indices, [0, 1, 1]);
});

/** The corners of one picture of size 2. */
function corners(over: Partial<EftRecord>, camera = CAMERA, steps: number[] = []) {
  const e = emitter({ ...ONE, minimumLifetime: 9, maximumLifetime: 9, sizeKeys: [{ minimum: 2, maximum: 2, time: 0 }], ...over });
  e.update(0.5);
  for (const s of steps) e.update(s);
  return shapeOf(e, camera);
}

test("a picture of an emitter without size keys is 0.3 across, 0.15 to each side, as Episode 6's game draws it", () => {
  // Game.exe: the float at 0x748344 (0.3) is stored when the size-key count is zero (0x5906a5), and the quad is half
  // of the size to each side (0x58d9b2).
  assert.equal(NO_KEYS_SIZE, 0.3);
  const e = emitter({ ...ONE, minimumLifetime: 9, maximumLifetime: 9 });
  e.update(0.5);
  assert.equal(e.particles[0]!.size, 0.3);
  const xs = [0, 3, 6, 9].map((i) => shapeOf(e, CAMERA).positions[i]!), ys = [1, 4, 7, 10].map((i) => shapeOf(e, CAMERA).positions[i]!);
  near([Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)], [-0.15, 0.15, -0.15, 0.15]);
  // It keeps that size for its whole life: with no key there is nothing to grow to.
  for (let i = 0; i < 100; i++) e.update(0.05);
  assert.equal(e.particles[0]!.size, 0.3);
  // One key or more: the first key's, by chance between its two numbers, and never the 0.3.
  const keyed = emitter({ ...ONE, sizeKeys: [{ minimum: 1, maximum: 3, time: 0 }] }, chances(16383.5));
  keyed.update(0.5);
  assert.equal(keyed.particles[0]!.size, 2);
});

test("where a picture stands: to the camera, on the ground, upright, or as the world does", () => {
  const camera: Basis = [[0, 0, 1], [0, 1, 0], [-1, 0, 0]]; // looks to -x
  near(corners({}, camera).positions.slice(0, 3), [0, 1, -1]);
  near(corners({ baseAxis: 1 }).positions.slice(0, 3), [-1, 0, 1]); // its top goes to +z
  near(corners({ baseAxis: 3 }, camera).positions.slice(0, 3), [-1, 1, 0]);
  // Upright turns by the heading only: a camera looking down still sees it standing.
  const down: Basis = [[1, 0, 0], [0, 0.6, 0.8], [0, -0.8, 0.6]];
  near(basisOf(record({ baseAxis: 2 }), down).flat(), CAMERA.flat());
});

test("the first angle turns a picture about its axis, the spin turns it the other way round, an orbit moves it by its velocity", () => {
  const quarter = { minimumAngleDegrees: 90, maximumAngleDegrees: 90, initialAngleAxis: 3 };
  near(corners(quarter).positions.slice(0, 3), [-1, -1, 0]); // the top left corner comes to the bottom left
  const spin = { spinEnabled: 1, spinSpeed: Math.PI, rotationAxis: 3 };
  near(corners(spin, CAMERA, [0.5]).positions.slice(0, 3), [1, 1, 0]);
  near(corners({ motionMode: 4, minimumVelocity: [5, 0, 0], maximumVelocity: [5, 0, 0] }).positions.slice(0, 3), [4, 1, 0]);
  assert.deepEqual(corners({ alternateUv: 1 }).uvs, [-1, 0, 1, 0, -1, 2, 1, 2]);
});

test("a time shows the same picture however it is reached, and the length is where the last picture is gone", () => {
  const parts = [{ record: record({ maximumLifetime: 2, maximumVelocity: [3, 3, 3], maximumRate: 60 }), delay: 0.5, mesh: null }];
  const [a, b] = [new Play(parts), new Play(parts)];
  a.to(2);
  for (const at of [3, 1, 1.5, 2]) b.to(at);
  assert.ok(a.emitters[0]!.particles.length > 5);
  assert.deepEqual(a.emitters[0]!.particles, b.emitters[0]!.particles);
  assert.equal(lengthOf(parts), ENDLESS);
  const ends = [{ record: record({ continueEmission: 0, maximumLifetime: 2, emissionDuration: 3 }), delay: 0.5, mesh: null }];
  assert.equal(lengthOf(ends), 5.5);
  const play = new Play(ends);
  play.to(5.5 + 3 * TICK);
  assert.equal(play.emitters[0]!.active, false);
});

test("no number of a file makes the player run on: the length, the steps of one call, the pictures and their corners", () => {
  // The longest effect of EP4 to EP8 that ends takes 68 s; EP6's and EP8's quest effects give 10,000 s.
  assert.ok(LONGEST >= 68);
  for (const over of [{ emissionDuration: 1e7 }, { emissionDuration: Infinity }, { maximumLifetime: 1e30 }]) {
    const parts = [{ record: record({ continueEmission: 0, ...over }), delay: 0, mesh: null }];
    assert.deepEqual([lengthOf(parts), isLong(parts)], [LONGEST, true], JSON.stringify(over));
  }
  const one = (delay: number, over: Partial<EftRecord> = {}) => [{ record: record({ continueEmission: 0, ...over }), delay, mesh: null }];
  assert.deepEqual([lengthOf(one(1e9)), lengthOf(one(Infinity)), lengthOf(one(NaN))], [LONGEST, LONGEST, 2]);
  assert.equal(lengthOf(one(0, { emissionDuration: NaN })), 0);
  assert.deepEqual([lengthOf(one(0)), isLong(one(0))], [2, false]);

  const play = new Play(one(0));
  assert.equal(play.to(1, 30), false);
  assert.equal(play.to(1, 30), true);
  const all = new Play(one(0));
  assert.equal(all.to(1), true);
  assert.deepEqual(play.emitters[0]!.particles, all.emitters[0]!.particles);
  for (const at of [1e9, Infinity]) {
    let calls = 0;
    const long = new Play(one(0));
    while (!long.to(at, 600)) assert.ok(++calls < 100);
  }

  const many = { minimumRate: 1e6, maximumRate: 1e6, minimumLifetime: 0, maximumLifetime: 0 };
  const crowd = new Play([...one(0, { ...many, continueEmission: 1 }), ...one(0, { ...many, continueEmission: 1 })]);
  crowd.to(2);
  assert.equal(crowd.emitters.reduce((n, e) => n + e.particles.length, 0), MOST_PICTURES);
  assert.equal(crowd.cut, true);
  assert.equal(all.cut, false);

  const corners = 20_000;
  const mesh: EffectMesh = { frames: [{ key: 0, positions: new Float32Array(corners * 3), uvs: new Float32Array(corners * 2) }], indices: [0, 1, 2] };
  const heavy = new Emitter({ record: record(), delay: 0, mesh }, none);
  heavy.update(1);
  assert.equal(heavy.particles.length, 10);
  const shape = shapeOf(heavy, CAMERA);
  assert.equal(shape.positions.length / 3, Math.floor(MOST_VERTICES / corners) * corners);
  assert.equal(shape.cut, true);
  assert.deepEqual([shapeOf(heavy, CAMERA, 1).cost, shapeOf(heavy, CAMERA, 1).cut], [0, true]);
  // As many triangles on few corners are as much work.
  const dense: EffectMesh = { frames: mesh.frames.map((f) => ({ ...f, positions: [0, 0, 0], uvs: [0, 0] })), indices: new Uint32Array(MOST_VERTICES * 3 + 3) };
  const tangled = new Emitter({ record: record(), delay: 0, mesh: dense }, none);
  tangled.update(1);
  assert.deepEqual(shapeOf(tangled, CAMERA).indices, []);
  assert.ok(MOST_PARTS > 436, "EP6's monster.EFT has 436 emitters");
});

test("an emitter with a number that is none says so", () => {
  assert.equal(broken(record()), false);
  assert.equal(broken(record({ sizeKeys: [{ minimum: null as unknown as number, maximum: 1, time: 0 }] })), true);
  assert.equal(broken(record({ spinSpeed: NaN })), true);
});

test("an emitter keeps its buffers from picture to picture, and takes larger ones only when it needs them", () => {
  const picture = (count: number) => {
    const e = emitter({ minimumRate: count, maximumRate: count });
    e.update(1);
    return shapeOf(e, CAMERA);
  };
  const first = fill(new BufferGeometry(), picture(5));
  const held = first.getAttribute("position");
  for (const count of [5, 3, 5]) {
    assert.equal(fill(first, picture(count)), first);
    assert.equal(first.getAttribute("position"), held);
    assert.equal(first.drawRange.count, count * 6);
  }
  near(Array.from(held.array).slice(0, 3), [-0.15, 0.15, -0]); // z turned round for the screen
  let gone = 0;
  first.addEventListener("dispose", () => gone++);
  const larger = fill(first, picture(50));
  assert.notEqual(larger, first);
  assert.deepEqual([gone, larger.drawRange.count], [1, 300]);
});

test("every field the player reads is one the Rust reader gives", () => {
  const rust = crateSource("art", "src/effect/eft.rs");
  const fields = (text: string, start: string) => new Set([...text.slice(text.indexOf(start)).split("\n}")[0]!.matchAll(/^\s+(?:pub )?(\w+)\??:/gm)].map((m) => m[1]!.replace(/_(\w)/g, (_, c: string) => c.toUpperCase())));
  const given = fields(rust, "pub struct EftRecord {");
  assert.ok(given.size > 35);
  for (const name of fields(read("src/features/effectMath.ts"), "export interface EftRecord {")) assert.ok(given.has(name), `EftRecord.${name}`);
  const summary = fields(rust, "pub struct RecordSummary {");
  for (const name of fields(read("src/features/effectStage.ts"), "interface Summary {")) assert.ok(summary.has(name), `RecordSummary.${name}`);
});

test("the player loads on first use, says whose picture it is, and has play, pause and a way back to the start", () => {
  // An effect opens in its inspector, which holds the player.
  const viewer = read("src/features/ModelViewer.tsx");
  assert.match(viewer, /const EffectInspect = lazy\(\(\) => import\("\.\/effectInspect\/EffectInspect"\)\);/);
  assert.match(viewer, /<EffectInspect info=\{info\} start=\{startSequence\} \/>/);
  const inspect = read("src/features/effectInspect/EffectInspect.tsx");
  assert.match(inspect, /const EffectPlay = lazy\(\(\) => import\("\.\.\/EffectPlay"\)\);/);
  assert.match(inspect, /<EffectPlay info=\{info\} hidden=\{hidden\} start=\{start\} \/>/);
  const play = read("src/features/EffectPlay.tsx");
  assert.match(play, /The studio's own picture, worked out from the game's rules: the game may show it otherwise\./);
  assert.match(play, /<ClipBar /);
  const stage = read("src/features/effectStage.ts");
  assert.match(stage, /for \(const key of keys\) \{\s+if \(!live\(\)\) return null;/);
  assert.match(stage, /setAttribute\("aria-label", /);
  assert.match(read("src/components/ClipBar.tsx"), /label="Back to the start" disabled=\{still\} onClick=\{\(\) => go\(0\)\}/);
});
