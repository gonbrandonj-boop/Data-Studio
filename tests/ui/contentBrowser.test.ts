// The Content Browser's own rules (servermap/library/browse.ts) and the assets placed last (workspace/recents.ts):
// the folders an item is in and the walk through them, the rows of the open map that name an item, a kind's figures,
// the view a panel is left in, and the newest-first list read from a store that may hold anything. The rules are run;
// the panel reaches Tauri and WebGL, so its wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { crumbs, folderOf, foldersBelow, inFolder, leafOf, rowsHere, rowsNaming, statsOf, TOP_MOST, viewKept, viewOf } from "../../src/features/servermap/library/browse.ts";
import { KINDS, type Item, type Kind } from "../../src/features/servermap/library/library.ts";
import { MOST_RECENT, parseRecent, RECENT_KEY, recentOf, usedFirst } from "../../src/features/workspace/recents.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const kind = (id: string): Kind => KINDS.find((k) => k.id === id)!;
const place = { position: v(1, 2, 3), forward: v(0, 0, 1), up: v(0, 1, 0) };
const item = (name: string, maps: number | null = null): Item => ({ name, label: name, entry: 1, here: false, maps });

function doc(): WorldDoc {
  const d = readMapValue("world", {}) as WorldDoc;
  return {
    ...d,
    placements: [
      { names: ["house.smod", "Town\\Tower.smod"], rows: [{ index: 0, placement: place }, { index: 1, placement: place }, { index: 0, placement: place }, { index: 9, placement: place }] },
      ...Array.from({ length: 6 }, () => ({ names: [], rows: [] })),
    ],
    objects: [{ model: "Ladder.smod", placement: place }],
    effects: [{ ...place, sequence: 3 }, { ...place, sequence: 3 }],
    musicAssets: ["field.wav"],
    musicZones: [{ minimum: v(0, 0, 0), maximum: v(10, 10, 10), angle: 0.5, asset: 0, originalValue: 7 }],
    soundAssets: ["bird.wav"],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }, { asset: 4, center: v(6, 0, 6), radius: 3 }],
  };
}

test("an item's folder and its own name, with either slash", () => {
  assert.equal(folderOf("house.smod"), "");
  assert.equal(folderOf("Town\\East\\house.smod"), "Town\\East");
  assert.equal(folderOf("Town/East/house.smod"), "Town\\East");
  assert.equal(leafOf("Town\\East\\house.smod"), "house.smod");
  assert.equal(leafOf("house.smod"), "house.smod");
});

test("the folders below one hold what is in them and below them, and the case of letters is not told apart", () => {
  const items = ["a.smod", "Town\\b.smod", "town\\East\\c.smod", "Town\\East\\d.smod", "Fort\\e.smod"].map((n) => item(n));
  assert.deepEqual(foldersBelow(items, ""), [{ path: "Fort", name: "Fort", count: 1 }, { path: "Town", name: "Town", count: 3 }]);
  assert.deepEqual(foldersBelow(items, "TOWN"), [{ path: "town\\East", name: "East", count: 2 }]);
  assert.deepEqual(foldersBelow(items, "Town\\East"), []);
  // A folder's own items; with the ones below; and every folder at once.
  assert.deepEqual(inFolder(items, "").map((i) => i.name), ["a.smod"]);
  assert.deepEqual(inFolder(items, "town").map((i) => i.name), ["Town\\b.smod"]);
  assert.deepEqual(inFolder(items, "Town", true).map((i) => i.name), ["Town\\b.smod", "town\\East\\c.smod", "Town\\East\\d.smod"]);
  assert.equal(inFolder(items, null).length, 5);
  // "Townhall" is not below "Town".
  assert.deepEqual(inFolder([item("Townhall\\x.smod")], "Town", true), []);
});

test("the way to a folder names each folder on it, the top first", () => {
  assert.deepEqual(crumbs("Entity\\Building", ""), [{ path: "", name: "Entity\\Building" }]);
  assert.deepEqual(crumbs("Entity\\Building", "Town\\East"), [{ path: "", name: "Entity\\Building" }, { path: "Town", name: "Town" }, { path: "Town\\East", name: "East" }]);
});

test("the rows of the map that name an item are counted and found by the name, never by a number of another map", () => {
  const d = doc();
  // A row whose number is outside the names names nothing.
  assert.deepEqual([...rowsHere(d, kind("buildings"))], [["house.smod", 2], ["town\\tower.smod", 1]]);
  assert.deepEqual(rowsNaming(d, kind("buildings"), "HOUSE.SMOD"), [{ layer: kind("buildings").layer, row: 0 }, { layer: kind("buildings").layer, row: 2 }]);
  assert.deepEqual(rowsNaming(d, kind("buildings"), "none.smod"), []);
  assert.deepEqual([...rowsHere(d, kind("objects"))], [["ladder.smod", 1]]);
  assert.deepEqual(rowsNaming(d, kind("objects"), "ladder.smod"), [{ layer: "objects", row: 0 }]);
  assert.deepEqual([...rowsHere(d, kind("effects"))], [["3", 2]]);
  assert.deepEqual(rowsNaming(d, kind("effects"), "3").map((r) => r.row), [0, 1]);
  assert.deepEqual([...rowsHere(d, kind("music"))], [["field.wav", 1]]);
  // The second sound names an asset the map does not have.
  assert.deepEqual([...rowsHere(d, kind("sounds"))], [["bird.wav", 1]]);
  assert.deepEqual(rowsNaming(d, kind("sounds"), "bird.wav"), [{ layer: "sounds", row: 0 }]);
});

