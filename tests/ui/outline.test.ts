// The editor's own record of a map's list of placed things (its folders, and a thing's folder and label): a kept thing
// is found again when the rows before it change, one not found is kept and counted, and a folder's name is checked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cleanLabel, folderAdded, folderNamed, folderRemoved, KEPT_MOST, keptOf, LABEL_MOST, matched, NAME_MOST, notSaid, said, THING_NAME_MOST, type Kept } from "../../src/features/servermap/outline.ts";
import type { PlaceKind } from "../../src/features/servermap/placeLines.ts";

/** A kind of client buildings: each thing its row, its file and where it stands. */
const kind = (things: [row: number, name: string, x: number, z: number][], id = "pl:0"): PlaceKind => ({
  id, client: true, name: "Buildings", colour: "#fff", category: "Buildings", rows: things.map((t) => t[0]), names: things.map((t) => t[1]), total: things.length, at: (i) => (things[i] ? [things[i]![2], things[i]![3]] : null),
});
/** A kept thing of a list that had two rows when it was kept, unless `say` says another number. */
const kept = (row: number, name: string, x: number, z: number, say: Partial<Kept> = { label: "mine" }): Kept => ({ list: "client:pl:0", row, name, at: [x, z, 0], folder: null, label: "", of: 2, gone: false, ...say });
const rowsOf = (m: ReturnType<typeof matched>) => [...m.by].map(([key, k]) => [key, k.label || k.folder]);

