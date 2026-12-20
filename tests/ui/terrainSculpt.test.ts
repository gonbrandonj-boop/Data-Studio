// The other terrain brushes (terrain/sculpt.ts), the brush's shape and falloff (terrain/shape.ts) and the measuring of
// the ground (terrain/measure.ts), as pure rules on a small field. What is drawn again after a stroke (terrain/live.ts)
// is run on real three.js meshes. The hook and the panel reach React and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as THREE from "three";
import { boxOf, dab, paintDab, strokeOp, weightOf, type Brush, type Field } from "../../src/features/servermap/terrain/brush.ts";
import { changedBox, redrawGround, takeGround, type GroundView } from "../../src/features/servermap/terrain/live.ts";
import { measured, measuredWords, slopeAt } from "../../src/features/servermap/terrain/measure.ts";
import { alongSpline, erode, MORE, noiseAt, sculptDab, splinePath, tilt } from "../../src/features/servermap/terrain/sculpt.ts";
import { CIRCLE, edge, maskAt, maskOf, MOST_MASK, outline, outOf, reachOf, weightAt, type Shape } from "../../src/features/servermap/terrain/shape.ts";
import { CELL, heightAt, PATCH } from "../../src/features/servermap/place.ts";
import type { ClientMap } from "../../src/features/servermap/legacyGround.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
/** A flat field of `side` by `side` samples at height `y`. */
const flat = (side = 17, y = 0): Field => ({ side, heights: new Float32Array(side * side).fill(y), materials: new Uint8Array(side * side) });
const at = (f: Field, c: number, r: number) => f.heights[r * f.side + c]!;
const sum = (f: Field) => f.heights.reduce((a, b) => a + b, 0);
const shape = (kind: Shape["kind"], more: Partial<Shape> = {}): Shape => ({ ...CIRCLE, kind, ...more });
const near = (a: number, b: number, by = 1e-4) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);

test("a brush's falloff: whole up to where it begins, a hard edge at 0, the old cosine at 1", () => {
  assert.deepEqual([edge(0, 1), edge(0.5, 1), edge(1, 1), edge(2, 1)], [1, 0.5, 0, 0]);
  // A falloff of 0.25: whole over three quarters of the way out, then down to nothing at the edge.
  assert.deepEqual([edge(0, 0.25), edge(0.75, 0.25), edge(1, 0.25)], [1, 1, 0]);
  near(edge(0.875, 0.25), 0.5);
  // A hard edge: whole right up to it.
  assert.deepEqual([edge(0.999, 0), edge(1, 0)], [1, 0]);
  // A brush with no falloff said falls off from its middle, as it always did.
  near(weightOf({ size: 4, strength: 1 }, 2, 0), 0.5);
  near(weightOf({ size: 4, strength: 1, falloff: 0 }, 3.9, 0), 1);
});

test("a square reaches into its corners, a rectangle is longer one way, and both turn about the middle", () => {
  // A corner of a square of half-width 4 is on its edge; for a circle it is outside.
  assert.equal(outOf(4, 4, 4, shape("square")), 1);
  assert.ok(outOf(4, 4, 4, CIRCLE) > 1);
  near(weightAt(3.9, 3.9, 4, 0, shape("square")), 1);
  assert.equal(weightAt(3.9, 3.9, 4, 0, CIRCLE), 0);
  // A rectangle three times as long as it is wide: 11 units along z is inside, 5 along x is not.
  const long = shape("rect", { aspect: 3 });
  assert.ok(outOf(0, 11, 4, long) < 1 && outOf(5, 0, 4, long) > 1);
  // Turned a quarter, it is long along x.
  const turned = shape("rect", { aspect: 3, turn: 90 });
  assert.ok(outOf(11, 0, 4, turned) < 1 && outOf(0, 5, 4, turned) > 1);
  // What it can reach covers its corners whichever way it is turned, and its outline closes on its edge.
  assert.ok(reachOf(4, long) >= Math.hypot(4, 12) - 1e-9);
  assert.equal(reachOf(4, CIRCLE), 4);
  for (const s of [CIRCLE, shape("square", { turn: 30 }), long]) for (const [dx, dz] of outline(4, s)) near(outOf(dx, dz, 4, s), 1, 1e-9);
  assert.ok(outline(4, long, 0.5).every(([dx, dz]) => Math.abs(outOf(dx, dz, 4, long) - 0.5) < 1e-9));
});

