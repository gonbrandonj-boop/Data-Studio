// The list of everything placed on a map's 3D page: its kinds from the page's own layers, what a typed text and a chosen
// kind leave, and which thing stands on which line. The rules are run; the panel reaches React and the page, so its
// wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { buildLayers, readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { filterKinds, kindKey, lineAt, lineCount, lineOf, placeKinds, stepLine, thingCount, type PlaceKind } from "../../src/features/servermap/placeLines.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const placed = (x: number) => ({ position: v(x, 0, x), forward: v(0, 0, 1), up: v(0, 1, 0) });
function doc(): WorldDoc {
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    placements: [
      { names: ["House.smod", "tower.SMOD"], rows: [{ index: 0, placement: placed(1) }, { index: 1, placement: placed(2) }, { index: 0, placement: placed(NaN) }, { index: 0, placement: placed(4) }] },
      { names: ["oak.smod"], rows: [] },
    ],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 2), radius: 1, destinationMap: 7, faction: 2, destination: v(1, 2, 3) }],
    namedBoxes: [{ name: "inn", type: 2, minimum: v(1, 0, 1), maximum: v(3, 2, 3), angle: 0 }, { name: "gate", type: 0, minimum: v(1, 0, 1), maximum: v(3, 2, 3), angle: 0 }],
    npcs: [{ type: 1, id: 5, position: v(9, 0, 9) }],
  };
}
const SERVER = [
  { list: "monster_areas", count: 0, shapes: [] },
  { list: "npcs", count: 3, shapes: [{ row: 0, text: "Guard" }, { row: 2, text: "House keeper" }] },
];
const kinds = () => placeKinds(buildLayers(doc(), [], null), SERVER, (list) => `server ${list}`, () => "#fff");
const key = (id: string, client = true) => kindKey({ id, client });

test("a kind for each layer that has things, the client's first; a row keeps its number in the file, and one with no place is not listed", () => {
  const all = kinds();
  assert.deepEqual(all.map(kindKey), ["client:pl:0", "client:boxes", "client:labels", "client:portals", "client:npcs", "server:npcs"]);
  const buildings = all[0]!;
  assert.deepEqual([buildings.rows, buildings.names, buildings.total], [[0, 1, 3], ["House.smod", "tower.SMOD", "House.smod"], 4]);
  // The two kinds of named boxes share one list of the file: each keeps its own rows of it.
  assert.deepEqual([all[1]!.rows, all[2]!.rows], [[0], [1]]);
  const npcs = all[5]!;
  assert.deepEqual([npcs.name, npcs.rows, npcs.names, npcs.total], ["server npcs", [0, 2], ["Guard", "House keeper"], 3]);
});

test("a typed text leaves the names and files that hold it, in any case; a chosen kind leaves that kind", () => {
  const all = kinds();
  assert.equal(thingCount(filterKinds(all, "", null)), 9);
  assert.equal(thingCount(filterKinds(all, "   ", null)), 9);
  const house = filterKinds(all, " HOUSE ", null);
  assert.deepEqual(house.map((s) => [kindKey(s.kind), s.at]), [["client:pl:0", [0, 2]], ["server:npcs", [1]]]);
  assert.deepEqual(filterKinds(all, "house", key("npcs", false)).map((s) => [kindKey(s.kind), s.at]), [["server:npcs", [1]]]);
  // The client's and the server's kinds of one name are two kinds.
  assert.deepEqual(filterKinds(all, "", key("npcs")).map((s) => [s.kind.client, s.at]), [[true, null]]);
  assert.deepEqual(filterKinds(all, "no such file", null), []);
});

test("each section is its heading, then its things: a line is told from its number, and a place's line from its kind and row", () => {
  const all = kinds(), every = filterKinds(all, "", null);
  assert.equal(lineCount(every), 6 + 9);
  assert.deepEqual(lineAt(every, 0), { heading: true, kind: all[0], count: 3 });
  assert.deepEqual(lineAt(every, 3), { heading: false, kind: all[0], row: 3, name: "House.smod" });
  assert.deepEqual(lineAt(every, 4), { heading: true, kind: all[1], count: 1 });
  assert.deepEqual(lineAt(every, 14), { heading: false, kind: all[5], row: 2, name: "House keeper" });
  assert.equal(lineAt(every, 15), null);
  assert.equal(lineAt(every, -1), null);
  assert.equal(lineOf(every, key("pl:0"), 3), 3);
  assert.equal(lineOf(every, key("npcs", false), 2), 14);
  assert.equal(lineOf(every, key("npcs"), 0), 11);
  assert.equal(lineOf(every, key("pl:0"), 2), -1, "the row with no place");
  assert.equal(lineOf(every, key("effects"), 0), -1);

  const house = filterKinds(all, "house", null);
  assert.equal(lineCount(house), 2 + 3);
  assert.deepEqual(lineAt(house, 2), { heading: false, kind: all[0], row: 3, name: "House.smod" });
  assert.equal(lineOf(house, key("pl:0"), 3), 2);
  assert.equal(lineOf(house, key("pl:0"), 1), -1, "the filter leaves the tower out");
  assert.equal(lineOf(house, key("npcs", false), 2), 4);
  // Every line is found again from what it says.
  for (let i = 0; i < lineCount(house); i++) {
    const line = lineAt(house, i)!;
    if (!line.heading) assert.equal(lineOf(house, kindKey(line.kind), line.row), i);
  }
});

