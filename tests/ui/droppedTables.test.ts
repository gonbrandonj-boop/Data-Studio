import { test } from "node:test";
import assert from "node:assert/strict";
import { droppedTables } from "../../src/lib/droppedTables.ts";

test("only table files open by dropping them", () => {
  const dropped = droppedTables(["C:\\a b\\Item.SData", "C:\\x\\Item.SData.bak", "C:\\folder.sdata\\notes"]);
  assert.deepEqual(dropped, { tables: ["C:\\a b\\Item.SData"], names: ["Item.SData"], others: ["Item.SData.bak", "notes"] });
});

test("the old client's character files open, and the one no client reads does not", () => {
  const { names, others } = droppedTables(["C:/x/01.ITM", "C:/x/humf_upper.mlt", "C:/x/humf_action.ALT", "C:/x/Wing.MON", "C:/x/humf.MLX"]);
  assert.deepEqual(names, ["01.ITM", "humf_upper.mlt", "humf_action.ALT", "Wing.MON"]);
  assert.deepEqual(others, ["humf.MLX"]);
});

test("a server map opens by dropping it", () => {
  const { names, others } = droppedTables(["D:/game/content/server/Data/Map/2.svmap", "C:/x/Map.SVMAP", "C:/x/2.svmap.bak"]);
  assert.deepEqual(names, ["2.svmap", "Map.SVMAP"]);
  assert.deepEqual(others, ["2.svmap.bak"]);
});

test("a text file opens before the data file dropped with it", () => {
  const names = ["DBItemData.SData", "Text.SData", "DBItemText_GER.SData", "NpcQuest.SData", "NpcQuestTrans_USA.SData"];
  assert.deepEqual(droppedTables(names.map((n) => "C:/x/" + n)).names, ["DBItemText_GER.SData", "NpcQuestTrans_USA.SData", "DBItemData.SData", "Text.SData", "NpcQuest.SData"]);
});

test("of several languages dropped at once the data file opens first", () => {
  const names = ["DBItemText_GER.SData", "DBItemText_USA.SData", "DBItemData.SData"];
  assert.deepEqual(droppedTables(names.map((n) => "C:/x/" + n)).names, ["DBItemData.SData", "DBItemText_GER.SData", "DBItemText_USA.SData"]);
});