test("a square and a rectangle shape and paint the samples they cover, corners and all", () => {
  const f = flat();
  const brush: Brush = { size: 5, strength: 1, falloff: 0, shape: shape("square") };
  // The corner sample (2 samples out each way) is raised as much as the middle; a circle would leave it.
  dab(f, "raise", 16, 16, brush);
  assert.equal(at(f, 10, 10), at(f, 8, 8));
  assert.equal(at(f, 11, 8), 0);
  const round = flat();
  dab(round, "raise", 16, 16, { size: 5, strength: 1, falloff: 0 });
  assert.deepEqual([at(round, 10, 10), at(round, 10, 8)], [0, at(f, 8, 8)]);
  // The samples a long, turned rectangle can reach are all in its box.
  const long: Brush = { size: 2, strength: 1, falloff: 0, shape: shape("rect", { aspect: 3, turn: 90 }) };
  const g = flat();
  dab(g, "raise", 16, 16, long);
  assert.ok(at(g, 10, 8) > 0 && at(g, 6, 8) > 0, "long along x");
  assert.equal(at(g, 8, 10), 0, "and only 2 units wide along z");
  const box = boxOf(g.side, 16, 16, long)!;
  assert.ok(box.x <= 6 && box.x + box.w - 1 >= 10);
  // Paint: the same samples take the slot.
  const p = flat();
  paintDab(p, 16, 16, 4, 3, shape("square"));
  assert.deepEqual([p.materials[10 * 17 + 10], p.materials[8 * 17 + 8], p.materials[8 * 17 + 11]], [3, 3, 0]);
  paintDab(p, 16, 16, 4, 5);
  assert.equal(p.materials[10 * 17 + 10], 3, "a circle does not reach the corner");
});

test("a mask is a picture's brightness: white the whole brush, black none of it, the picture's alpha taken with it", () => {
  // A picture of 2 by 2: white on the left, black on the right.
  const white = [255, 255, 255, 255], black = [0, 0, 0, 255];
  const mask = maskOf(new Uint8ClampedArray([...white, ...black, ...white, ...black]), 2, 2)!;
  assert.equal(mask.side, 2);
  assert.deepEqual([...mask.values], [1, 0, 1, 0]);
  // A picture that is not square is not stretched: the square beside it is none of the brush.
  assert.deepEqual([...maskOf(new Uint8ClampedArray([...white, ...white]), 2, 1)!.values].sort(), [0, 0, 1, 1]);
  near(maskAt(mask, -1, 0), 1);
  near(maskAt(mask, 1, 0), 0);
  near(maskAt(mask, 0, 0), 0.5);
  assert.equal(maskAt(mask, 1.01, 0), 0);
  const s = shape("mask", { mask });
  near(weightAt(-4, 0, 4, 1, s), 1);
  near(weightAt(4, 0, 4, 1, s), 0);
  assert.equal(weightAt(0, 0, 4, 1, shape("mask")), 0, "no picture picked: nothing");
  // Half see-through white is half a brush; a big picture is scaled down; none at all is no mask.
  near(maskOf(new Uint8ClampedArray([255, 255, 255, 128]), 1, 1)!.values[0]!, 128 / 255);
  assert.equal(maskOf(new Uint8ClampedArray(600 * 300 * 4), 600, 300)!.side, MOST_MASK);
  assert.equal(maskOf(new Uint8ClampedArray(0), 0, 0), null);
  // A raise through it lifts the white side only.
  const f = flat();
  dab(f, "raise", 16, 16, { size: 4, strength: 1, shape: s });
  assert.ok(at(f, 6, 8) > 1 && at(f, 10, 8) === 0);
});

test("an exact height is the number typed where the brush is whole, and a stroke of it is stored in the file's steps", () => {
  const f = flat(17, 3), before = f.heights.slice();
  const box = sculptDab(f, "level", 16, 16, { size: 6, strength: 1, falloff: 0.5 }, 12.34)!;
  // Whole over the inner half: exactly the height typed. Outside the brush nothing moved.
  near(at(f, 8, 8), 12.34);
  near(at(f, 9, 8), 12.34);
  assert.ok(at(f, 10, 8) > 3 && at(f, 10, 8) < 12.34);
  assert.equal(at(f, 12, 8), 3);
  const op = strokeOp(f, before, box, true)!;
  assert.equal(op.op, "ground");
  // 12.34 - 3 = 9.34 units = 467 steps of 0.02.
  assert.equal(op.op === "ground" && op.rise[(8 - box.z) * box.w + (8 - box.x)], 467);
  // Half strength goes half the way each dab.
  const g = flat(17, 0);
  sculptDab(g, "level", 16, 16, { size: 6, strength: 0.5, falloff: 0 }, 10);
  near(at(g, 8, 8), 5);
});

