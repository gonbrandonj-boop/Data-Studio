// The list of everything placed on a map's 3D page (the World Outliner): its kinds from the page's own layers under
// their categories, what a typed text, a chosen category and a chosen state leave, how the things left are grouped,
// and which heading or thing stands on which line. The rules are run; the panel reaches React and the page, so its
// wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { buildLayers, readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import {
  CATEGORIES, groupsOf, groupsWith, idOf, kindKey, layoutOf, leftBy, lineAt, lineOf, NO_FILTER, NO_FOLDER, NO_MARKS, placeKinds, RANGE_MOST, rangeCutWords, rangeOf, sizeOf, stepLine, thingAt, thingCount, thingIds, thingKey, thingsBetween,
  thingsOf, type Group, type Marks, type PlaceKind,
} from "../../src/features/servermap/placeLines.ts";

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
const LISTS = [{ kind: "building" }, { kind: "tree" }];
const kinds = () => placeKinds(buildLayers(doc(), [], null), SERVER, (list) => `server ${list}`, () => "#fff", LISTS);
const key = (id: string, client = true) => kindKey({ id, client });
const NONE = new Set<string>();
/** A group as its key, its depth, its count and its own things. */
const told = (g: Group) => [g.key, g.depth, g.count, Array.from({ length: sizeOf(g.ids) }, (_, n) => (Array.isArray(g.ids) ? g.ids[n] : (g.ids as { from: number }).from + n))];

test("a kind for each layer that has things, the client's first, under its category; a row keeps its number in the file, and one with no place is not listed", () => {
  const all = kinds();
  assert.deepEqual(all.map(kindKey), ["client:pl:0", "client:boxes", "client:labels", "client:portals", "client:npcs", "server:npcs"]);
  assert.deepEqual(all.map((k) => k.category), ["Buildings", "Named areas", "Named areas", "Portals", "NPCs", "NPCs"]);
  const buildings = all[0]!;
  assert.deepEqual([buildings.rows, buildings.names, buildings.total], [[0, 1, 3], ["House.smod", "tower.SMOD", "House.smod"], 4]);
  assert.deepEqual([buildings.at(0), buildings.at(2)], [[1, 1], [4, 4]]);
  // The two kinds of named boxes share one list of the file: each keeps its own rows of it.
  assert.deepEqual([all[1]!.rows, all[2]!.rows], [[0], [1]]);
  const npcs = all[5]!;
  assert.deepEqual([npcs.name, npcs.rows, npcs.names, npcs.total], ["server npcs", [0, 2], ["Guard", "House keeper"], 3]);
});

test("every category the list is organized by has its kinds: the client's lists by what its loader does with them, the server's rows by their list", () => {
  const layer = (id: string) => ({ id, label: id, group: "", color: "#000", shapes: [{ kind: "point" as const, x: 1, z: 1, label: "a" }], rows: [0], total: 1, note: "", defaultVisible: true });
  const lists = ["building", "shape", "tree", "grass", "vaniType3", "vaniType0", "dungeon"].map((kind) => ({ kind }));
  const client = [...lists.map((_, k) => layer(`pl:${k}`)), ...["objects", "mani", "effects", "npcs", "portals", "boxes", "labels", "soundZones", "music", "sounds", "zones", "pl:9"].map(layer)];
  const server = ["monster_areas", "npcs", "portals", "respawn_areas", "named_areas", "ladders"].map((list) => ({ list, count: 1, shapes: [{ row: 0, text: "x", at: [1, 2, 3], boxes: [] }] }));
  const all = placeKinds(client, server, (l) => l, () => "#fff", lists);
  const of = (id: string, isClient = true) => all.find((k) => k.id === id && k.client === isClient)!.category;
  assert.deepEqual(
    ["pl:0", "pl:1", "objects", "pl:2", "pl:3", "pl:4", "pl:5", "mani", "pl:6", "effects", "npcs", "portals", "boxes", "labels", "soundZones", "music", "sounds", "zones", "pl:9"].map((id) => of(id)),
    ["Buildings", "Shapes", "Objects", "Trees", "Grass", "Animated objects", "Animated objects", "Animated objects", "Dungeon geometry", "Effects", "NPCs", "Portals", "Named areas", "Named areas", "Sound zones", "Sound zones", "Sound zones", "Restricted zones", "Other lists"],
  );
  assert.deepEqual(["monster_areas", "npcs", "portals", "respawn_areas", "named_areas", "ladders"].map((id) => of(id, false)), ["Monsters", "NPCs", "Portals", "Spawn zones", "Named areas", "Ladders"]);
  // The fifteen the list is to be organized by, in that order, before what a map holds besides.
  assert.deepEqual(CATEGORIES.slice(0, 15), ["Buildings", "Shapes", "Objects", "Trees", "Grass", "Animated objects", "Dungeon geometry", "Effects", "NPCs", "Monsters", "Portals", "Spawn zones", "Named areas", "Sound zones", "Restricted zones"]);
  // By category every one of them is a group, in that order; a server row's place is the one it is known again by.
  const groups = groupsOf(thingsOf(all), null, "category", NO_MARKS).filter((g) => g.depth === 0).map((g) => g.name);
  assert.deepEqual(groups, [...CATEGORIES]);
  assert.deepEqual(all.find((k) => !k.client)!.at(0), [1, 2, 3]);
});

