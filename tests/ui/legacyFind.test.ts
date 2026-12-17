// The Client folder finds in the whole client, filters by type and sorts its columns.
import { test } from "node:test";
import assert from "node:assert/strict";
import { findable, findIn, folderOf, nextOrder, ofType, sortItems, whereOf, type Order } from "../../src/features/legacy/find.ts";
import { itemsOf, keyOf, type Item } from "../../src/features/legacy/tree.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";

const node = (name: string, parent: number | null, folders: number, files: number, first: number): FolderNode => ({ name, parent, nameBytes: null, folders, files, first });
// Data: readme.txt; Data\Effect: Fire.eft; Data\Effect\DDS: three files; Data\world: two files, one named as one in DDS;
// Data\sound: empty.
const NODES = [node("Data", null, 3, 1, 0), node("Effect", 0, 1, 1, 1), node("DDS", 1, 0, 3, 2), node("world", 0, 0, 2, 5), node("sound", 0, 0, 0, 7)];
const row = (index: number, name: string, offset: number, size: number, formatId = "legacy-texture"): ClientRow => ({
  index, name, nameBytes: null, size, offset, extension: (name.split(".").pop() ?? "").toLowerCase(), formatId, category: "texture", mark: null,
});
const LISTS: ClientRow[][] = [
  [row(0, "readme.txt", 0, 5, "text")],
  [row(1, "Fire.eft", 0x10, 300, "legacy-effect")],
  [row(2, "fire_r2.dds", 0x200, 0xf000), row(3, "b.dds", 0x1_0000_0000, 1), row(4, "FireA02.dds", 0x1_0000_0010, 7)],
  [row(5, "b.dds", 0x20, 7), row(6, "2.wld", 0x40, 0x9000, "legacy-world")],
  [],
];
const ALL = findable(NODES, LISTS);
const keys = (items: Item[]) => items.map(keyOf);

test("a find looks in every folder, not only the open one, in any case", () => {
  assert.deepEqual(keys(findIn(ALL, "fire")), ["f1", "f2", "f4"]);
  assert.deepEqual(keys(findIn(ALL, "FIRE")), ["f1", "f2", "f4"]);
  // A folder's name finds it and what it holds, as the archive browser's "Filter by name or folder" does.
  assert.deepEqual(keys(findIn(ALL, "dds")), ["d2", "f2", "f3", "f4", "f5"]);
  assert.deepEqual(keys(findIn(ALL, "  World ")), ["d3", "f5", "f6"]);
  assert.deepEqual(keys(findIn(ALL, "effect\\dds\\b")), ["f3"]);
  assert.deepEqual(keys(findIn(ALL, "nothing")), []);
});

test("each result names its folder, and Show in its folder goes to that folder", () => {
  assert.deepEqual(findIn(ALL, "fire").map((i) => whereOf(NODES, i)), [1, 2, 2]);
  assert.deepEqual(findIn(ALL, "b.dds").map((i) => whereOf(NODES, i)), [2, 3]);
  // A found folder's folder is the one it is in.
  assert.deepEqual(findIn(ALL, "dds").map((i) => whereOf(NODES, i)), [1, 2, 2, 2, 3]);
  assert.equal(whereOf(NODES, { kind: "d", node: 3 }), 0);
  assert.equal(whereOf(NODES, { kind: "f", row: LISTS[0]![0]! }), 0);
  // The first and last entry of a folder are its own; an empty folder claims none; an entry past the last is in none.
  assert.deepEqual([0, 1, 2, 4, 5, 6].map((i) => folderOf(NODES, i)), [0, 1, 2, 2, 3, 3]);
  assert.equal(folderOf(NODES, 7), -1);
});

test("a found row opens its own entry, never another of the same name", () => {
  const found = findIn(ALL, "b.dds");
  assert.deepEqual(found.map((i) => (i.kind === "f" ? i.row.index : -1)), [3, 5]);
  for (const order of [{ key: null, descending: false }, { key: "size", descending: true }, { key: "offset", descending: false }] as Order[]) {
    for (const item of sortItems(NODES, found, order)) {
      assert.ok(item.kind === "f");
      // The row the list shows for that entry in its own folder, the very same one (index, name, offset).
      assert.equal(item.row, LISTS[whereOf(NODES, item)]!.find((r) => r.index === item.row.index));
    }
  }
});