test("a plateau only raises; terraces are steps of the height typed", () => {
  const f = flat(17, 2);
  f.heights[8 * 17 + 8] = 9;
  sculptDab(f, "plateau", 16, 16, { size: 6, strength: 1, falloff: 0 }, 5);
  assert.equal(at(f, 8, 8), 9, "higher ground stays");
  assert.equal(at(f, 7, 8), 5);
  assert.equal(at(f, 12, 8), 2);
  const g = flat(17, 0);
  for (let c = 0; c < 17; c++) for (let r = 0; r < 17; r++) g.heights[r * 17 + c] = c * 0.7;
  sculptDab(g, "terrace", 16, 16, { size: 20, strength: 1, falloff: 0, shape: shape("square") }, 0, { ...MORE, step: 4 });
  assert.deepEqual([at(g, 0, 8), at(g, 2, 8), at(g, 3, 8), at(g, 8, 8), at(g, 9, 8), at(g, 16, 8)], [0, 0, 4, 4, 8, 12]);
});

test("noise is the same for one seed, other for another, between -1 and 1, and a dab of it moves the ground both ways", () => {
  assert.equal(noiseAt(13.5, 40.25, 16, 7), noiseAt(13.5, 40.25, 16, 7));
  assert.notEqual(noiseAt(13.5, 40.25, 16, 7), noiseAt(13.5, 40.25, 16, 8));
  let low = 1, high = -1;
  for (let i = 0; i < 4000; i++) {
    const v = noiseAt(i * 1.37, i * 0.61, 16, 3);
    [low, high] = [Math.min(low, v), Math.max(high, v)];
  }
  assert.ok(low >= -1 && high <= 1 && low < -0.4 && high > 0.4, `${low}..${high}`);
  // Two points a tenth of a bump apart are near each other: it is smooth, not static.
  assert.ok(Math.abs(noiseAt(50, 50, 64, 3) - noiseAt(51, 50, 64, 3)) < 0.2);
  const f = flat(65), g = flat(65);
  const brush: Brush = { size: 60, strength: 1, falloff: 0, shape: shape("square") };
  sculptDab(f, "noise", 64, 64, brush, 0, { ...MORE, scale: 8, seed: 5 });
  sculptDab(g, "noise", 64, 64, brush, 0, { ...MORE, scale: 8, seed: 5 });
  assert.deepEqual(f.heights, g.heights);
  assert.ok(f.heights.some((y) => y > 0.3) && f.heights.some((y) => y < -0.3));
});

test("erosion lets ground that is too steep slide to its lowest neighbour, and loses none of it", () => {
  const f = flat(17, 0);
  f.heights[8 * 17 + 8] = 10; // a spike
  const all = sum(f);
  const box = erode(f, 16, 16, { size: 8, strength: 1, falloff: 0 }, 30)!;
  assert.ok(at(f, 8, 8) < 10, "the spike came down");
  near(sum(f), all, 1e-3);
  // What slid is on one neighbour.
  const took = [at(f, 9, 8), at(f, 7, 8), at(f, 8, 9), at(f, 8, 7)].filter((y) => y > 0);
  assert.equal(took.length, 1);
  near(took[0]! + at(f, 8, 8), 10, 1e-3);
  assert.ok(box.w >= 9 && box.h >= 9);
  // Ground no steeper than it holds is left alone: 1 unit a sample is 26.6 degrees.
  const g = flat(17, 0);
  for (let c = 0; c < 17; c++) for (let r = 0; r < 17; r++) g.heights[r * 17 + c] = c;
  const was = g.heights.slice();
  erode(g, 16, 16, { size: 8, strength: 1, falloff: 0 }, 30);
  assert.deepEqual(g.heights, was);
  erode(g, 16, 16, { size: 8, strength: 1, falloff: 0 }, 10);
  assert.notDeepEqual(g.heights, was);
});

test("a slope is the plane through the first point, rising the angle typed the way the drag went", () => {
  const f = flat(33, 5);
  // 45 degrees up along +x from (32, 5, 32).
  tilt(f, 32, 32, { size: 40, strength: 1, falloff: 0, shape: shape("square") }, [32, 5, 32], [1, 0], 1);
  near(at(f, 16, 16), 5);
  near(at(f, 20, 16), 13);
  near(at(f, 12, 3), -3);
  // Along z it is level.
  near(at(f, 16, 0), at(f, 16, 32));
  // What stands on it is read from its triangles: half way between two samples, half way between their heights.
  near(heightAt(f, 33, 32)!, 6);
});