test("a kind's figures: what the client has, what this map uses, what no map uses, and rows that name what is not there", () => {
  const items = [item("house.smod", 4), item("Town\\Tower.smod", 1), item("barn.smod", 0), item("shed.smod", 0)];
  const s = statsOf(items, new Map([["house.smod", 2], ["town\\tower.smod", 1], ["gone.smod", 5]]));
  assert.deepEqual(s, { files: 4, here: 2, rows: 3, unused: 2, strays: 5, top: [["house.smod", 2], ["Town\\Tower.smod", 1]] });
  // The maps not counted yet: nothing is said to be unused.
  assert.equal(statsOf([item("a.smod")], new Map()).unused, null);
  const many = Array.from({ length: 20 }, (_, n) => item(`m${n}.smod`, 1));
  assert.equal(statsOf(many, new Map(many.map((i, n) => [i.name, n + 1]))).top.length, TOP_MOST);
});

test("the view a panel was left in is kept for that panel, whatever the store holds", () => {
  assert.equal(viewOf(null, "all"), "grid");
  assert.equal(viewOf("not json", "all"), "grid");
  assert.equal(viewOf('{"all":"list"}', "all"), "list");
  assert.equal(viewOf('{"all":"list"}', "here"), "grid");
  assert.equal(viewOf('{"all":"sideways"}', "all"), "grid");
  assert.equal(viewOf(viewKept('{"here":"list"}', "all", "list"), "here"), "list");
  assert.equal(viewOf(viewKept("[1]", "all", "list"), "all"), "list");
  assert.equal(viewOf(viewKept(viewKept(null, "all", "list"), "all", "grid"), "all"), "grid");
});

test("the assets placed last: the newest first, each once, no more than are kept, from a store that may hold anything", () => {
  assert.equal(RECENT_KEY, "studio.world.recent");
  assert.deepEqual(parseRecent(null), []);
  assert.deepEqual(parseRecent("{"), []);
  assert.deepEqual(parseRecent('{"a":1}'), []);
  assert.deepEqual(parseRecent('["trees:a.smod", 4, "nokind", "Trees:A.smod", "buildings:b.smod"]'), ["trees:a.smod", "buildings:b.smod"]);
  assert.equal(parseRecent(JSON.stringify(Array.from({ length: 200 }, (_, n) => `trees:${n}.smod`))).length, MOST_RECENT);
  // Used again: first, and once.
  const all = ["trees:a.smod", "buildings:b.smod", "trees:c.smod"];
  assert.deepEqual(usedFirst(all, "trees:c.smod"), ["trees:c.smod", "trees:a.smod", "buildings:b.smod"]);
  assert.equal(usedFirst(all, "trees:a.smod"), all);
  assert.equal(usedFirst(all, "nokind"), all);
  assert.equal(usedFirst(all, "Trees:Z.smod"), all);
  const full = Array.from({ length: MOST_RECENT }, (_, n) => `trees:${n}.smod`);
  const next = usedFirst(full, "trees:new.smod");
  assert.equal(next.length, MOST_RECENT);
  assert.equal(next[0], "trees:new.smod");
  assert.ok(!next.includes(`trees:${MOST_RECENT - 1}.smod`));
  assert.deepEqual(recentOf(all, "Trees"), ["a.smod", "c.smod"]);
  assert.deepEqual(recentOf(all, "grass"), []);
});

test("the panel's wiring: views, folders, figures, the preview, and what was placed is remembered", () => {
  const panel = read("src/features/servermap/library/PlacePanel.tsx"), page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /\{ id: "recent", name: "Recent", home: "bottom" \}/);
  assert.match(page, /recent: library\("recent"\)/);
  assert.match(panel, /aria-pressed=\{view === "grid"\}/);
  assert.match(panel, /aria-pressed=\{view === "list"\}/);
  assert.match(panel, /<nav aria-label="Folders"/);
  assert.match(panel, /filtered\(inFolder\(mine, at\)/);
  assert.match(panel, /aria-label=\{`Figures of \$\{kind\.label\}`\}/);
  assert.match(read("src/features/servermap/library/ItemSide.tsx"), /const AssetPreview = lazy\(\(\) => import\("\.\/AssetPreview"\)\)/);
  // A click both shows the item in the preview and chooses it to be placed.
  assert.match(panel, /onChoose=\{\(\) => \(setSeenName\(i\.name\), arm\(/);
  // What a place makes is first among the ones placed last.
  assert.match(read("src/features/servermap/library/usePlace.ts"), /select\(sel\);\s+\/\/[^\n]*\n\s+usedNow\(favoriteKey\(kind\.id, item\.name\)\);/);
  const preview = read("src/features/servermap/library/AssetPreview.tsx");
  // The model is closed when another is shown, and its frames are the file's own.
  assert.match(preview, /if \(id !== null\) void api\.modelClose\(id\)/);
  assert.match(preview, /await modelsApi\.frame\(id, f\);/);
  assert.match(preview, /frames > 1 && \(/);
  assert.match(preview, /aria-label="Its textures"/);
});
