// A server map's proof tools: the heat maps and the load overlay are worked out here; the panels reach React, three.js
// and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { areaHeat, heatPixels, ramp, UNKNOWN_RGBA } from "../../src/features/servermap/proof/heat.ts";
import { clientPoints, loadOf, loadPixels } from "../../src/features/servermap/proof/load.ts";
import type { RowValues } from "../../src/features/servermap/walls/wallsApi.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const values: RowValues = {
  monsters: {
    "1": { level: 10, hp: 100, exp: 50, chase: 10, respawnMs: 60_000, drops: [[1, 100], [2, 50]] },
    "2": { level: 20, hp: 200, exp: 200, chase: 10, respawnMs: 0, drops: [] },
    "3": { level: 30, hp: null, exp: null, chase: null, respawnMs: null, drops: [] },
  },
  portals: [],
  from: [],
};
const box = (x0: number, z0: number, x1: number, z1: number) => ({ x0, z0, x1, z1 });

test("an area's heat comes from the map and the tables, and is unknown where a table gives no value", () => {
  const area = { box: box(0, 0, 10, 10), monsters: [[3, 1], [1, 2]] as [number, number][] };
  assert.equal(areaHeat("density", area, null), 4); // 4 monsters in 100 square steps
  assert.equal(areaHeat("level", area, values), 12.5);
  // Monster 1 comes back 60 times an hour; monster 2 never.
  assert.equal(areaHeat("exp", area, values), 3 * 60 * 50);
  assert.equal(areaHeat("drops", area, values), 3 * 60 * 2);
  assert.equal(areaHeat("level", area, null), null);
  assert.equal(areaHeat("exp", { box: box(0, 0, 1, 1), monsters: [[1, 3]] }, values), null);
  assert.equal(areaHeat("density", { box: { x0: null, z0: 0, x1: 1, z1: 1 }, monsters: [[1, 1]] }, values), null);
  // The band keeps only the monsters near the player's level.
  assert.equal(areaHeat("exp", area, values, { level: 20, within: 2 }), 0);
  assert.equal(areaHeat("exp", area, values, { level: 11, within: 1 }), 3 * 60 * 50);
});

test("the heat sheet adds overlapping areas, keeps the highest level, and greys unknown ones", () => {
  const areas = [
    { box: box(0, 0, 4, 4), monsters: [[1, 1]] as [number, number][] },
    { box: box(2, 0, 6, 4), monsters: [[1, 2]] as [number, number][] },
    { box: box(6, 6, 8, 8), monsters: [[1, 4]] as [number, number][] }, // no table gives monster 4
  ];
  const density = heatPixels("density", 8, areas, values);
  assert.equal(density.cells, 8);
  assert.equal(density.pixels[3 * 4 + 3], 150, "where the first two overlap");
  assert.equal(density.high, 25, "the small third area is the densest");
  assert.equal(heatPixels("density", 8, areas.slice(0, 2), values).high, (1 / 16) * 100 * 2, "overlapping areas add up");
  const level = heatPixels("level", 8, areas, values);
  assert.equal(level.high, 20);
  assert.equal(level.unknown, 1);
  assert.deepEqual([...level.pixels.slice((7 * 8 + 7) * 4, (7 * 8 + 8) * 4)], [...UNKNOWN_RGBA]);
  assert.equal(level.pixels[(0 * 8 + 7) * 4 + 3], 0, "no area: clear");
  assert.deepEqual(ramp(0), [40, 90, 255]);
  assert.deepEqual(ramp(1), [240, 50, 40]);
  assert.deepEqual(ramp(Number.NaN), [40, 90, 255]);
});

test("the load overlay marks the busiest 5% of the cells that hold any", () => {
  const points = Array.from({ length: 40 }, (_, i) => ({ x: (i % 20) * 32 + 1, z: 1 }));
  points.push(...Array.from({ length: 9 }, () => ({ x: 5, z: 5 })), { x: -1, z: 0 }, { x: Number.NaN, z: 0 });
  const load = loadOf(640, points);
  assert.equal(load.cells, 20);
  assert.equal(load.counts[0], 11);
  assert.equal(load.limit, 11, "one cell of 20 is the busiest 5%");
  assert.deepEqual(load.busiest.map((b) => b.count), [11]);
  const pixels = loadPixels(load);
  assert.deepEqual([...pixels.slice(0, 4)], [235, 40, 40, 190]);
  assert.equal(pixels[20 * 4 + 3], 0, "an empty cell is clear");
  // An area's monsters spread over its box.
  const spread = loadOf(64, [], [{ box: box(0, 0, 64, 32), monsters: [[8, 1]] }]);
  assert.deepEqual([...spread.counts], [4, 4, 0, 0]);
  assert.equal(loadOf(64, []).limit, Infinity);
});

test("the client's models and effects are counted where they stand", () => {
  const at = (x: number, z: number) => ({ position: { x, y: 0, z }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } });
  const doc = { placements: [{ names: [], rows: [{ index: 0, placement: at(1, 2) }] }], objects: [{ model: "", placement: at(3, 4) }], maniRows: [{ building: 0, animation: 0, placement: at(5, 6) }], effects: [{ ...at(7, 8), sequence: 0 }] } as unknown as WorldDoc;
  assert.deepEqual(clientPoints(doc, "models"), [{ x: 1, z: 2 }, { x: 3, z: 4 }, { x: 5, z: 6 }]);
  assert.deepEqual(clientPoints(doc, "effects"), [{ x: 7, z: 8 }]);
  assert.deepEqual(clientPoints(null, "models"), []);
});

test("the proof tools are on the map tab, lazy, and the Maps page shows the walked mark", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /const ProofTools = lazy\(\(\) => import\("\.\/proof\/ProofTools"\)\)/);
  assert.match(page, /<ProofTools tool=\{key\("proof"\)\} map=\{worldMap\}/);
  const tools = read("src/features/servermap/proof/ProofTools.tsx");
  for (const panel of ["HeatPanel", "LoadPanel", "DiffPanel", "SpotsPanel"]) assert.match(tools, new RegExp(`const ${panel} = lazy\\(`));
  assert.match(tools, /I walked it/);
  assert.match(read("src/features/servermap/useWorldRecord.ts"), /dispatchEvent\(new Event\(RECORDED\)\)/);
  const maps = read("src/features/legacy/LegacyMaps.tsx");
  assert.match(maps, /proofApi\.walkedList\(archiveId\)/);
  assert.match(maps, /Not walked/);
  for (const command of ["world_diff", "world_spots", "world_spot_add", "world_spot_remove", "world_walked", "world_walked_now", "world_walked_list"])
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`world_proof::${command},`));
});
