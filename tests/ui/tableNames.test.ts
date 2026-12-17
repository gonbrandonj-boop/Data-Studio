import assert from "node:assert/strict";
import { test } from "node:test";
import { fileTabTitle, listTitle } from "../../src/lib/tableNames.ts";
test("a second open file of the same name has its folder behind it", () => {
  const copy = "D:\\v68\\copies\\01.ITM";
  assert.equal(fileTabTitle("01.ITM", copy, []), "01.ITM");
  assert.equal(fileTabTitle("01.ITM", copy, ["Home", "02.ITM"]), "01.ITM");
  assert.equal(fileTabTitle("01.ITM", copy, ["01.ITM"]), "01.ITM (copies)");
  assert.equal(fileTabTitle("01.itm", "D:\\v68\\copies\\01.itm", ["01.ITM"]), "01.itm (copies)", "Windows names have no case");
});

test("a server map's lists have plain names, other tables' lists keep theirs", () => {
  const lists = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas", "objects"];
  for (const id of ["vGAM", "vWAL", "vMAP"]) assert.deepEqual(lists.map((l) => listTitle(id, l)), ["Monster areas", "NPCs", "Portals", "Respawn areas", "Ladders", "Named areas", "Other objects"]);
  assert.deepEqual(["monsters", "points", "boxes", "ServerMap"].map((l) => listTitle("vGAM", l)), ["Monsters", "Points", "Boxes", "Server map"]);
  assert.equal(listTitle("NPCQ", "npcs"), "npcs");
  assert.equal(listTitle("MONS", "monsters"), "monsters");
  assert.equal(listTitle("vGAM", "constructor"), "constructor");
});