test("a thing is one number over all the kinds, found from its kind and row and back without a walk", () => {
  const t = thingsOf(kinds());
  assert.deepEqual([t.count, t.first], [9, [0, 3, 4, 5, 6, 7]]);
  assert.deepEqual([idOf(t, key("pl:0"), 3), idOf(t, key("npcs", false), 2), idOf(t, key("npcs"), 0)], [2, 8, 6]);
  assert.equal(idOf(t, key("pl:0"), 2), -1, "the row with no place");
  assert.equal(idOf(t, key("effects"), 0), -1);
  const last = thingAt(t, 8)!;
  assert.deepEqual([kindKey(last.kind), last.i, last.row, last.name], ["server:npcs", 1, 2, "House keeper"]);
  assert.deepEqual([thingAt(t, 9), thingAt(t, -1), thingAt(t, 1.5)], [null, null, null]);
  for (let id = 0; id < t.count; id++) assert.equal(idOf(t, kindKey(thingAt(t, id)!.kind), thingAt(t, id)!.row), id);
  // What is chosen on the page (its keys) as the list's numbers, in the list's order; a key of nothing listed is left out.
  const everyKey = Array.from({ length: t.count }, (_, id) => thingKey(thingAt(t, id)!.kind, thingAt(t, id)!.row));
  assert.deepEqual(thingIds(t, new Set([...everyKey].reverse())), everyKey.map((_, id) => id));
  assert.deepEqual(thingIds(t, ["s:npcs:2", "c:pl:0:3", "c:pl:0:2", "c:pl:9:0", "c:pl:0:", "s:npcs:x", "npcs", ""]), [2, 8]);
  // A server list named as a word every object has is no category of its own making.
  assert.equal(placeKinds([], [{ list: "constructor", count: 1, shapes: [{ row: 0, text: "x" }] }], (l) => l, () => "#fff")[0]!.category, "Other lists");
});

test("a typed text leaves the names, files and labels that hold it, in any case; a category and a state leave theirs", () => {
  const t = thingsOf(kinds());
  assert.equal(leftBy(t, NO_FILTER, NO_MARKS), null, "nothing is copied for a list that is not filtered");
  assert.equal(leftBy(t, { ...NO_FILTER, typed: "   " }, NO_MARKS), null);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, typed: " HOUSE " }, NO_MARKS), [0, 2, 8]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, typed: "house", category: "NPCs" }, NO_MARKS), [8]);
  // The client's and the server's kinds of one category are both left by it.
  assert.deepEqual(leftBy(t, { ...NO_FILTER, category: "NPCs" }, NO_MARKS), [6, 7, 8]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, typed: "no such file" }, NO_MARKS), []);
  const marks: Marks = {
    ...NO_MARKS,
    label: (k) => (k === "c:pl:0:1" ? "The Old Mill" : ""),
    hidden: (k) => k === "s:npcs:0",
    locked: (k) => k === "c:portals:0",
    chosen: (k) => k === "c:pl:0:3" || k === "s:npcs:2",
    missing: (kind, i) => kind.id === "pl:0" && i === 0,
  };
  assert.deepEqual(leftBy(t, { ...NO_FILTER, typed: "old mill" }, marks), [1], "a label is searched as a name is");
  assert.deepEqual(leftBy(t, { ...NO_FILTER, show: "labelled" }, marks), [1]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, show: "hidden" }, marks), [7]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, show: "locked" }, marks), [5]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, show: "chosen" }, marks), [2, 8]);
  assert.deepEqual(leftBy(t, { ...NO_FILTER, show: "missing" }, marks), [0]);
  assert.deepEqual(leftBy(t, { typed: "house", category: "Buildings", show: "chosen" }, marks), [2]);
});

