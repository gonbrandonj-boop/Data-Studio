// The views of section 18: the ground's slope, what the placed models cost to draw, and their collision meshes. The
// arithmetic is worked out here; the panels reach React and three.js, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { slopeFacts, slopePixels, slopesOf } from "../../src/features/servermap/proof/slope.ts";
import { costOf, loadPixels } from "../../src/features/servermap/proof/load.ts";
import { byFile, collides, collisionFacts, merged } from "../../src/features/servermap/proof/collision.ts";
import { Places } from "../../src/features/servermap/livePlaces.ts";
import { shapeOf } from "../../src/features/servermap/modelPick.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the slope of a field: level ground is clear, a ramp reads its angle, and what is off the ground is left out", () => {
  // 32 wide: level at 0 for x < 16, then rising one for one (45 degrees); nothing past z = 24.
  const floor = (x: number, z: number) => (x < 0 || z < 0 || x > 32 || z > 24 ? null : Math.max(0, x - 16));
  const s = slopesOf(32, floor);
  assert.equal(s.cells, 16);
  assert.equal(s.step, 2);
  const at = (c: number, r: number) => s.degrees[r * s.cells + c]!;
  assert.equal(at(2, 2), 0);
  assert.ok(Math.abs(at(12, 2) - 45) < 1e-3, String(at(12, 2)));
  assert.equal(at(2, 14), -1, "off the ground");
  const pixels = slopePixels(s, 40), px = (c: number, r: number) => [...pixels.slice((r * 16 + c) * 4, (r * 16 + c) * 4 + 4)];
  assert.deepEqual(px(2, 2), [0, 0, 0, 0]);
  assert.deepEqual(px(12, 2), [235, 40, 40, 200]);
  assert.deepEqual(px(2, 14), [0, 0, 0, 0]);
  // Marked from 60: 45 degrees is between half and all of it, so coloured but not red.
  const soft = slopePixels(s, 60).slice((2 * 16 + 12) * 4, (2 * 16 + 12) * 4 + 4);
  assert.equal(soft[0], 250);
  assert.equal(soft[3], 130);
  const facts = slopeFacts(s, 40, 3, 4);
  assert.equal(facts.ground, 16 * 12);
  assert.ok(facts.steep >= 7 * 12 && facts.steep <= 8 * 12, String(facts.steep));
  assert.ok(Math.abs(facts.most - 45) < 1e-3);
  assert.equal(facts.steepest.length, 3);
  // The places listed stand apart, and each is on the ramp.
  for (const [i, a] of facts.steepest.entries()) {
    assert.ok(a.x > 16 && a.degrees > 44);
    for (const b of facts.steepest.slice(i + 1)) assert.ok(Math.max(Math.abs(a.x - b.x), Math.abs(a.z - b.z)) >= 4 * s.step);
  }
  assert.equal(slopeFacts(s, 80).steep, 0);
});

test("a large field's slope texel shows the steepest ground in it", () => {
  // One sample-wide step of 10 at x = 100: a texel four samples wide still reads it.
  const floor = (x: number, z: number) => (x < 0 || z < 0 || x > 4096 || z > 4096 ? null : x >= 100 ? 10 : 0);
  const s = slopesOf(4096, floor);
  assert.equal(s.cells, 512);
  assert.equal(s.step, 8);
  assert.ok(s.degrees[Math.floor(100 / 8)]! > 60, String(s.degrees[Math.floor(100 / 8)]));
  assert.equal(s.degrees[0], 0);
});

test("the drawing cost adds the triangles of the rows of a cell, and says its rows and its different files", () => {
  const rows = [
    { x: 10, z: 10, file: "a.smod", triangles: 100 },
    { x: 12, z: 11, file: "a.smod", triangles: 100 },
    { x: 20, z: 5, file: "b.smod", triangles: 1000 },
    { x: 40, z: 10, file: "c.smod", triangles: 30 },
    { x: 500, z: 10, file: "c.smod", triangles: 30 }, // off a map 64 wide: not counted
    { x: Number.NaN, z: 10, file: "c.smod", triangles: 30 },
  ];
  const cost = costOf(64, rows);
  assert.equal(cost.cells, 2);
  assert.deepEqual([...cost.counts], [1200, 30, 0, 0]);
  assert.equal(cost.triangles, 1230);
  assert.equal(cost.rows, 4);
  assert.equal(cost.files, 3);
  assert.deepEqual(cost.busiest, [{ x: 16, z: 16, count: 1200, rows: 3, files: 2 }]);
  assert.deepEqual([...loadPixels(cost).slice(0, 4)], [235, 40, 40, 190]);
  assert.equal(costOf(64, []).limit, Infinity);
});

