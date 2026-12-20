// Prefabs (stamps/prefab.ts): what a stamp needs of the client and whether the client has it, and the groups of
// placements standing together on a map.
import assert from "node:assert/strict";
import { test } from "node:test";
import { checked, checkedWords, groupsOf, groupWords, guessOf, needsOf, needsWords, PREFAB_KINDS, type Thing } from "../../src/features/servermap/stamps/prefab.ts";
import type { Body } from "../../src/features/servermap/stamps/stampRows.ts";

const body: Body = {
  client: [
    { layer: "place", list: 0, name: "House01.SMOD", values: {} },
    { layer: "place", list: 0, name: "house01.smod", values: {} },
    { layer: "place", list: 1, name: "well.smod", values: {} },
    { layer: "place", list: 2, name: "oak.smod", values: {} },
    { layer: "objects", list: -1, name: "ladder.smod", values: {} },
    { layer: "sounds", list: -1, name: "wind.wav", values: {} },
    { layer: "effects", list: -1, name: "12", values: {} },
    { layer: "effects", list: -1, name: "3", values: {} },
    { layer: "portals", list: -1, name: "", values: {} },
  ],
  server: [
    { list: "monster_areas", fields: {}, nested: { key: "monsters", rows: [{ mob_id: "40", count: "3" }, { mob_id: "7", count: "1" }, { mob_id: "40", count: "2" }] } },
    { list: "npcs", fields: { type: "1", id: "22" }, nested: null },
    { list: "portals", fields: {}, nested: null },
  ],
};

test("a stamp's needs are the files its rows name, once each, and the server's monsters and NPCs", () => {
  const n = needsOf(body);
  assert.deepEqual(n.files.map((f) => [f.kind, f.name, f.rows, f.folder]), [
    ["buildings", "House01.SMOD", 2, "Entity\\Building"],
    ["shapes", "well.smod", 1, "Entity\\Shape"],
    ["trees", "oak.smod", 1, "Entity\\Tree"],
    ["objects", "ladder.smod", 1, "Entity\\Object"],
    ["sounds", "wind.wav", 1, "Sound\\Back"],
  ]);
  assert.deepEqual(n.sequences, [3, 12]);
  assert.deepEqual(n.monsters, [7, 40]);
  assert.deepEqual(n.npcs, ["1:22"]);
  assert.equal(needsWords(n), "5 files of the client (1 building, 1 shape, 1 tree, 1 object, 1 sound), 2 effect sequences, 2 monsters, 1 NPC");
  assert.equal(needsWords(needsOf({ client: [], server: [{ list: "portals", fields: {}, nested: null }] })), "nothing of the client: its rows name no file");
});

test("the check says which files the client lacks, and counts none missing that it could not look for", () => {
  const n = needsOf(body);
  const has = new Map([["buildings", new Set(["house01.smod"])], ["shapes", new Set<string>()], ["trees", new Set(["oak.smod"])], ["objects", new Set(["ladder.smod"])], ["sounds", new Set(["wind.wav"])]]);
  const c = checked(n, has);
  assert.deepEqual([c.missing.map((m) => m.name), c.unread], [["well.smod"], 0]);
  assert.equal(checkedWords(n, c), "1 of its 5 files is not in this client: well.smod. Put down, those rows draw nothing.");
  has.set("shapes", new Set(["well.smod"]));
  assert.equal(checkedWords(n, checked(n, has)), "All 5 of its files are in this client.");
  has.delete("sounds");
  const part = checked(n, has);
  assert.deepEqual([part.missing.length, part.unread], [0, 1]);
  assert.equal(checkedWords(n, part), "4 of its 5 files are in this client; the others' folders were not read.");
  assert.equal(checkedWords(needsOf({ client: [], server: [] }), { missing: [], unread: 0 }), "");
});

test("things standing together are one group: a street of houses, not each house, and not the trees far off", () => {
  const t = (layer: string, row: number, x: number, z: number, kind: string): Thing => ({ layer, row, x, z, kind });
  const street = Array.from({ length: 8 }, (_, i) => t("pl:0", i, 100 + i * 18, 200, "buildings"));
  const well = t("pl:1", 0, 150, 210, "shapes");
  const wood = Array.from({ length: 12 }, (_, i) => t("pl:2", i, 900 + (i % 4) * 10, 900 + Math.floor(i / 4) * 10, "trees"));
  const alone = t("pl:0", 99, 500, 500, "buildings");
  const groups = groupsOf([...street, well, ...wood, alone], 20, 3);
  assert.equal(groups.length, 2);
  assert.deepEqual(groups.map((g) => [g.things.length, g.guess]), [[12, "Forest cluster"], [9, "Village"]]);
  // The first and the last house are 126 apart, each within reach only of its neighbour: one group all the same.
  assert.ok(groups[1]!.things.some((x) => x.row === 0 && x.layer === "pl:0") && groups[1]!.things.some((x) => x.row === 7));
  assert.deepEqual(groups[1]!.counts, { buildings: 8, shapes: 1 });
  assert.ok(Math.abs(groups[1]!.x - (street.reduce((n, s) => n + s.x, 0) + 150) / 9) < 1e-9 && groups[1]!.radius > 60);
  assert.equal(groupWords(groups[1]!), `Village? 9 rows (8 buildings, 1 shape), ${Math.round(groups[1]!.radius * 2)} across, at ${Math.round(groups[1]!.x)}, ${Math.round(groups[1]!.z)}`);
  // A shorter reach parts the street; a larger least leaves the small ones out; too large a group is no piece of a map.
  assert.equal(groupsOf(street, 10, 2).length, 0);
  assert.equal(groupsOf([...street, well, ...wood], 20, 10).length, 1);
  assert.equal(groupsOf([...street, well, ...wood], 20, 3, 10).length, 1, "at most 10 things: the wood of 12 is left out");
  assert.deepEqual(groupsOf([], 20, 3), []);
});

test("what a group looks like is told from what it is made of", () => {
  assert.equal(guessOf({ trees: 5, grass: 9, shapes: 2 }), "Forest cluster");
  assert.equal(guessOf({ buildings: 6, shapes: 20 }), "Village");
  assert.equal(guessOf({ buildings: 2, shapes: 4 }), "Camp");
  assert.equal(guessOf({ dungeon: 9, shapes: 3 }), "Dungeon room");
  assert.ok(PREFAB_KINDS.includes("Marketplace") && PREFAB_KINDS.includes("Defensive wall") && PREFAB_KINDS.includes("Castle"));
});