test("the things are grouped by category (a category of two kinds holds a group for each), by kind, by file, or by the editor's own folders", () => {
  const t = thingsOf(kinds());
  assert.deepEqual(groupsOf(t, null, "category", NO_MARKS).map(told), [
    ["c:Buildings", 0, 3, [0, 1, 2]],
    ["c:NPCs", 0, 3, []], ["k:client:npcs", 1, 1, [6]], ["k:server:npcs", 1, 2, [7, 8]],
    ["c:Portals", 0, 1, [5]],
    ["c:Named areas", 0, 2, []], ["k:client:boxes", 1, 1, [3]], ["k:client:labels", 1, 1, [4]],
  ]);
  const byCategory = groupsOf(t, null, "category", NO_MARKS);
  assert.deepEqual([byCategory[0]!.more, byCategory[0]!.side, byCategory[1]!.side, byCategory[3]!.parent, byCategory[3]!.more], [1, "client", null, "c:NPCs", 1]);
  assert.equal(thingCount(byCategory), 9);
  assert.deepEqual(groupsOf(t, null, "kind", NO_MARKS).map((g) => g.key), ["k:client:pl:0", "k:client:boxes", "k:client:labels", "k:client:portals", "k:client:npcs", "k:server:npcs"]);
  // A file in two spellings is one group; the kinds stay apart.
  assert.deepEqual(groupsOf(t, [0, 1, 2, 7, 8], "asset", NO_MARKS).map(told), [
    ["a:client:pl:0:house.smod", 0, 2, [0, 2]], ["a:client:pl:0:tower.smod", 0, 1, [1]], ["a:server:npcs:guard", 0, 1, [7]], ["a:server:npcs:house keeper", 0, 1, [8]],
  ]);
  // A filter leaves a kind's group out when nothing of it is left, and a category of one kind left is that kind's group.
  assert.deepEqual(groupsOf(t, [0, 8], "category", NO_MARKS).map(told), [["c:Buildings", 0, 1, [0]], ["c:NPCs", 0, 1, [8]]]);
  const folders = [{ id: 4, name: "Village" }, { id: 2, name: "Empty" }];
  const marks: Marks = { ...NO_MARKS, folder: (k) => (k === "c:pl:0:3" || k === "s:npcs:0" ? 4 : k === "c:pl:0:0" ? 99 : null) };
  // A folder is there with nothing in it; a thing of a folder that is gone is in none.
  assert.deepEqual(groupsOf(t, null, "folder", marks, folders).map(told), [["f:4", 0, 2, [2, 7]], ["f:2", 0, 0, []], [NO_FOLDER, 0, 7, [0, 1, 3, 4, 5, 6, 8]]]);
  assert.equal(groupsOf(t, null, "folder", marks, folders)[0]!.folder, 4);
  assert.deepEqual(groupsOf(t, null, "folder", NO_MARKS, []).map((g) => g.key), [NO_FOLDER]);
});