test("the rows the picture draws say their file, their triangles and their matrix", () => {
  const places = new Places(), row = (x: number) => ({ index: 0, placement: { position: { x, y: 0, z: 5 }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } } });
  const empty = { names: [], rows: [] };
  places.sync({ placements: [{ names: ["house.smod"], rows: [row(10), row(30)] }, empty, empty, empty, empty, empty, empty], objects: [] } as never);
  assert.deepEqual(places.drawnRows(), [], "nothing is counted before its file is read");
  const file = places.placeOf("pl:0", 0)!.file;
  places.setShape(file, shapeOf([{ positions: [0, 0, 0, 2, 0, 0, 0, 2, 0, 2, 2, 0], indices: [0, 1, 2, 1, 3, 2] }]));
  const rows = places.drawnRows();
  assert.equal(rows.length, 2);
  assert.deepEqual(rows.map((r) => [r.layer, r.row, r.file, r.triangles]), [["pl:0", 0, file, 2], ["pl:0", 1, file, 2]]);
  assert.equal(rows[0]!.matrix.length, 16);
  assert.deepEqual(rows[0]!.matrix.slice(12, 15), [10, 0, -5]);
  assert.ok(Math.abs(rows[1]!.x - rows[0]!.x - 20) < 1e-6);
});

test("the collision view takes the static models of the lists that collide, and one mesh a file in the picture's space", () => {
  assert.equal(collides({ layer: "pl:0", file: "Entity\\Building\\a.SMOD" }), true);
  assert.equal(collides({ layer: "pl:2", file: "t.smod" }), true);
  assert.equal(collides({ layer: "pl:3", file: "g.smod" }), false, "grass never collides");
  assert.equal(collides({ layer: "objects", file: "ladder.smod" }), false, "the objects are never collided");
  assert.equal(collides({ layer: "pl:4", file: "flag.vani" }), false, "a .VANI's collision mesh is read by nothing");
  assert.equal(collides({ layer: "pl:6", file: "d.dg" }), false);
  const rows = [{ file: "a" }, { file: "b" }, { file: "a" }];
  assert.deepEqual([...byFile(rows)].map(([f, r]) => [f, r.length]), [["a", 2], ["b", 1]]);
  const one = { positions: [0, 0, 1, 1, 0, 2, 0, 1, 3], indices: [0, 1, 2] };
  const m = merged([one, { positions: [5, 5, 5, 6, 5, 5, 5, 6, 5, 9, 9, Number.NaN], indices: [0, 1, 2, 0, 1, 3, 0, 1, 7] }])!;
  assert.deepEqual([...m.positions.slice(0, 9)], [0, 0, -1, 1, 0, -2, 0, 1, -3], "z is mirrored");
  assert.deepEqual([...m.indices], [0, 1, 2, 3, 4, 5], "the second mesh's indices follow the first's positions; triangles that name no position are left out");
  assert.equal(merged([{ positions: [0, 0, 0], indices: [0, 0, 5] }]), null);
  assert.equal(merged([]), null);
  const files = new Map<string, unknown[]>([["a", [1, 2, 3]], ["none", [1, 2]], ["bad", [1]], ["later", [1]]]);
  const facts = collisionFacts(files, new Map([["a", { meshes: [one], problem: null }], ["none", { meshes: [], problem: null }], ["bad", { meshes: [], problem: "it does not read" }]]));
  assert.deepEqual(facts, { rows: 3, files: 1, triangles: 3, none: [{ file: "none", rows: 2 }], unread: [{ file: "bad", why: "it does not read" }], waiting: 1 });
});

test("the views are wired: the menus open them, the window draws them, and the command is registered", () => {
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/proof/ProofTools.tsx");
  assert.match(page, /win\("Slope of the ground", "proof", "slope"\)/);
  assert.match(page, /win\("Collision of the placed models", "proof", "collision"\)/);
  assert.match(page, /placed=\{map\?\.drawnRows \?\? null\}/);
  assert.match(tools, /open === "slope" \? SlopePanel : open === "collision" \? CollisionPanel/);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_models::legacy_model_collision,/);
  assert.match(read("src/lib/legacy/modelsApi.ts"), /invoke<FileCollision\[\]>\("legacy_model_collision", \{ archiveId, entries \}\)/);
  // The cost says what it is not: a frame time.
  assert.match(read("src/features/servermap/proof/LoadPanel.tsx"), /not a frame time measured/);
  // The slope's angle is the user's, and the panel says so.
  assert.match(read("src/features/servermap/proof/SlopePanel.tsx"), /does not know the steepest ground the game lets a character walk/);
});
