// A server map's walls on its 3D page: the brush's cells, a stroke and its undo, the overlay's colours, and the row
// values' words. The panel reaches React, three.js and Tauri, so its wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { applied, brush, brushLine, cellAt, isWall, overlayPixels, respawnWords, strokeOf, undoOf, wallColour } from "../../src/features/servermap/walls/cells.ts";
import { areaWords, chaseOf, hoverWords, levelSpan, portalWords } from "../../src/features/servermap/walls/values.ts";
import type { RowValues } from "../../src/features/servermap/walls/wallsApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a cell is the server's: bit x + z * size, cut toward zero, nothing off the map", () => {
  const bits = new Uint8Array(8);
  bits[1] = 0b10; // cell 9 = (1, 1) on an 8-wide map
  assert.equal(isWall(bits, 8, 1, 1), true);
  assert.equal(isWall(bits, 8, 1, 0), false);
  assert.equal(isWall(bits, 8, -1, 0), false);
  assert.deepEqual(cellAt(8, 1.9, 7.2), [1, 7]);
  assert.equal(cellAt(8, 8, 0), null);
  assert.equal(cellAt(8, NaN, 0), null);
});

test("the brush is round, stays on the map, and a quick drag leaves no gap", () => {
  assert.deepEqual(brush(8, [0, 0], 0), [0]);
  assert.deepEqual(brush(8, [0, 0], 1).sort((a, b) => a - b), [0, 1, 8, 9]);
  const line = new Set(brushLine(16, [0, 0], [10, 0], 0));
  for (let x = 0; x <= 10; x++) assert.ok(line.has(x), `cell ${x} is painted`);
});

test("a stroke keeps only the cells it changes, and its undo puts them back", () => {
  const bits = new Uint8Array(8);
  bits[0] = 0b1;
  const stroke = strokeOf(bits, [0, 1, 1, 2], true);
  assert.deepEqual(stroke, { cells: [1, 2], wall: true, was: [false, false] });
  assert.equal(strokeOf(bits, [0], true), null);
  const after = applied(bits, stroke!.cells, true);
  assert.equal(after[0], 0b111);
  assert.equal(bits[0], 0b1, "the bitmap given is not changed");
  const back = undoOf(stroke!);
  assert.deepEqual(back, { wall: [], open: [1, 2] });
  assert.equal(applied(after, back.open, false)[0], 0b1);
  // A clearing stroke over a wall gives the wall back on undo.
  assert.deepEqual(undoOf(strokeOf(after, [0, 5], false)!), { wall: [0], open: [] });
});

test("the overlay tells both walls, monsters' only and players' only apart", () => {
  assert.notDeepEqual(wallColour(true, true), wallColour(true, false));
  assert.notDeepEqual(wallColour(true, false), wallColour(false, true));
  assert.equal(wallColour(false, false)[3], 0);
  assert.deepEqual(wallColour(true, null), wallColour(true, true), "without players' walls a wall is everyone's");
  const monsters = new Uint8Array([0b01]), players = new Uint8Array([0b10]);
  const pixels = overlayPixels(2, monsters, players);
  assert.deepEqual([...pixels.slice(0, 4)], [...wallColour(true, false)]);
  assert.deepEqual([...pixels.slice(4, 8)], [...wallColour(false, true)]);
  assert.equal(pixels[11], 0);
});

const values: RowValues = {
  monsters: {
    "7": { level: 20, hp: 900, exp: 30, chase: 12, respawnMs: 60_000, drops: [[101, 5000]] },
    "8": { level: 24, hp: null, exp: null, chase: null, respawnMs: null, drops: [] },
  },
  portals: [{ minLevel: 1, maxLevel: 70, storedMax: 60, map: 3, to: [10.7, 0, 20.2], faction: 1002 }],
  from: [],
};

test("an area's values come from the tables: levels, exp, respawn, chase and drops", () => {
  const monsters = [[3, 7], [1, 8]] as const;
  assert.equal(levelSpan(values, monsters), "20-24");
  assert.equal(levelSpan(values, [[1, 9]]), null);
  assert.equal(chaseOf(values, monsters), 12);
  assert.equal(chaseOf(values, [[1, 8]]), null);
  assert.equal(
    areaWords(values, monsters),
    "monster 7 x3, level 20, 30 exp, back in 1 min, chases 12 steps; monster 8 x1, level 24; drops: grade 101 at 5000",
  );
  assert.equal(respawnWords(5000), "5 s");
  assert.equal(respawnWords(604_800_000), "7 days");
  assert.equal(respawnWords(0), "never by itself");
});

test("a portal says its levels as the server reads them and where it leads", () => {
  assert.equal(portalWords(values.portals[0]!), "levels 1-70 (stored 60), country 2, to map 3 at 10, 20");
  assert.equal(hoverWords(values, [], "portals", 0), " (levels 1-70 (stored 60), country 2, to map 3 at 10, 20)");
  assert.equal(hoverWords(null, [], "portals", 0), "");
  assert.equal(hoverWords(values, [{ monsters: [[1, 8]] }], "monster_areas", 0), " (monster 8 x1, level 24)");
});

test("the walls panel is on the map page, and a stroke goes to the table as one call", () => {
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/walls/WallsTools.tsx");
  assert.match(page, /<WallsTools /);
  assert.match(page, /hoverWords\(rows\.values/);
  assert.match(tools, /wallsApi\.paint\(tableId, cells\.wall, cells\.open\)/);
  assert.match(tools, /setTableState\(tableId, state\)/);
  const api = read("src/features/servermap/walls/wallsApi.ts");
  for (const command of ["server_map_paint", "server_map_player_walls", "server_map_reach", "server_map_pockets", "server_map_values"]) {
    assert.match(api, new RegExp(`"${command}"`));
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`maps_cmd::${command},`));
  }
});