test("each group shown is its heading, then its things when it is open: a line is told from its number, and a thing's line from the thing", () => {
  const t = thingsOf(kinds()), groups = groupsOf(t, null, "category", NO_MARKS), every = layoutOf(groups, NONE);
  assert.equal(every.lines, 8 + 9);
  assert.deepEqual(lineAt(every, 0), { heading: true, group: groups[0], open: true });
  assert.deepEqual(lineAt(every, 3), { heading: false, group: groups[0], id: 2 });
  assert.deepEqual(lineAt(every, 4), { heading: true, group: groups[1], open: true });
  assert.deepEqual(lineAt(every, 5), { heading: true, group: groups[2], open: true });
  assert.deepEqual(lineAt(every, 6), { heading: false, group: groups[2], id: 6 });
  assert.deepEqual([lineAt(every, 17), lineAt(every, -1), lineAt(every, 0.5)], [null, null, null]);
  assert.deepEqual([lineOf(every, 2), lineOf(every, 8), lineOf(every, 6), lineOf(every, -1), lineOf(every, 99)], [3, 9, 6, -1, -1]);
  // Every line is found again from what it says.
  for (let i = 0; i < every.lines; i++) {
    const line = lineAt(every, i)!;
    if (!line.heading) assert.equal(lineOf(every, line.id), i);
  }
  // A closed group is its heading alone; under a closed category its kinds are not shown at all.
  const closed = layoutOf(groups, new Set(["c:Buildings", "c:NPCs"]));
  assert.equal(closed.lines, 1 + 1 + 2 + 3 + 2);
  assert.deepEqual(lineAt(closed, 0), { heading: true, group: groups[0], open: false });
  assert.deepEqual(lineAt(closed, 1), { heading: true, group: groups[1], open: false });
  assert.deepEqual(lineAt(closed, 2), { heading: true, group: groups[4], open: true });
  assert.deepEqual([lineOf(closed, 2), lineOf(closed, 7), lineOf(closed, 5)], [-1, -1, 3]);
  // What is opened to show a thing: its category, then its kind.
  assert.deepEqual([groupsWith(groups, 7), groupsWith(groups, 0), groupsWith(groups, -1)], [["c:NPCs", "k:server:npcs"], ["c:Buildings"], []]);
  assert.deepEqual(groupsWith(groupsOf(t, [0], "category", NO_MARKS), 7), [], "the filter leaves it out");
});

test("the arrows go to the thing before or after, past the headings, and stop at the ends; a range of lines is its things", () => {
  const t = thingsOf(kinds()), every = layoutOf(groupsOf(t, null, "category", NO_MARKS), NONE), last = every.lines - 1;
  assert.equal(stepLine(every, -1, 1), 1, "Home: the first thing is under the first heading");
  assert.equal(stepLine(every, last + 1, -1), last, "End");
  assert.equal(stepLine(every, 1, 1), 2);
  assert.equal(stepLine(every, 3, 1), 6, "down past the category's heading and its kind's");
  assert.equal(stepLine(every, 6, -1), 3, "and up past them");
  assert.equal(stepLine(every, 1, -1), -1, "nothing before the first");
  assert.equal(stepLine(every, last, 1), -1, "nothing after the last");
  assert.equal(stepLine(layoutOf(groupsOf(t, [], "category", NO_MARKS), NONE), -1, 1), -1);
  assert.deepEqual(thingsBetween(every, 2, 8), [1, 2, 6, 7], "the headings between are passed");
  // Lines past either end are the ends; a line that is no number chooses nothing, and never walks on.
  assert.deepEqual(thingsBetween(every, -5, 8), thingsBetween(every, 0, 8));
  assert.deepEqual(thingsBetween(every, 2, Infinity), []);
  assert.deepEqual(thingsBetween(every, 2, 1e9), thingsBetween(every, 2, every.lines - 1));
  assert.deepEqual(thingsBetween(every, 8, 2), [7, 6, 2, 1], "from the line first clicked");
  assert.deepEqual(thingsBetween(every, 0, 0), []);
  // A range that holds more than the most is cut at the most, and says so: nothing is left out in silence.
  assert.deepEqual(rangeOf(every, 2, 8), { ids: [1, 2, 6, 7], cut: false });
  const lots = RANGE_MOST + 5;
  const many = layoutOf(groupsOf(thingsOf([{ ...kinds()[0]!, rows: Array.from({ length: lots }, (_, row) => row), names: Array.from({ length: lots }, () => "a"), total: lots }]), null, "category", NO_MARKS), NONE);
  const whole = rangeOf(many, 0, many.lines - 1), back = rangeOf(many, many.lines - 1, 0);
  assert.equal(whole.ids.length, RANGE_MOST);
  assert.equal(whole.cut, true, "more lines were left");
  assert.equal(back.ids.length, RANGE_MOST);
  assert.equal(back.cut, true);
  assert.equal(back.ids[0], whole.ids.at(-1)! + 5, "counted from the line first clicked");
  assert.equal(rangeOf(many, 0, RANGE_MOST).cut, false, "just the most is not cut");
  assert.match(rangeCutWords(), /20,000/);
});