test("a curve passes through every point clicked, in steps no longer than asked", () => {
  const points: [number, number][] = [[0, 0], [10, 0], [10, 10], [30, 10]];
  const path = splinePath(points, 1);
  for (const [i, [x, z]] of points.entries()) {
    const hit = path.find((q) => Math.abs(q[2] - i) < 1e-9)!;
    near(hit[0], x);
    near(hit[1], z);
  }
  assert.deepEqual(path[0], [0, 0, 0]);
  assert.equal(path.at(-1)![2], 3);
  for (let i = 1; i < path.length; i++) {
    assert.ok(path[i]![2] > path[i - 1]![2], "it only goes on");
    assert.ok(Math.hypot(path[i]![0] - path[i - 1]![0], path[i]![1] - path[i - 1]![1]) < 1.6);
  }
  // It rounds the corner: somewhere it leaves the straight lines between the points.
  assert.ok(path.some(([x, z]) => x > 10.2 && z > 0.5 && z < 9.5));
  assert.deepEqual(splinePath([[3, 4]], 1), [[3, 4, 0]]);
  // A very long one is walked in a bounded number of steps.
  assert.ok(splinePath([[0, 0], [1e7, 0]], 0.01).length <= 4002);
});

test("a brush laid along a curve: a bed between the points' heights, or an exact height all the way", () => {
  const f = flat(33, 0);
  for (let c = 0; c < 33; c++) for (let r = 0; r < 33; r++) f.heights[r * 33 + c] = c >= 16 ? 8 : 0; // a step in the ground
  const points: [number, number][] = [[8, 32], [56, 32]], brush: Brush = { size: 5, strength: 1, falloff: 0 };
  // The bed runs from the first point's height (0) to the last's (8), evenly.
  const box = alongSpline(f, "flatten", points, [0, 8], brush, 0)!;
  near(at(f, 4, 16), 0);
  near(at(f, 28, 16), 8);
  near(at(f, 16, 16), 4, 0.35);
  assert.ok(at(f, 12, 16) < at(f, 16, 16) && at(f, 16, 16) < at(f, 20, 16));
  assert.equal(at(f, 16, 2), 8, "away from the curve the ground is as it was");
  assert.ok(box.x <= 2 && box.x + box.w >= 30);
  const g = flat(33, 0);
  alongSpline(g, "level", points, [0, 0], brush, 6.5);
  near(at(g, 4, 16), 6.5);
  near(at(g, 28, 16), 6.5);
  assert.equal(at(g, 16, 2), 0);
});

test("measuring: the slope at a point, and between two points the distance, the rise and the way along the ground", () => {
  // A plane rising 1 unit a unit along x: 45 degrees.
  const plane = (x: number, z: number) => (x < 0 || z < 0 || x > 64 || z > 64 ? null : x);
  near(slopeAt(plane, 20, 20)!, 45);
  near(slopeAt(plane, 0, 20)!, 45, 1e-6); // at the edge, from the one side there is
  assert.equal(slopeAt(plane, -5, 0), null);
  near(slopeAt(() => 7, 3, 3)!, 0);
  const m = measured(plane, [10, 10], [40, 10])!;
  near(m.flat, 30);
  near(m.rise, 30);
  near(m.straight, Math.hypot(30, 30));
  near(m.surface, Math.hypot(30, 30), 1e-6);
  near(m.slope, 45);
  assert.deepEqual([m.low, m.high, m.from, m.to], [10, 40, [10, 10, 10], [40, 40, 10]]);
  // Over a hill the way along the ground is longer than the straight line; down is a slope below 0.
  const hill = (x: number) => 10 - Math.abs(x - 20);
  const over = measured((x) => hill(x), [10, 0], [30, 0])!;
  near(over.rise, 0);
  near(over.straight, 20);
  near(over.surface, 2 * Math.hypot(10, 10), 1e-6);
  assert.deepEqual([over.low, over.high], [0, 10]);
  assert.ok(measured(plane, [40, 10], [10, 10])!.slope < 0);
  assert.equal(measured(plane, [10, 10], [100, 10]), null, "a point off the ground is not measured");
  assert.equal(measuredWords(m), "30.0 over the map, 42.4 along the ground, 42.4 straight; up 30.0 (45.0°); the ground between is from 10.0 to 40.0 high");
  // On a real field the heights are its triangles': half way along a cell's edge is half way between its two samples.
  const f = flat(5, 0);
  f.heights[2 * 5 + 2] = 4;
  const real = measured((x, z) => heightAt(f, x, z), [2, 4], [4, 4])!;
  near(real.rise, 4);
  near(real.flat, 2);
});

