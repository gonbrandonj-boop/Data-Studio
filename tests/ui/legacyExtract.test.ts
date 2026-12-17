import { test } from "node:test";
import assert from "node:assert/strict";
import { chosenOf, firstChoice, leftOutText, localStamp, progressText, scopeText } from "../../src/features/legacy/extract.ts";
import { itemsOf, type Selection } from "../../src/features/legacy/tree.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";

const node = (name: string, parent: number | null, folders: number, files: number, first: number): FolderNode => ({ name, parent, nameBytes: null, folders, files, first });
// Data: readme.txt; Data\Effect\DDS: three files; Data\world: two files.
const NODES = [node("Data", null, 2, 1, 0), node("Effect", 0, 1, 0, 1), node("DDS", 1, 0, 3, 1), node("world", 0, 0, 2, 4)];
const row = (index: number, name: string): ClientRow => ({
  index, name, nameBytes: null, size: 4, offset: index * 4, extension: "dds", formatId: "legacy-texture", category: "texture", mark: null,
});
const ITEMS = itemsOf(NODES, 0, [row(0, "readme.txt")]);
const pick = (...keys: string[]): Selection => ({ keys: new Set(keys), anchor: 0 });

test("the selected folders and files go to the extraction apart, in the list's order", () => {
  assert.deepEqual(chosenOf(ITEMS, pick("f0", "d3", "d1")), { files: [0], folders: [1, 3] });
  assert.deepEqual(chosenOf(ITEMS, pick()), { files: [], folders: [] });
  assert.deepEqual(chosenOf(itemsOf(NODES, 2, [row(1, "a.dds"), row(2, "b.dds")]), pick("f2")), { files: [2], folders: [] });
});

test("the dialog starts with what is selected, or all, and Decrypt SData off", () => {
  assert.deepEqual(firstChoice({ files: [], folders: [] }), { scope: "all", decrypt: false });
  assert.deepEqual(firstChoice({ files: [0], folders: [] }), { scope: "selected", decrypt: false });
  assert.deepEqual(firstChoice({ files: [], folders: [3] }), { scope: "selected", decrypt: false });
});

test("what is extracted is said in words", () => {
  assert.equal(scopeText({ files: [0], folders: [] }), "1 file");
  assert.equal(scopeText({ files: [0, 4], folders: [1] }), "2 files and 1 folder with all it holds");
  assert.equal(scopeText({ files: [], folders: [1, 3] }), "2 folders with all they hold");
});

test("progress counts the files gone through, in thousands too", () => {
  assert.equal(progressText(undefined), "Starting…");
  assert.equal(progressText({ done: 0, total: 0 }), "Starting…");
  assert.equal(progressText({ done: 1234, total: 24633 }), "1,234 of 24,633 files (5%)");
  assert.equal(progressText({ done: 24633, total: 24633 }), "24,633 of 24,633 files (100%)");
});

test("the copies left out are named, the first five", () => {
  assert.equal(leftOutText([]), null);
  assert.equal(
    leftOutText(["world\\dungeon\\A.dg"]),
    "Left out, as the game reads a later copy of the same path: world\\dungeon\\A.dg",
  );
  const many = ["a", "b", "c", "d", "e", "f", "g"].map((n) => `${n}.dg`);
  assert.equal(leftOutText(many), "Left out, as the game reads a later copy of the same path: a.dg, b.dg, c.dg, d.dg, e.dg and 2 more");
});

test("the folder is named by the local date and time, with dots between hours, minutes and seconds", () => {
  assert.equal(localStamp(new Date(2026, 11, 11, 14, 5, 33)), "2026-12-11 14.05.33");
  assert.equal(localStamp(new Date(2027, 0, 2, 3, 4, 5)), "2027-01-02 03.04.05");
});