test("a hundred and fifty thousand placements are filtered, grouped and looked up without a line for each thing", () => {
  const n = 150_000, rows = Array.from({ length: n }, (_, i) => i), names = rows.map((i) => `model${i % 500}.smod`);
  const big: PlaceKind = { id: "pl:0", client: true, name: "Buildings", colour: "#fff", category: "Buildings", rows, names, total: n, at: () => null };
  const t = thingsOf([big]), started = performance.now();
  const all = groupsOf(t, leftBy(t, NO_FILTER, NO_MARKS), "category", NO_MARKS);
  assert.deepEqual(all[0]!.ids, { from: 0, to: n }); // nothing is copied for a list that is not filtered
  const layout = layoutOf(all, NONE);
  assert.equal(layout.lines, n + 1);
  assert.deepEqual(lineAt(layout, n), { heading: false, group: all[0], id: n - 1 });
  assert.equal(lineOf(layout, 40_000), 40_001);
  for (let i = 0; i < 2_000; i++) assert.equal(lineOf(layout, (lineAt(layout, 1 + i * 70) as { id: number }).id), 1 + i * 70);
  const some = leftBy(t, { ...NO_FILTER, typed: "MODEL499." }, NO_MARKS)!;
  assert.equal(some.length, n / 500);
  assert.equal(lineOf(layoutOf(groupsOf(t, some, "category", NO_MARKS), NONE), 999), 2);
  const files = groupsOf(t, null, "asset", NO_MARKS);
  assert.deepEqual([files.length, files[0]!.count, thingCount(files)], [500, 300, n]);
  const hidden = new Set(rows.filter((i) => i % 3 === 0).map((i) => thingKey(big, i)));
  assert.equal(leftBy(t, { ...NO_FILTER, show: "hidden" }, { ...NO_MARKS, hidden: (k) => hidden.has(k) })!.length, n / 3);
  const folders = groupsOf(t, null, "folder", { ...NO_MARKS, folder: (k) => (hidden.has(k) ? 1 : null) }, [{ id: 1, name: "Thirds" }]);
  assert.deepEqual(folders.map((g) => g.count), [n / 3, (2 * n) / 3]);
  // All of it, several times over what a page does for one change, well inside a second on any PC.
  assert.ok(performance.now() - started < 2_000, `took ${Math.round(performance.now() - started)} ms`);
});