test("a kept thing is its own row while that row has its name and its place, and nothing is to be kept anew", () => {
  const m = matched([kept(1, "House.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "House.smod", 5, 6]])]);
  assert.deepEqual(rowsOf(m), [["c:pl:0:1", "mine"]]);
  assert.deepEqual([m.lost, m.changed], [0, false]);
  // A file's name in another case is the same file; the record takes the map's spelling.
  const spelt = matched([kept(1, "House.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "house.SMOD", 5, 6]])]);
  assert.deepEqual([rowsOf(spelt), spelt.changed, spelt.kept[0]!.name], [[["c:pl:0:1", "mine"]], true, "house.SMOD"]);
  // A place read back from the record is the nearest f32's: it is the same place.
  const third = Math.fround(1 / 3);
  assert.equal(matched([kept(0, "a.smod", 0.3333333432674408, 2, { label: "mine", of: 1 })], [kind([[0, "a.smod", third, 2]])]).changed, false);
});

test("a row before it taken out or added: it is found by its name and its place on its new row", () => {
  const was = [kept(2, "house.smod", 5, 6), kept(3, "tree.smod", 7, 7, { folder: 4 })];
  // Row 0 is gone: every row after it is one less.
  const fewer = matched(was, [kind([[0, "b.smod", 2, 2], [1, "house.smod", 5, 6], [2, "tree.smod", 7, 7]])]);
  assert.deepEqual(rowsOf(fewer), [["c:pl:0:1", "mine"], ["c:pl:0:2", 4]]);
  assert.deepEqual([fewer.lost, fewer.changed, fewer.kept.map((k) => k.row), fewer.kept.map((k) => k.of)], [0, true, [1, 2], [3, 3]]);
  // A row put in before them: one more.
  const more = matched(was, [kind([[0, "a.smod", 1, 1], [1, "new.smod", 0, 0], [2, "b.smod", 2, 2], [3, "house.smod", 5, 6], [4, "tree.smod", 7, 7]])]);
  assert.deepEqual(rowsOf(more), [["c:pl:0:3", "mine"], ["c:pl:0:4", 4]]);
});

test("moved where it stands, it is its own row still, and its new place is what is kept", () => {
  const m = matched([kept(1, "house.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "house.smod", 50, 60]])]);
  assert.deepEqual(rowsOf(m), [["c:pl:0:1", "mine"]]);
  assert.deepEqual([m.changed, m.kept[0]!.at], [true, [50, 60, 0]]);
});

test("given another file where it stands, it is its own row still, and its new name is what is kept", () => {
  // The Content Browser's replace: the same row, the same place, as many rows as before.
  const m = matched([kept(1, "house.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "barn.smod", 5, 6]])]);
  assert.deepEqual([rowsOf(m), m.lost, m.changed, m.kept[0]!.name], [[["c:pl:0:1", "mine"]], 0, true, "barn.smod"]);
  // Another file and another place is another thing; so is another file when the rows are not as many as before.
  assert.equal(matched([kept(1, "house.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "barn.smod", 9, 9]])]).lost, 1);
  assert.equal(matched([kept(1, "house.smod", 5, 6)], [kind([[0, "a.smod", 1, 1], [1, "barn.smod", 5, 6], [2, "c.smod", 0, 0]])]).lost, 1);
});

test("its row taken out and the next thing of its name now on that row: the label does not go to that other thing", () => {
  // Three trees of one file in a row; the labelled one (row 1) is taken out, and the tree after it is row 1 now.
  const was = [kept(1, "tree.smod", 2, 2, { label: "The old oak", of: 3 })];
  const after = kind([[0, "tree.smod", 1, 1], [1, "tree.smod", 3, 3]]);
  const m = matched(was, [after]);
  assert.deepEqual([rowsOf(m), m.lost, m.changed], [[], 1, true]);
  assert.deepEqual(m.kept, [{ ...was[0]!, gone: true }], "kept, and marked as on the map no more");
  // The Undo of that: it is its own row again, and no longer gone.
  const back = matched(m.kept, [kind([[0, "tree.smod", 1, 1], [1, "tree.smod", 2, 2], [2, "tree.smod", 3, 3]])]);
  assert.deepEqual([rowsOf(back), back.lost, back.kept[0]!.gone], [[["c:pl:0:1", "The old oak"]], 0, false]);
  // A record that does not say how many rows its list had (an older one) is never moved by its name alone.
  assert.equal(matched([kept(1, "house.smod", 5, 6, { label: "x", of: 0 })], [kind([[0, "a.smod", 1, 1], [1, "house.smod", 50, 60]])]).lost, 1);
  // One kept with no place is its own row or nothing: a name alone is every thing of that name.
  const placeless: Kept = { ...kept(5, "tree.smod", 0, 0), at: null };
  assert.equal(matched([placeless], [after]).lost, 1);
});

test("a thing gone from the map and the thing now on its row are two entries the studio takes: one is marked gone", () => {
  // A (row 5) is taken out; B (row 6) is row 5 now. Both keep their labels, and only B holds row 5.
  const a = kept(5, "gate.smod", 1, 1, { label: "a", of: 7 }), b = kept(6, "wall.smod", 2, 2, { label: "b", of: 7 });
  const rows: [number, string, number, number][] = [[0, "x", 0, 0], [1, "x", 0, 1], [2, "x", 0, 2], [3, "x", 0, 3], [4, "x", 0, 4], [5, "wall.smod", 2, 2]];
  const m = matched([a, b], [kind(rows)]);
  assert.deepEqual(m.kept.map((k) => [k.row, k.label, k.gone]), [[5, "b", false], [5, "a", true]]);
  assert.equal(new Set(m.kept.filter((k) => !k.gone).map((k) => `${k.list}|${k.row}`)).size, 1, "no two things on the map say one row");
  // A label given to whatever stands on a gone thing's row is a new entry beside it, not a second holder of the row.
  const lone = matched([a], [kind(rows)]), k = kind(rows);
  const next = said(lone.kept, lone.by, [{ kind: k, i: 5 }], { label: "new" });
  assert.deepEqual(next.map((x) => [x.row, x.label, x.gone]), [[5, "a", true], [5, "new", false]]);
});

test("a thing the studio would refuse the whole record for is refused alone, with words", () => {
  const long = kind([[0, "n".repeat(THING_NAME_MOST + 1), 1, 1], [1, "n".repeat(THING_NAME_MOST), 1, 1]]);
  assert.match(notSaid(0, [{ kind: long, i: 0 }])!, /longer than 260 characters/);
  assert.equal(notSaid(0, [{ kind: long, i: 1 }]), null);
  assert.match(notSaid(KEPT_MOST, [{ kind: long, i: 1 }])!, /at most 200,000 things/);
  assert.equal(notSaid(KEPT_MOST - 1, [{ kind: long, i: 1 }]), null);
  // A kept thing whose row was renamed past the limit keeps its old name in the record, as gone: the rest is kept.
  const renamed = matched([kept(0, "n".repeat(THING_NAME_MOST + 1), 1, 1)], [long]);
  assert.deepEqual([renamed.lost, renamed.kept[0]!.gone, renamed.by.size], [1, true, 0]);
});

test("two of one file on one spot are two things: no row is two of them, and each takes the nearest by number", () => {
  const twins = kind([[0, "x.smod", 9, 9], [1, "rock.smod", 3, 3], [2, "rock.smod", 3, 3]]);
  const m = matched([kept(2, "rock.smod", 3, 3, { label: "first" }), kept(3, "rock.smod", 3, 3, { label: "second" })], [twins]);
  assert.deepEqual(rowsOf(m).sort(), [["c:pl:0:1", "second"], ["c:pl:0:2", "first"]]);
  // One that is its own row keeps it, though another kept thing would be nearer to it.
  const own = matched([kept(0, "rock.smod", 3, 3, { label: "moved up" }), kept(1, "rock.smod", 3, 3, { label: "stays" })], [twins]);
  assert.deepEqual(rowsOf(own).sort(), [["c:pl:0:1", "stays"], ["c:pl:0:2", "moved up"]]);
});

test("a thing whose row is gone, or whose kind the map no longer has, is not found: it is kept as it was, and counted", () => {
  const gone = kept(1, "house.smod", 5, 6), other = { ...kept(0, "x", 1, 1), list: "client:pl:7" };
  // Another file at another place is on its row now (the same place would be the thing itself, given another file).
  const m = matched([gone, other, kept(0, "a.smod", 1, 1)], [kind([[0, "a.smod", 1, 1], [1, "barn.smod", 8, 9]])]);
  assert.deepEqual(rowsOf(m), [["c:pl:0:0", "mine"]]);
  assert.equal(m.lost, 2);
  assert.deepEqual(m.kept.slice(1), [{ ...other, gone: true }, { ...gone, gone: true }], "marked gone and otherwise unchanged, after the ones found");
  const again = matched(m.kept, [kind([[0, "a.smod", 1, 1], [1, "barn.smod", 8, 9]])]);
  assert.deepEqual([again.kept, again.changed], [m.kept, false], "and in the same order each time, with nothing to keep anew");
  assert.equal(m.changed, true, "that it is gone is kept");
  // Its row comes back (an Undo of the delete): it is found again.
  assert.equal(matched(m.kept, [kind([[0, "a.smod", 1, 1], [1, "house.smod", 5, 6]])]).lost, 1);
});

test("saying a folder or a label of things adds them to the record, changes the ones in it, and drops one left with neither", () => {
  const k = kind([[0, "a.smod", 1, 1], [3, "b.smod", 2, 2]]);
  const one = said([], new Map(), [{ kind: k, i: 1 }], { label: "Gate house" });
  assert.deepEqual(one, [{ list: "client:pl:0", row: 3, name: "b.smod", at: [2, 2, 0], folder: null, label: "Gate house", of: 2, gone: false }]);
  const m = matched(one, [k]);
  const both = said(m.kept, m.by, [{ kind: k, i: 0 }, { kind: k, i: 1 }], { folder: 7 });
  assert.deepEqual(both.map((x) => [x.row, x.folder, x.label]), [[3, 7, "Gate house"], [0, 7, ""]]);
  const m2 = matched(both, [k]);
  assert.deepEqual(said(m2.kept, m2.by, [{ kind: k, i: 0 }, { kind: k, i: 1 }], { folder: null }).map((x) => [x.row, x.folder, x.label]), [[3, null, "Gate house"]]);
  assert.equal(keptOf(k, 0, undefined, {}), null);
  // One not found on the map is never dropped by what is said of others.
  const lost = kept(9, "gone.smod", 0, 0);
  assert.deepEqual(said([lost], new Map(), [{ kind: k, i: 0 }], { label: "x" })[0], lost);
});

test("a folder's name is trimmed, said once and not too long; a folder taken out leaves its things in none", () => {
  const two = folderAdded(folderAdded([], "  Village ") as { id: number; name: string }[], "Docks") as { id: number; name: string }[];
  assert.deepEqual(two, [{ id: 1, name: "Village" }, { id: 2, name: "Docks" }]);
  assert.deepEqual(folderAdded(two, " village"), { why: 'A folder named "village" is there already' });
  assert.deepEqual(folderAdded(two, "   "), { why: "Type the folder's name first" });
  assert.ok("why" in (folderAdded(two, "x".repeat(NAME_MOST + 1)) as object));
  assert.ok(Array.isArray(folderAdded(two, "x".repeat(NAME_MOST))));
  // A new folder never takes the number of one that was taken out while others stay.
  assert.deepEqual((folderAdded([{ id: 5, name: "a" }], "b") as { id: number }[])[1]!.id, 6);
  assert.deepEqual(folderNamed(two, 2, " Harbour "), [{ id: 1, name: "Village" }, { id: 2, name: "Harbour" }]);
  assert.deepEqual(folderNamed(two, 2, "docks"), [{ id: 1, name: "Village" }, { id: 2, name: "docks" }], "its own name in another case");
  assert.deepEqual(folderNamed(two, 2, "VILLAGE"), { why: 'A folder named "VILLAGE" is there already' });
  const things = [kept(0, "a", 1, 1, { folder: 1 }), kept(1, "b", 1, 1, { folder: 1, label: "named" }), kept(2, "c", 1, 1, { folder: 2 })];
  const out = folderRemoved(two, things, 1);
  assert.deepEqual(out.folders, [{ id: 2, name: "Docks" }]);
  assert.deepEqual(out.kept.map((x) => [x.row, x.folder, x.label]), [[1, null, "named"], [2, 2, ""]]);
});

test("a label is trimmed and not too long", () => {
  assert.equal(cleanLabel("  The mill "), "The mill");
  assert.equal(cleanLabel("   "), "");
  assert.ok(typeof cleanLabel("x".repeat(LABEL_MOST + 1)) !== "string");
  assert.equal(cleanLabel("é".repeat(LABEL_MOST)), "é".repeat(LABEL_MOST));
});

test("every thing of a large map kept in folders is found again after a row is taken out, without a walk for each", () => {
  const n = 100_000, things = Array.from({ length: n }, (_, i): [number, string, number, number] => [i, `m${i % 50}.smod`, i, i * 2]);
  const all = things.map(([row, name, x, z]) => kept(row, name, x, z, { folder: 1 }));
  const started = performance.now();
  const m = matched(all, [kind(things.slice(1).map(([row, name, x, z]) => [row - 1, name, x, z]))]);
  assert.deepEqual([m.by.size, m.lost, m.changed], [n - 1, 1, true]);
  assert.equal(m.by.get("c:pl:0:41")!.at![0], 42);
  assert.ok(performance.now() - started < 3_000, `took ${Math.round(performance.now() - started)} ms`);
});

test("a folder is a layer: hidden or locked as a whole, kept with its name, and its things follow their rows", async () => {
  const { folderSet, layersOf, NO_LAYERS, withLayer, lessLayer } = await import("../../src/features/servermap/outline.ts");
  const two = [{ id: 1, name: "Village" }, { id: 2, name: "Docks" }];
  const hid = folderSet(two, 2, { hidden: true });
  assert.deepEqual(hid, [{ id: 1, name: "Village" }, { id: 2, name: "Docks", hidden: true }]);
  const both = folderSet(hid, 2, { locked: true });
  assert.deepEqual(both[1], { id: 2, name: "Docks", hidden: true, locked: true });
  // A flag that is off is not kept: the folder is in the record as it was before folders were layers.
  assert.deepEqual(folderSet(both, 2, { hidden: false, locked: false }), two);
  assert.deepEqual(folderNamed(both, 2, "Harbour"), [{ id: 1, name: "Village" }, { id: 2, name: "Harbour", hidden: true, locked: true }], "a rename keeps the layer");

  // The things of a hidden folder, by where their rows are now: row 0 was taken out, so the kept row 2 is row 1.
  const m = matched([kept(2, "house.smod", 5, 6, { folder: 2 }), kept(3, "tree.smod", 7, 7, { folder: 1 }), kept(1, "rock.smod", 3, 3)], [kind([[0, "rock.smod", 3, 3], [1, "house.smod", 5, 6], [2, "tree.smod", 7, 7]])]);
  const layers = layersOf(folderSet(hid, 1, { locked: true }), m.by);
  assert.deepEqual([[...layers.hidden], [...layers.locked]], [["c:pl:0:1"], ["c:pl:0:2"]]);
  assert.equal(layersOf(two, m.by), NO_LAYERS, "no folder hides or locks: the one same answer");
  assert.equal(layersOf(hid, new Map()).hidden.size, 0, "a hidden folder with nothing in it hides nothing");

  // What the page hid itself and what the folders hide, together; and only the page's own is kept by it.
  const own = new Set(["c:pl:0:7"]);
  assert.equal(withLayer(own, NO_LAYERS.hidden), own);
  assert.deepEqual([...withLayer(own, layers.hidden)].sort(), ["c:pl:0:1", "c:pl:0:7"]);
  assert.deepEqual([...lessLayer(new Set(["c:pl:0:1", "c:pl:0:7"]), layers.hidden)], ["c:pl:0:7"]);
});

test("a snapshot is told from a save, and the page wires the layers and the snapshot", async () => {
  const { takeBackWhy } = await import("../../src/features/servermap/worldWords.ts");
  const half = { sha: "a", first: false, changes: [], more: 0 };
  assert.equal(takeBackWhy({ id: 2, at: 0, server: half, client: null }), null);
  assert.match(takeBackWhy({ id: 3, at: 0, server: half, client: half, name: "Before the bridge" })!, /snapshot is not a save/);
  const { readFileSync } = await import("node:fs");
  const page = readFileSync("src/features/servermap/MapPage.tsx", "utf8"), list = readFileSync("src/features/servermap/PlaceList.tsx", "utf8"), versions = readFileSync("src/features/servermap/VersionsDialog.tsx", "utf8");
  assert.match(page, /withLayer\(hiddenOwn, layered\.hidden\)/);
  assert.match(page, /setLayered\(outline\.layers\)/);
  assert.match(list, /outline\.setFolder\(layer\.id, \{ hidden: !layer\.hidden \}\)/);
  assert.match(list, /outline\.setFolder\(layer\.id, \{ locked: !layer\.locked \}\)/);
  assert.match(versions, /worldApi\.snapshot\(map, name\)/);
  assert.match(readFileSync("src-tauri/src/lib.rs", "utf8"), /world_snapshot,\s+commands::world_store::world_snapshot_name,/);
});
