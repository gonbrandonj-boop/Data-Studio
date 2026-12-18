// The terrain tools of a server map's 3D view: the brushes shape and paint a field's own arrays and end as one edit of
// a box; a rule fills its painted area the same way for the same seed and keeps the places made by hand; the latest
// edit of each line and rule is the one laid. The hook reaches React, three.js and Tauri, so its wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dab, KEEP, paintDab, paintOp, ramp, STEP, strokeOp, type Field } from "../../src/features/servermap/terrain/brush.ts";
import { inArea, scatter } from "../../src/features/servermap/terrain/scatter.ts";
import { groundWords, isGround, latestLayers, type GroundOp } from "../../src/lib/legacy/groundApi.ts";
import { opWords, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
/** A flat field of 9 by 9 samples (16 units wide) at height 0, slot 0 everywhere. */
const flat = (): Field => ({ side: 9, heights: new Float32Array(81), materials: new Uint8Array(81) });

test("a raise is highest in the brush's middle and nothing moves outside it", () => {
  const f = flat();
  const box = dab(f, "raise", 8, 8, { size: 4, strength: 1 })!;
  assert.deepEqual(box, { x: 2, z: 2, w: 5, h: 5 });
  assert.ok(f.heights[4 * 9 + 4]! > f.heights[4 * 9 + 5]!);
  assert.equal(f.heights[0], 0);
  assert.equal(f.heights[4 * 9 + 2], 0, "the edge of the brush takes nothing");
});

test("flatten brings the ground to the height of the first click, smooth evens a spike", () => {
  const f = flat();
  f.heights[4 * 9 + 4] = 10;
  dab(f, "flatten", 8, 8, { size: 3, strength: 1 }, 2);
  assert.equal(f.heights[4 * 9 + 4], 2);
  const g = flat();
  g.heights[40] = 9;
  dab(g, "smooth", 8, 8, { size: 3, strength: 1 });
  assert.equal(g.heights[40], 1);
});

test("a ramp runs from the first point's height to the second's", () => {
  const f = flat();
  ramp(f, [0, 0, 8], [16, 8, 8], { size: 4, strength: 1 });
  assert.equal(f.heights[4 * 9], 0);
  assert.equal(f.heights[4 * 9 + 4], 4);
  assert.equal(f.heights[4 * 9 + 8], 8);
});

test("a stroke ends as one edit of its box, in stored steps; none when nothing moved", () => {
  const f = flat(), before = f.heights.slice();
  const box = dab(f, "raise", 8, 8, { size: 4, strength: 1 })!;
  const op = strokeOp(f, before, box, true)!;
  assert.equal(op.op, "ground");
  if (op.op !== "ground") return;
  assert.equal(op.rise.length, box.w * box.h);
  assert.equal(op.rise[2 * 5 + 2], Math.round(f.heights[40]! / STEP));
  assert.equal(strokeOp(flat(), flat().heights, box, true), null);
});

test("paint keeps 255 where a slot stayed", () => {
  const f = flat(), before = f.materials.slice();
  const box = paintDab(f, 0, 0, 2.5, 3)!;
  const op = paintOp(f, before, box)!;
  assert.ok(op.op === "paint" && op.slots[0] === 3 && op.slots.includes(KEEP));
  assert.equal(paintOp(f, f.materials.slice(), box), null);
});

test("a rule fills only its area, the same for the same seed, and keeps the places made by hand", () => {
  const area = new Uint8Array(81);
  for (let r = 0; r < 5; r++) for (let c = 0; c < 5; c++) area[r * 9 + c] = 1;
  const rule = { area, side: 9, density: 1600, spacing: 1, seed: 7 };
  const hand = { x: 3, z: 3, lift: 0, turn: 1, hand: true };
  const a = scatter(rule, [hand]), b = scatter(rule, [hand]);
  assert.deepEqual(a, b);
  assert.deepEqual(a[0], hand);
  assert.ok(a.length > 4);
  assert.ok(a.every((s) => inArea(rule, s.x, s.z)));
  assert.ok(a.slice(1).every((s) => !s.hand));
  assert.notDeepEqual(scatter({ ...rule, seed: 8 }, [hand]).slice(1), a.slice(1));
  assert.equal(scatter({ ...rule, area: new Uint8Array(81) }, [hand]).length, 1);
});

test("the latest edit of each line and rule is laid, in the order each was first made", () => {
  const line = (name: string, x: number): GroundOp => ({ op: "line", line: name, points: [[x, 0], [x, 4]], width: 4, depth: 0, slot: null, follow: true });
  const ops: MapOp[] = [line("a", 1), line("b", 2), { op: "set", list: "place0", row: 0, column: "x", value: "1" }, line("a", 3), line("b", 0)];
  const { lines } = latestLayers(ops);
  assert.deepEqual(lines.map((l) => [l.line, l.points[0]![0]]), [["a", 3], ["b", 0]]);
  assert.ok(isGround(ops[0]!) && !isGround(ops[2]!));
  assert.equal(opWords(ops[3]!), groundWords(line("a", 3)));
  assert.match(opWords({ op: "scatter", rule: "r", list: "place2", name: "oak.smod", places: [] }), /Rule r: 0 of oak.smod/);
});

test("the map tab's 3D page offers the terrain tools and the edits reach Rust as map edits", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /import\("\.\/terrain\/TerrainPanel"\)/);
  assert.match(page, /<TerrainPanel/);
  const api = read("src/lib/legacy/groundApi.ts");
  assert.match(api, /"legacy_map_ground_edit"/);
  const rust = read("src-tauri/src/lib.rs");
  assert.match(rust, /legacy::map_edit::ground::legacy_map_ground_edit/);
  const panel = read("src/features/servermap/terrain/TerrainPanel.tsx");
  assert.match(panel, /lightmaps and the map's minimap/);
});
