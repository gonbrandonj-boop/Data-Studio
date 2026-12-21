import { test } from "node:test";
import assert from "node:assert/strict";
import type { Compared, DbPage, Plan, Shown } from "../../src/lib/legacy/dbApi.ts";
import type { Connection, Setup } from "../../src/lib/legacy/setupApi.ts";
import { comparedText, confirmText, databaseWhy, isName, onlyClientText, openConnections, pageText, pickable, pickKey, picksFor, saveWhy, scriptName } from "../../src/features/legacy/dbPairs.ts";

const connection = (state: Connection["state"]): Connection => ({ engine: "sqlServer", host: "127.0.0.1", port: 1433, database: "PS_GameDefs_Test", user: "", state });
const setup = (...states: Connection["state"][]): Setup => ({ server: null, connections: states.map(connection) });
const shown = (key: string, column: string, more: Partial<Shown> = {}): Shown => ({
  key, name: "Sword", row: 0, column, grid: column.toLowerCase(), client: "1", database: "2", noImport: null, noWrite: null, ...more,
});

test("only an old client's items, item mall, monsters and skills pair; the button waits for an open connection", () => {
  assert.equal(databaseWhy("NPCS", setup("readOnly")), undefined, "no table in the database");
  assert.match(databaseWhy("MONS", setup("offline")) ?? "", /Connect… .* pairs with its Mobs/);
  assert.match(databaseWhy("SKIL", undefined) ?? "", /Skills/);
  assert.equal(databaseWhy("CASH", setup("offline", "writing")), null);
  assert.deepEqual(openConnections(setup("offline", "readOnly", "writing")).map((c) => c.index), [1, 2], "by their place in the setup");
});

test("names are taken only when wanted; a value either way refuses stays out of its pick", () => {
  assert.equal(isName("ItemName") && isName("MobName") && isName("SkillName") && isName("ProductName"), true);
  assert.equal(isName("Reqlevel"), false);
  const all = [shown("1001", "ItemName"), shown("1001", "Reqlevel"), shown("1002", "Grade", { noWrite: "2 rows of the database have this key" }), shown("1003", "Effect1", { noImport: "kept in the record" })];
  assert.deepEqual(pickable(all, "import", false).map(pickKey), ["1001\nReqlevel", "1002\nGrade"]);
  assert.deepEqual(pickable(all, "import", true).map(pickKey), ["1001\nItemName", "1001\nReqlevel", "1002\nGrade"]);
  assert.deepEqual(pickable(all, "save", true).map(pickKey), ["1001\nItemName", "1001\nReqlevel", "1003\nEffect1"]);
  const picked = new Set(all.map(pickKey));
  assert.deepEqual(picksFor(all, picked, "save"), [{ key: "1001", column: "ItemName", client: "1", database: "2" }, { key: "1001", column: "Reqlevel", client: "1", database: "2" }, { key: "1003", column: "Effect1", client: "1", database: "2" }]);
  assert.deepEqual(picksFor(all, new Set(["1009\nGrade"]), "import"), [], "a pick no longer shown is not sent");
});

test("a comparison, the rows only the client has and a page are said in numbers", () => {
  const compared: Compared = {
    table: "Items", clientRows: 16949, databaseRows: 23787, differences: [shown("1001", "Reqlevel")], total: 55506,
    onlyClient: ["1", "2"], onlyClientCount: 3, notCompared: ["image"], problems: [],
  };
  assert.equal(comparedText(compared), "16,949 rows in the client, 23,787 rows in Items: 55,506 values differ (1 shown).");
  assert.equal(comparedText({ ...compared, total: 0, differences: [] }), "16,949 rows in the client, 23,787 rows in Items: every value compared is the same.");
  assert.match(onlyClientText(compared) ?? "", /^3 rows only in the client \(1, 2, and 1 more\): a save from this window only updates rows the database has\. Review changes can add/);
  assert.equal(onlyClientText({ ...compared, onlyClientCount: 0 }), null);
  const page: DbPage = { table: "Mobs", columns: [], rows: [[], []], total: 3088, offset: 100 };
  assert.equal(pageText(page), "Rows 101 to 102 of 3,088 in Mobs");
  assert.equal(pageText({ ...page, rows: [], total: 0 }), "No rows in Mobs");
  assert.equal(scriptName("Items", "postgres"), "Items-postgresql.sql");
});

test("a save waits for its plan and for Writing; the one ask says what runs and that the values stay", () => {
  const plan: Plan = { statements: ["UPDATE [dbo].[Items] SET [Reqlevel] = @P1 WHERE [ItemID] = @P2   -- @P1 = 70, @P2 = 1001"], script: "", token: "1-a", rows: 1, values: 2, database: "PS_GameDefs_Test", writing: false };
  assert.equal(saveWhy(null, "writing"), "Show the save first");
  assert.match(saveWhy(plan, "readOnly") ?? "", /read only: switch Writing on/);
  assert.equal(saveWhy(plan, "writing"), null);
  assert.match(confirmText(plan), /^Save 2 values into 1 row of PS_GameDefs_Test\? .* rolls it all back, and your values stay in the table\.$/);
  // The client's file is staged with every unsaved edit of the table, as the table's own Save does.
  assert.match(confirmText(plan), /staged first with every unsaved edit of this table, not only these values/);
});