test("each column sorts up, then down at the next click, folders first both ways", () => {
  const every = findIn(ALL, "data");
  assert.deepEqual(keys(every), ["d1", "d2", "d3", "d4", "f0", "f1", "f2", "f3", "f4", "f5", "f6"]);
  const up = ["d2", "d1", "d4", "d3"];
  const down = ["d3", "d4", "d1", "d2"];
  const by = (key: Order["key"], descending: boolean) => keys(sortItems(NODES, every, { key, descending }));
  assert.deepEqual(by(null, false), keys(every));
  assert.deepEqual(by("name", false), [...up, "f6", "f3", "f5", "f1", "f2", "f4", "f0"]);
  assert.deepEqual(by("name", true), [...down, "f0", "f4", "f2", "f1", "f3", "f5", "f6"]);
  assert.deepEqual(by("type", false), [...up, "f3", "f5", "f2", "f4", "f1", "f0", "f6"]);
  assert.deepEqual(by("type", true), [...down, "f6", "f0", "f1", "f4", "f2", "f3", "f5"]);
  assert.deepEqual(by("size", false), [...up, "f3", "f0", "f5", "f4", "f1", "f6", "f2"]);
  assert.deepEqual(by("size", true), [...down, "f2", "f6", "f1", "f4", "f5", "f0", "f3"]);
  // Past 4 GiB too.
  assert.deepEqual(by("offset", false), [...up, "f0", "f1", "f5", "f6", "f2", "f3", "f4"]);
  assert.deepEqual(by("offset", true), [...down, "f4", "f3", "f2", "f6", "f5", "f1", "f0"]);
  // The same order sorts any folder's own items: it holds when another folder opens.
  assert.deepEqual(keys(sortItems(NODES, itemsOf(NODES, 0, LISTS[0]!), { key: "name", descending: true })), ["d3", "d4", "d1", "f0"]);
  assert.deepEqual(keys(sortItems(NODES, itemsOf(NODES, 2, LISTS[2]!), { key: "size", descending: false })), ["f3", "f4", "f2"]);
});

test("a click on a column sorts up first, then down, then up; another column starts up", () => {
  const none: Order = { key: null, descending: false };
  const name = nextOrder(none, "name");
  assert.deepEqual(name, { key: "name", descending: false });
  assert.deepEqual(nextOrder(name, "name"), { key: "name", descending: true });
  assert.deepEqual(nextOrder(nextOrder(name, "name"), "name"), { key: "name", descending: false });
  assert.deepEqual(nextOrder(nextOrder(name, "name"), "offset"), { key: "offset", descending: false });
});

test("the type filter keeps a file of its extension or of one of its formats", () => {
  const dds = LISTS[2]![0]!;
  const any = { extension: null, formats: null };
  assert.ok(ofType(dds, any));
  assert.ok(ofType(dds, { extension: "dds", formats: null }));
  assert.ok(ofType(dds, { extension: "DDS", formats: null }));
  assert.ok(!ofType(dds, { extension: "txt", formats: null }));
  assert.ok(ofType(dds, { extension: null, formats: ["legacy-effect", "legacy-texture"] }));
  assert.ok(!ofType(dds, { extension: null, formats: ["text"] }));
});

test("find and sort over 50,000 files in 451 folders take well under a second", () => {
  const FOLDERS = 451, FILES = 50_000, per = Math.ceil(FILES / (FOLDERS - 1));
  const nodes = [node("Data", null, FOLDERS - 1, 0, 0)];
  const lists: ClientRow[][] = [[]];
  for (let f = 1, next = 0; f < FOLDERS; f++) {
    const rows = Array.from({ length: Math.min(per, FILES - next) }, (_, k) => row(next + k, `Obj_${(next + k) * 7919 % FILES}.${["dds", "3dc", "wav", "txt"][k % 4]}`, (next + k) * 4096, ((next + k) * 104_729) % 1_000_003));
    nodes.push(node(`Folder${f}`, 0, 0, rows.length, next));
    lists.push(rows);
    next += rows.length;
  }
  const time = (what: string, run: () => unknown) => {
    const start = performance.now();
    run();
    const ms = performance.now() - start;
    console.log(`${what}: ${ms.toFixed(1)} ms`);
    assert.ok(ms < 1000, `${what} took ${ms} ms`);
  };
  let all: ReturnType<typeof findable> = [];
  time("index 50,000 files for a find", () => (all = findable(nodes, lists)));
  assert.equal(all.length, FILES + FOLDERS - 1);
  time("find a rare name", () => findIn(all, "obj_4999."));
  let many: Item[] = [];
  time("find a common text", () => (many = findIn(all, "1")));
  assert.ok(many.length > 20_000);
  const every = findIn(all, "data");
  for (const key of ["name", "type", "size", "offset"] as const)
    for (const descending of [false, true]) time(`sort 50,450 items by ${key}${descending ? ", down" : ""}`, () => sortItems(nodes, every, { key, descending }));
});
