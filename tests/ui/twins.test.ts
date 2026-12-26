// Open clients of one name are told apart by the folders above them, and one alone keeps its name.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renames, retitled, toldApart, type KeptName, type NamedClient } from "../../src/lib/legacy/twins.ts";

const sah = (id: number, folder: string, name = "Shaiya EP5"): NamedClient => ({ id, name, path: `${folder}\\${name}\\data.sah` });
const shown = (clients: NamedClient[]) => toldApart(clients.map((c) => ({ id: c.id, own: c.name, path: c.path })));

test("a client alone under its name keeps the name", () => {
  const names = shown([sah(1, "D:\\games\\one"), sah(2, "D:\\games\\two", "Shaiya EP6")]);
  assert.equal(names.get(1), "Shaiya EP5");
  assert.equal(names.get(2), "Shaiya EP6");
});

test("two of one name take the folder above each", () => {
  const names = shown([sah(1, "D:\\games\\one"), sah(2, "D:\\games\\two")]);
  assert.equal(names.get(1), "Shaiya EP5 (one)");
  assert.equal(names.get(2), "Shaiya EP5 (two)");
});

test("the same folder above them: one more, until they differ, for all of them alike", () => {
  const names = shown([sah(1, "D:\\live\\clients"), sah(2, "D:\\backup\\clients"), sah(3, "E:\\old\\clients")]);
  assert.deepEqual([names.get(1), names.get(2), names.get(3)], ["Shaiya EP5 (live\\clients)", "Shaiya EP5 (backup\\clients)", "Shaiya EP5 (old\\clients)"]);
});

test("names that differ only in case are one name, and folders that differ only in case do not tell apart", () => {
  const names = shown([
    { id: 1, name: "shaiya ep5", path: "D:\\A\\x\\shaiya ep5\\data.sah" },
    { id: 2, name: "Shaiya EP5", path: "D:\\B\\X\\Shaiya EP5\\data.sah" },
  ]);
  assert.equal(names.get(1), "shaiya ep5 (A\\x)");
  assert.equal(names.get(2), "Shaiya EP5 (B\\X)");
});

test("nothing above them to tell: the whole path", () => {
  const names = shown([
    { id: 1, name: "EP5", path: "C:\\EP5\\data.sah" },
    { id: 2, name: "EP5", path: "D:\\EP5\\data.sah" },
  ]);
  assert.equal(names.get(1), "EP5 (C:)");
  assert.equal(names.get(2), "EP5 (D:)");
  const bare = shown([
    { id: 1, name: "EP5", path: "EP5\\data.sah" },
    { id: 2, name: "EP5", path: "EP5/data.sah" },
  ]);
  assert.equal(bare.get(1), "EP5 (EP5\\data.sah)");
});

test("an extracted folder's name is its last two folders, and the ones above tell two apart", () => {
  const folder = (id: number, up: string): NamedClient => ({ id, name: "Extracted · Data", path: `${up}\\Extracted\\Data` });
  const names = shown([folder(1, "D:\\a"), folder(2, "D:\\b")]);
  assert.equal(names.get(1), "Extracted · Data (a)");
  assert.equal(names.get(2), "Extracted · Data (b)");
});

test("a twin opened renames both, a twin closed gives the other its own name back, and nothing changes twice", () => {
  const kept = new Map<number, KeptName>();
  const one = sah(1, "D:\\games\\one");
  assert.equal(renames([one], kept).size, 0);

  const both = [one, sah(2, "D:\\games\\two")];
  const first = renames(both, kept);
  assert.deepEqual(first.get(1), { was: "Shaiya EP5", now: "Shaiya EP5 (one)" });
  assert.deepEqual(first.get(2), { was: "Shaiya EP5", now: "Shaiya EP5 (two)" });

  const named = both.map((c) => ({ ...c, name: first.get(c.id)!.now }));
  assert.equal(renames(named, kept).size, 0, "the names given are not taken for folder names and marked again");

  // The studio's own part sends the first one's facts anew, with its folder's name: it is marked again.
  const anew = [{ ...named[0], name: "Shaiya EP5" }, named[1]];
  assert.deepEqual([...renames(anew, kept)], [[1, { was: "Shaiya EP5", now: "Shaiya EP5 (one)" }]]);

  const alone = renames([named[0]], kept);
  assert.deepEqual(alone.get(1), { was: "Shaiya EP5 (one)", now: "Shaiya EP5" });
  assert.equal(kept.has(2), false);
});

test("a tab is retitled only where its title starts with its client's name", () => {
  assert.equal(retitled("Shaiya EP5 · Item.SData", "Shaiya EP5", "Shaiya EP5 (one)"), "Shaiya EP5 (one) · Item.SData");
  assert.equal(retitled("Shaiya EP5 (one) · data.sah", "Shaiya EP5 (one)", "Shaiya EP5"), "Shaiya EP5 · data.sah");
  assert.equal(retitled("Shaiya EP55 · Item.SData", "Shaiya EP5", "Shaiya EP5 (one)"), "Shaiya EP55 · Item.SData");
  assert.equal(retitled("Settings", "Shaiya EP5", "Shaiya EP5 (one)"), "Settings");
  assert.equal(retitled("Extracted · Data", "Extracted · Data", "Extracted · Data (a)"), "Extracted · Data (a)");
});