test("after a stroke only the samples of its box are sent to the graphics card again, in the patches that hold them", () => {
  // A field of two patches across and along, each a mesh of (PATCH + 1) squared vertices.
  const side = PATCH * 2 + 1, terrain = { side, extent: PATCH * 2 * CELL, heights: new Float32Array(side * side), materials: new Uint8Array(side * side) };
  const ground = new THREE.Group();
  ground.name = "ground";
  const row = PATCH + 1;
  for (let i = 0; i < 4; i++) {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(row * row * 3), 3));
    g.setAttribute("normal", new THREE.BufferAttribute(new Float32Array(row * row * 3), 3));
    ground.add(new THREE.Mesh(g));
  }
  const group = new THREE.Group();
  group.add(ground);
  const map = { group, terrain } as unknown as ClientMap;
  const position = (i: number) => (ground.children[i] as THREE.Mesh).geometry.getAttribute("position") as THREE.BufferAttribute;
  // A box of 5 by 5 samples well inside the first patch, raised.
  for (let r = 100; r < 105; r++) for (let c = 100; c < 105; c++) terrain.heights[r * side + c] = 7;
  const wrote = redrawGround(map, { x: 100, z: 100, w: 5, h: 5 });
  // The box and one sample around it (the light of its neighbours changes too).
  assert.deepEqual(wrote, { patches: 1, samples: 49 });
  assert.equal(position(0).getY(102 * row + 102), 7);
  assert.deepEqual([position(0).version, position(1).version, position(2).version, position(3).version], [1, 0, 0, 0]);
  // One range, from the box's first vertex to its last: 6 rows and a bit of a mesh of 129.
  const ranges = position(0).updateRanges;
  assert.equal(ranges.length, 1);
  assert.deepEqual(ranges[0], { start: (99 * row + 99) * 3, count: ((105 - 99) * row + 7) * 3 });
  assert.ok(ranges[0]!.count < position(0).array.length / 20);
  // The patch's bounds hold the raised ground.
  const sphere = (ground.children[0] as THREE.Mesh).geometry.boundingSphere!;
  assert.ok(sphere.radius > 0);
  // A box across the seam of all four patches is written to all four, and the whole ground is sent whole.
  assert.equal(redrawGround(map, { x: PATCH - 1, z: PATCH - 1, w: 3, h: 3 }).patches, 4);
  // A patch out of view is sent only when it is seen, so its range still waits here; three.js sends only the ranges
  // that wait when there are any. "All of it" must drop them, or the patch would come into view with old ground.
  assert.equal(position(3).updateRanges.length, 1);
  assert.equal(redrawGround(map, null).patches, 4);
  assert.equal(position(3).updateRanges.length, 0);
  // And it stays "all of it" until it is sent: a dab meanwhile adds no range that would be all that goes.
  redrawGround(map, { x: PATCH + 20, z: PATCH + 20, w: 2, h: 2 });
  assert.equal(position(3).updateRanges.length, 0);
  // Once sent (three.js calls this after each sending), the next dab is a range again.
  position(3).onUploadCallback();
  redrawGround(map, { x: PATCH + 20, z: PATCH + 20, w: 2, h: 2 });
  assert.equal(position(3).updateRanges.length, 1);
});