test("the arrows go to the thing before or after, past a heading, and stop at the ends", () => {
  const all = kinds(), every = filterKinds(all, "", null), last = lineCount(every) - 1;
  assert.equal(stepLine(every, -1, 1), 1, "Home: the first thing is under the first heading");
  assert.equal(stepLine(every, last + 1, -1), last, "End");
  assert.equal(stepLine(every, 1, 1), 2);
  assert.equal(stepLine(every, 3, 1), 5, "down past the next kind's heading");
  assert.equal(stepLine(every, 5, -1), 3, "and up past it");
  assert.equal(stepLine(every, 1, -1), -1, "nothing before the first");
  assert.equal(stepLine(every, last, 1), -1, "nothing after the last");
  assert.equal(stepLine(filterKinds(all, "no such file", null), -1, 1), -1);
});

test("the largest real map's count is filtered and looked up without a line for each thing", () => {
  const n = 66_201, rows = Array.from({ length: n }, (_, i) => i), names = rows.map((i) => `model${i % 500}.smod`);
  const big: PlaceKind = { id: "pl:0", client: true, name: "Buildings", colour: "#fff", rows, names, total: n };
  const all = filterKinds([big], "", null);
  assert.equal(all[0]!.at, null); // nothing is copied for a list that is not filtered
  assert.equal(lineCount(all), n + 1);
  assert.deepEqual(lineAt(all, n), { heading: false, kind: big, row: n - 1, name: names[n - 1] });
  assert.equal(lineOf(all, key("pl:0"), 40_000), 40_001);
  const some = filterKinds([big], "MODEL499.", null);
  assert.equal(thingCount(some), Math.floor(n / 500));
  assert.equal(lineOf(some, key("pl:0"), 999), 2);
});

test("the page's list is its own layers, selection and looking: a row chosen is the picture's choice, and only the rows on screen are drawn", () => {
  const page = read("src/features/servermap/MapPage.tsx"), list = read("src/features/servermap/PlaceList.tsx");
  // One source: the client's layers of useClientPlaces and the server's of the page, no second reading.
  assert.match(page, /<PlaceList client=\{cp\.layers\} server=\{layers\}/);
  // A client place is chosen as the place panel chooses one (the server's row let go), looked at as a problem's row is.
  assert.match(page, /\(look \? cp\.select : cp\.choose\)\(\{ layer: kind\.id, row \}\);\s*e\.show\(list, null\);/);
  // A server row is shown as a click shows it, once what is typed is kept and the rows are the view's.
  assert.match(page, /if \(!\(await settled\(\)\)\) return;/);
  assert.match(page, /e\.show\(to, row\);\s*if \(look\) lookAt\(shapeAt\(\{ list: to, row \}\)\);/);
  // The picture's choice is the list's marked row, of either half.
  assert.match(page, /cp\.sel \? \{ key: kindKey\(\{ client: true, id: cp\.sel\.layer \}\), row: cp\.sel\.row \}/);
  // The many chosen by Ctrl+click are let go, as a plain click in the picture lets them go: the tools act on the row shown.
  assert.match(page, /if \(!kind\.client && !fresh\) return toast\("warn", WAIT\);[^\n]*\n\s*t\.clear\(\);/);
  assert.match(list, /const lines = lineCount\(sections\);\s*const rows = useVirtualizer\(\{ count: lines,/);
  // One stop of the Tab key, its rows options, the chosen one named to a screen reader.
  assert.match(list, /role="listbox" tabIndex=\{0\}[^>]*aria-activedescendant=/);
  assert.match(list, /role="option" aria-selected=\{on\}/);
  assert.match(list, /rows\.scrollToIndex\(line, \{ align: "auto" \}\)/);
  assert.doesNotMatch(list, /mapsApi|api\.|useApp/); // it reads and writes nothing of its own
});