test("the panels' wiring: only the rows on screen are drawn, neither panel is drawn again by the page, and the editor's own record is the studio's", () => {
  const list = read("src/features/servermap/PlaceList.tsx"), page = read("src/features/servermap/MapPage.tsx"), hook = read("src/features/servermap/useOutline.ts");
  // The list draws the lines on screen only, whatever the number of things, and is its own memo.
  assert.match(list, /useVirtualizer\(\{\n\s+count: layout\.lines, getScrollElement: \(\) => scroller\.current, estimateSize: \(\) => LINE, overscan: 12/);
  // The one line a name is typed in stays drawn wherever the list is scrolled to; F2 brings its row into view first.
  assert.match(list, /return k < first \? \[k, \.\.\.lines\] : \[\.\.\.lines, k\];/);
  assert.match(list, /x\.key === "F2" && id >= 0 && line >= 0 && outline\.ready\) return \(x\.preventDefault\(\), rows\.scrollToIndex\(line, \{ align: "auto" \}\), setEditing/);
  assert.match(list, /const pickedHere = useMemo\(\(\) => thingIds\(things, picked\), \[things, picked\]\);/, "what is chosen is counted by its keys, not by a walk over the map");
  // A field's own state belongs to what is chosen: another thing chosen starts it anew.
  assert.match(read("src/features/servermap/ClientCard.tsx"), /<OwnLabel key=\{own\.of\} own=\{own\} \/>/);
  assert.match(read("src/features/servermap/ManyCard.tsx"), /<TypedNumber key=\{`\$\{of\}:\$\{f\}`\}/);
  assert.match(list, /export default memo\(PlaceList\);/);
  assert.doesNotMatch(list, /invoke\(|mapEditApi|tableSet/, "the list writes nothing of the game's itself");
  // What the page hands it is the same from one drawing of the page to the next: a pointer over the picture draws neither panel again.
  assert.match(page, /const onListPick = useCallback\(\(kind: PlaceKind, row: number, look: boolean\) => void listActs\.current\.pickPlace\(kind, row, look\), \[\]\);/);
  assert.match(page, /const onListAdd = useCallback\(/);
  assert.match(page, /const onListHide = useCallback\(/);
  assert.match(page, /<PlaceList kinds=\{outlineKinds\} chosen=\{placed\} picked=\{pickedKeys\} hidden=\{hidden\} locked=\{lockedKeys\} missing=\{missingPlace\} outline=\{outline\} onPick=\{onListPick\} onAdd=\{onListAdd\} onHide=\{onListHide\} \/>/);
  assert.match(page, /onMove=\{cardMove\} onLook=\{cardLook\} onClose=\{cardClose\} inspect=\{cardInspect\}/);
  for (const card of ["ClientCard", "ManyCard"]) assert.match(read(`src/features/servermap/${card}.tsx`), new RegExp(`export default memo\\(${card}\\);`));
  // The count of drawings the runs read is the development build's only.
  assert.match(read("src/lib/devRenders.ts"), /import\.meta\.env\.DEV/);
  // A hidden thing is not chosen from the list, and a range goes to the page's own choosing.
  assert.match(page, /if \(hidden\.has\(pickKey\(pickOf\(\{ kind, row \}\)\)\)\) return toast\("info"/);
  // Folders, labels, the grouping and the closed groups are read once for the map and kept a moment after a change,
  // by the studio's own commands: no file of the game's is written for them.
  assert.match(hook, /worldApi\.outline\(at\)\.then\(/);
  assert.match(hook, /window\.setTimeout\(\(\) => void keep\(\), KEEP_AFTER\)/);
  // Every write waits for the one before it (the timer's and the one on leaving the map alike): never two at once.
  assert.match(hook, /const done = writes\.current\.then\(\(\) => worldApi\.outlineSet\(at, h\.rec\)\)/);
  assert.equal(hook.match(/worldApi\.outlineSet\(/g)?.length, 1, "no write goes round that line");
  assert.match(hook, /if \(at && h && h\.of === of && h\.stamp !== keptOf\(h\)\) void write\(at, h\)/);
  const api = read("src/lib/legacy/worldApi.ts"), rust = read("src-tauri/src/lib.rs");
  assert.match(api, /invoke<Outline>\("world_outline", \{ map \}\)/);
  assert.match(api, /invoke<Outline>\("world_outline_set", \{ map, outline \}\)/);
  assert.match(rust, /commands::world_store::world_outline,\n\s+commands::world_store::world_outline_set,/);
  // A value typed for many is refused when it is no number; an emptied field sets nothing to 0.
  assert.match(page, /manyActs\.current\.set\(field, text\.trim\(\) === "" \? NaN : Number\(text\)\)/);
  assert.match(read("src/features/servermap/tools/useMapTools.ts"), /if \(!Number\.isFinite\(to\)\) return \(latest\.current\.say\("That is not a number\. Nothing changed"\), Promise\.resolve\(false\)\);/);
  // A model drawn is picked whether or not its list's marks are switched on.
  assert.match(read("src/features/legacy/useMove3D.ts"), /\.filter\(\(m\) => layers\.some\(\(l\) => l\.id === m\.layer && l\.rows\.includes\(m\.row\)\) && !marks\.some/);
});
