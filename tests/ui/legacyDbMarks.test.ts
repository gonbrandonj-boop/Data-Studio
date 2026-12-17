// An old client's table beside the old server's database: what its header says, the connection it goes by, and a form
// field's value there, for a number, a list's part, bytes of an item's record, and a skill level.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { Held, Marks } from "../../src/lib/legacy/dbApi.ts";
import type { Connection, Setup } from "../../src/lib/legacy/setupApi.ts";
import { chosenConnection, databaseName, marksText } from "../../src/features/legacy/dbPairs.ts";
import { agrees, besideOf } from "../../src/features/record/dbRow.ts";
import type { Place } from "../../src/features/record/form.ts";

const marks = (differ: number, missing: number, database = "PS_GameDefs"): Marks => ({ table: "Mobs", database, differ, missing });
const held = (grid: string, text: string, agrees: boolean, more: Partial<Held> = {}): Held => ({ grid, text, agrees, part: null, at: null, low: false, ...more });

test("the header says how many values differ and how many rows the database lacks, or that all is the same", () => {
  assert.deepEqual(marksText(marks(1200, 0)), { ok: false, text: "1,200 values differ from PS_GameDefs" });
  assert.deepEqual(marksText(marks(1, 2)), { ok: false, text: "1 value differs from PS_GameDefs, 2 rows not in it" });
  assert.deepEqual(marksText(marks(0, 1)), { ok: false, text: "1 row not in PS_GameDefs" });
  assert.deepEqual(marksText(marks(0, 0, "C:\\copies\\ep5.db")), { ok: true, text: "Same as ep5.db" });
  assert.equal(databaseName("/home/x/ep6.sqlite"), "ep6.sqlite");
});

test("the marks go by the connection picked in the Database window while it is open, else the first open one", () => {
  const c = (database: string, state: Connection["state"]): Connection => ({ engine: "postgres", host: "127.0.0.1", port: 5432, database, user: "u", state });
  const setup = (...connections: Connection[]): Setup => ({ server: null, connections });
  const [a, b] = [c("a", "readOnly"), c("b", "writing")];
  assert.equal(chosenConnection(setup(a, b), undefined)?.index, 0);
  assert.equal(chosenConnection(setup(a, b), b)?.index, 1);
  assert.equal(chosenConnection(setup(a, c("b", "offline")), b)?.index, 0, "the picked one is closed");
  assert.equal(chosenConnection(setup(c("a", "offline")), undefined), undefined);
  assert.equal(chosenConnection(undefined, undefined), undefined);
});

test("a typed value is compared with the database's at once", () => {
  const row = [held("hp", "250", false), held("attacktype1", "300", true, { low: true }), held("jobs", "1", true, { part: 2 }), held("fixed_record", "513", true, { at: [58, 2] }), held("items", "9", true, { part: 3 })];
  const mark = (place: Place, text: string) => besideOf(row, place, text);
  assert.deepEqual(mark(["hp"], "100"), { agrees: false, text: "250", low: false });
  assert.equal(mark(["hp"], "250")?.agrees, true, "whatever it was when it was read");
  assert.equal(mark(["size"], "1"), undefined, "the database has no such column");
  // The file keeps one byte: 300 is 44 there.
  assert.deepEqual(mark(["attacktype1"], "44"), { agrees: true, text: "300", low: true });
  assert.equal(mark(["attacktype1"], "45")?.agrees, false);
  assert.equal(mark(["jobs", 2], "1")?.agrees, true);
  assert.equal(mark(["jobs", 2], "true")?.agrees, true);
  assert.equal(mark(["jobs", 2], "true (3)")?.agrees, false);
  assert.equal(mark(["jobs", 1], "1"), undefined);
  assert.equal(mark({ list: "fixed_record", byte: 58, size: 2 }, "12")?.agrees, false);
  assert.equal(mark({ list: "fixed_record", byte: 58, size: 1 }, "1"), undefined);
  assert.equal(mark(["items", 1, "count"], "9")?.agrees, true, "a product's second count");
});

// The same cases as server_numbers.rs `one_rule_says_whether_a_value_agrees`.
test("one rule says whether a value agrees, whole or by its low byte", () => {
  const CASES: [boolean, string, string, boolean][] = [
    [false, "100", "100", true], [false, "44", "300", false], [false, "0", "", false], [false, "", "", true],
    [true, "44", "300", true], [true, "44", "44", true], [true, "45", "300", false], [true, "0", "256", true],
    [true, "0", "", false], [true, "255", "-1", false], [true, "0", "x", false], [true, "255", "4294967295", true], [true, "0", "4294967296", false],
  ];
  for (const [low, client, database, same] of CASES) assert.equal(agrees(low, client, database), same, `${low} ${client} ${database}`);
});
