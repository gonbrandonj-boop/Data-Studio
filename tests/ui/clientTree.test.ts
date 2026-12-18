import { test } from "node:test";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { all, click, hex, noViewer, totalsOf, itemsOf, keyOf, parentOf, pathText, pathTo, statusOf, type Selection } from "../../src/features/legacy/tree.ts";
import { assetTitle, clientPath, clientPaths, clientTitle } from "../../src/features/legacy/clients.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";

const node = (name: string, parent: number | null, folders: number, files: number, first: number): FolderNode => ({ name, parent, nameBytes: null, folders, files, first });
// Data: readme.txt; Data\Effect\DDS: three files; Data\world: two files.
const NODES = [node("Data", null, 2, 1, 0), node("Effect", 0, 1, 0, 1), node("DDS", 1, 0, 3, 1), node("world", 0, 0, 2, 4)];
const row = (index: number, name: string, offset: number, size: number): ClientRow => ({
  index, name, nameBytes: null, size, offset, extension: name.split(".").pop() ?? "", formatId: "legacy-texture", category: "texture", mark: null,
});
const ROOT_FILES = [row(0, "readme.txt", 0, 5)];
const DDS = [row(1, "fire_r2.dds", 5, 0xf000), row(2, "b.dds", 0x1_0000_0000, 1), row(3, "FireA02.dds", 0x1_0000_0010, 7)];
const none: Selection = { keys: new Set(), anchor: null };

test("offsets and sizes show in hex as the old tools show them, past 4 GiB too", () => {
  assert.equal(hex(0), "0x00000000");
  assert.equal(hex(0x1a2b), "0x00001A2B");
  assert.equal(hex(2 ** 32 + 16), "0x100000010");
  assert.equal(hex(4_604_767_339), "0x112772C6B");
});

test("the open folder lists its folders first, then its files", () => {
  assert.deepEqual(itemsOf(NODES, 0, ROOT_FILES).map(keyOf), ["d1", "d3", "f0"]);
  assert.deepEqual(itemsOf(NODES, 2, DDS).map(keyOf), ["f1", "f2", "f3"]);
  assert.deepEqual(itemsOf(NODES, 1, []).map(keyOf), ["d2"]);
});

test("Backspace goes up one folder, and Data stays", () => {
  assert.equal(parentOf(NODES, 2), 1);
  assert.equal(parentOf(NODES, 1), 0);
  assert.equal(parentOf(NODES, 0), 0);
});

test("the path names each folder from Data down", () => {
  assert.deepEqual(pathTo(NODES, 2), [0, 1, 2]);
  assert.equal(pathText(NODES, 2), "Data\\Effect\\DDS");
  assert.equal(pathText(NODES, 0), "Data");
});

test("a click selects one item, Ctrl adds or takes one away, Shift selects from the anchor", () => {
  const items = itemsOf(NODES, 0, ROOT_FILES);
  const one = click(none, items, 1, false, false);
  assert.deepEqual(one, { keys: new Set(["d3"]), anchor: 1 });
  const two = click(one, items, 2, true, false);
  assert.deepEqual(two, { keys: new Set(["d3", "f0"]), anchor: 2 });
  assert.deepEqual(click(two, items, 1, true, false), { keys: new Set(["f0"]), anchor: 1 });
  assert.deepEqual(click(one, items, 0, false, false).keys, new Set(["d1"]));
  // Shift: the anchor stays, the range replaces the selection; with Ctrl it is added.
  assert.deepEqual(click({ keys: new Set(["f0"]), anchor: 0 }, items, 2, false, true), { keys: new Set(["d1", "d3", "f0"]), anchor: 0 });
  assert.deepEqual(click({ keys: new Set(["d1"]), anchor: 2 }, items, 1, false, true), { keys: new Set(["d3", "f0"]), anchor: 2 });
  assert.deepEqual(click({ keys: new Set(["d1"]), anchor: 2 }, items, 1, true, true).keys, new Set(["d1", "d3", "f0"]));
  // Shift with no anchor yet: as a click.
  assert.deepEqual(click(none, items, 1, false, true), { keys: new Set(["d3"]), anchor: 1 });
});

test("Ctrl+A selects every item of the open folder", () => {
  assert.deepEqual(all(itemsOf(NODES, 0, ROOT_FILES)), { keys: new Set(["d1", "d3", "f0"]), anchor: 0 });
  assert.deepEqual(all([]), none);
});