test("the wiring: the panel offers every brush, shape and number, and the hook dabs, lays curves and measures with them", () => {
  const panel = read("src/features/servermap/terrain/TerrainPanel.tsx"), hook = read("src/features/servermap/terrain/useTerrain.ts");
  // A button that lies over the picture keeps its press and its click while a tool is on (Load again, From above).
  assert.match(hook, /if \(e\.button !== 0 \|\| onControl\(e\)\) return;/);
  assert.match(hook, /const swallow = \(e: MouseEvent\) => e\.button === 0 && !onControl\(e\) && stop\(e\);/);
  for (const tool of ["raise", "lower", "smooth", "flatten", "level", "plateau", "terrace", "noise", "erode", "ramp", "slope", "spline", "measure", "paint", "road", "scatter"]) assert.ok(panel.includes(`["${tool}", "`), tool);
  for (const label of ['label="Falloff"', 'label="Length"', 'label="Turned"', 'aria-label="Brush shape"', 'label="Height"', 'label="Step"', 'label="Feature"', 'label="Seed"', 'label="Holds"', 'label="Angle"', 'aria-label="The mask\'s picture"']) assert.ok(panel.includes(label), label);
  assert.match(panel, /measuredWords\(t\.measure\)/);
  assert.match(panel, /Under the pointer: x \{n1\(t\.spot\.x\)\}, z \{n1\(t\.spot\.z\)\}, height \{t\.spot\.y\.toFixed\(2\)\}/);
  // A drag dabs the brush chosen with the shape, the falloff and the numbers of the panel; the stroke is one edit.
  assert.match(hook, /sculptDab\(field, c\.tool, hit\.x, hit\.z, brush, level, moreOf\(c\.s\)\)/);
  assert.match(hook, /falloff: c\.falloff, shape: \{ kind: c\.shape, aspect: c\.aspect, turn: c\.turn, mask: m\?\.mask \?\? null \}/);
  assert.match(hook, /tilt\(field, x, z, brush, st\.anchor, dir, rise\)/);
  assert.match(hook, /const box = alongSpline\(t, s\.along, drawing, heights, brushOf\(s, mask\), level, moreOf\(s\)\);/);
  assert.match(hook, /commit\(box && strokeOp\(t, before, box, s\.follow\), "The curve was not kept: "\)/);
  // Ctrl and a click takes the height or the slot under the pointer; a measure writes nothing.
  assert.match(hook, /if \(c\.tool !== "paint"\) return c\.set\(\{ height: Math\.round\(hit\.y \* 100\) \/ 100 \}\);/);
  assert.match(hook, /if \(c\.tool === "measure"\) return setSpan\(/);
  // The brush drawn on the ground is its own shape, with the line where its falloff begins.
  assert.match(hook, /outlinePoints\(floor, hover\.x, hover\.z, outline\(s\.size, shape\)\)/);
  assert.match(hook, /outline\(s\.size, shape, 1 - s\.falloff\)/);
});

test("a ground taken again is drawn again only where it differs from what is shown, and not at all when it does not", () => {
  const side = 65, terrain = { side, heights: new Float32Array(side * side), materials: new Uint8Array(side * side) };
  const drew: unknown[] = [];
  let regrids = 0;
  const view = { terrain, floor: () => 0, redraw: (box: unknown) => void drew.push(box), cover: { regrid: () => void regrids++ } } as unknown as GroundView;
  const edited = () => ({ side, extent: 64, heights: terrain.heights.slice(), materials: terrain.materials.slice() }) as never as Parameters<typeof takeGround>[1];
  // The same ground: nothing is written, nothing drawn.
  assert.equal(changedBox(terrain, edited()), null);
  assert.equal(takeGround(view, edited()), true);
  assert.deepEqual([drew.length, regrids], [0, 0]);
  // Heights changed at two samples: the box around both, and the slots are left alone.
  const high = edited();
  high.heights[10 * side + 20] = 3;
  high.heights[14 * side + 7] = -2;
  assert.deepEqual(changedBox(terrain, high), { x: 7, z: 10, w: 14, h: 5, slots: false });
  assert.equal(takeGround(view, high), true);
  assert.deepEqual(drew, [{ x: 7, z: 10, w: 14, h: 5, slots: false }]);
  assert.equal(regrids, 0);
  assert.equal(terrain.heights[10 * side + 20], 3);
  // A slot changed too, in the last sample of the field: the box reaches it and the slots are worked out again.
  const painted = edited();
  painted.materials[side * side - 1] = 4;
  painted.heights[0] = 1;
  assert.deepEqual(changedBox(terrain, painted), { x: 0, z: 0, w: side, h: side, slots: true });
  assert.equal(takeGround(view, painted), true);
  assert.equal(regrids, 1);
  assert.equal(terrain.materials[side * side - 1], 4);
  // Taken back (an Undo): the same box again.
  assert.equal(takeGround(view, high), true);
  assert.deepEqual(drew[2], { x: 0, z: 0, w: side, h: side, slots: true });
  assert.deepEqual([terrain.heights[0], terrain.materials[side * side - 1]], [0, 0]);
  // Another field is refused and changes nothing.
  assert.equal(takeGround(view, { side: 33, extent: 32, heights: new Float32Array(33 * 33), materials: new Uint8Array(33 * 33) } as never), false);
  assert.equal(drew.length, 3);
});