test("the status line gives a file's offset and size in hex, and counts the rest", () => {
  const items = itemsOf(NODES, 2, DDS);
  assert.equal(statusOf(NODES, 2, items, none), "Data\\Effect\\DDS · 0 folders, 3 files");
  assert.equal(statusOf(NODES, 2, items, { keys: new Set(["f1"]), anchor: 0 }), "fire_r2.dds · offset 0x00000005 · size 0x0000F000 (61,440 bytes)");
  assert.equal(statusOf(NODES, 2, items, { keys: new Set(["f2"]), anchor: 1 }), "b.dds · offset 0x100000000 · size 0x00000001 (1 byte)");
  const marked = itemsOf(NODES, 2, [{ ...DDS[0]!, mark: "the game reads FireA02.dds for this name" }]);
  assert.equal(
    statusOf(NODES, 2, marked, { keys: new Set(["f1"]), anchor: 0 }),
    "fire_r2.dds · offset 0x00000005 · size 0x0000F000 (61,440 bytes) · the game reads FireA02.dds for this name",
  );
  assert.equal(statusOf(NODES, 2, items, all(items)), "3 selected: 3 files, 0x0000F008 bytes (61,448)");
  // Row 79: a file of an extracted folder has no offset to show.
  assert.equal(statusOf(NODES, 2, items, { keys: new Set(["f1"]), anchor: 0 }, false), "fire_r2.dds · size 0x0000F000 (61,440 bytes)");
  assert.match(readFileSync(new URL("../../src/features/legacy/ClientTree.tsx", import.meta.url), "utf8"), /statusOf\(nodes, folder, items, sel, !archive\.client\?\.folder\)/);
  const root = itemsOf(NODES, 0, ROOT_FILES);
  assert.equal(statusOf(NODES, 0, root, { keys: new Set(["d1"]), anchor: 0 }), "Effect · 1 folder, 0 files");
  assert.equal(statusOf(NODES, 0, root, all(root)), "3 selected: 2 folders, 1 file, 0x00000005 bytes (5)");
});

test("a dropped data.sah or data.saf is a client to open", () => {
  assert.equal(clientPath(["C:\\a\\Item.SData", "C:\\EP8\\data.saf"]), "C:\\EP8\\data.saf");
  assert.equal(clientPath(["C:\\EP4\\DATA.SAH"]), "C:\\EP4\\DATA.SAH");
  assert.equal(clientPath(["C:\\a\\item.txt", "C:\\a\\notes.sahx"]), null);
  assert.equal(clientTitle("C:\\Clients\\EP8\\data.sah"), "EP8 · data.sah");
  assert.equal(clientTitle("data.sah"), "data.sah");
});

test("a folder's number is the files in it and in all its folders", () => {
  assert.deepEqual(totalsOf(NODES), [6, 3, 3, 2]);
  assert.deepEqual(totalsOf([]), []);
});

test("a file no viewer opens says so; one with a viewer says nothing", () => {
  assert.equal(noViewer("Cash.SData", undefined), "No viewer opens Cash.SData yet; the inspector beside the list shows its bytes.");
  assert.equal(noViewer("fire.dds", "Double-click to open in the texture editor"), null);
});

test("an old client's editor tab names its client", () => {
  assert.equal(assetTitle("EP8", "data/Effect/DDS/fire_r2.dds".replaceAll("/", String.fromCharCode(92))), "EP8 · fire_r2.dds");
  assert.equal(assetTitle(undefined, "Item/icon.dds".replaceAll("/", String.fromCharCode(92))), "icon.dds");
});

test("a drop of several clients opens each once, one per folder", () => {
  const p = (s: string) => s.replaceAll("/", String.fromCharCode(92));
  assert.deepEqual(clientPaths([p("C:/EP4/data.sah"), p("C:/EP4/data.saf"), p("C:/EP5/DATA.SAF"), p("C:/x/Item.SData")]), [p("C:/EP4/data.sah"), p("C:/EP5/DATA.SAF")]);
  assert.deepEqual(clientPaths([p("C:/ep4/data.saf"), p("C:/EP4/data.sah")]), [p("C:/ep4/data.saf")]);
  assert.deepEqual(clientPaths([p("C:/a/item.txt")]), []);
});

test("a data.spk's header names it, says it is read only, and shows no version of its own", () => {
  const tree = readFileSync(new URL("../../src/features/legacy/ClientTree.tsx", import.meta.url), "utf8");
  assert.match(tree, /\{spk \? "data\.spk" : "data\.sah"\}/);
  assert.match(tree, /\{!spk && <span[^>]*>Version/);
  assert.match(tree, /<Badge title=\{SPK_HELD\}>Read only<\/Badge>/);
  assert.match(tree, /\{spk \? SPK_HELD : HELD\}/);
});
