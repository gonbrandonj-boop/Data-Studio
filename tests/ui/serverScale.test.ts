import assert from "node:assert/strict";
import { test } from "node:test";
import type { Monster } from "../../src/lib/legacy/dbApi.ts";
import { draftEdits, type ServerDraft } from "../../src/features/review/serverDrafts.ts";
import { fractionOf, MOST_MONSTERS, scaled, serverLine, serverNumbers, serverWhy, times } from "../../src/features/table/serverScale.ts";

const col = (name: string, kind = "int", identity = false) => ({ name, kind, identity });
const monster = (): Monster => ({
  mob: 3,
  columns: [col("RowID", "int", true), col("MobID"), col("MobName", "varchar"), col("Level", "smallint"), col("HP"), col("Exp"), col("Money1"), col("Note", "varchar")],
  values: ["4", "3", "Pixie", "39", "2875", "4321", "15", null],
  drops: [
    { place: 1, grade: "5", rate: "100" },
    { place: 2, grade: "7", rate: "55" },
    { place: 3, grade: "0", rate: "0" },
    { place: 4, grade: null, rate: null },
  ],
});
const draft = (more: Partial<ServerDraft> = {}): ServerDraft => ({ mob: 3, name: "Pixie", monster: monster(), typed: {}, drops: {}, ...more });

test("a percent is a fraction of whole numbers, and 0 or another text is none", () => {
  assert.deepEqual(fractionOf("110"), [110n, 100n]);
  assert.deepEqual(fractionOf("112.5"), [1125n, 1000n]);
  for (const bad of ["0", "0.0", "", "1e3", "-5", "1.23456", "1234567"]) assert.equal(fractionOf(bad), null, bad);
});

test("rounding is the client half's: down is the floor, up the ceiling, nearest takes a half away from 0", () => {
  const half: [bigint, bigint] = [50n, 100n];
  const all = (v: bigint) => (["nearest", "down", "up"] as const).map((r) => Number(times(v, half, r).value));
  assert.deepEqual(all(5n), [3, 2, 3]);
  assert.deepEqual(all(-5n), [-3, -3, -2]);
  assert.deepEqual(all(3n), [2, 1, 2]);
  assert.deepEqual(all(4n), [2, 2, 2]);
  assert.equal(times(4n, half, "up").rounded, false);
  assert.deepEqual(times(4321n, [110n, 100n], "nearest"), { value: 4753n, rounded: true });
  assert.deepEqual(times(1n, [1125n, 1000n], "nearest"), { value: 1n, rounded: true });
  // Larger than a double holds exactly.
  assert.equal(times(900_000_000_000_000_001n, [300n, 100n], "down").value, 2_700_000_000_000_000_003n);
});

test("only whole numbers the client's table has no column for are offered, never a key or the monster's number", () => {
  assert.deepEqual(serverNumbers(monster(), ["Level", "hp", "MobName"]), ["Exp", "Money1"]);
});

test("EXP and the rates of the places in use are scaled; a place with no grade or no row is left", () => {
  const got = scaled(draft(), { columns: ["exp"], rates: true, percent: "110", rounding: "nearest" });
  assert.deepEqual(got.changes.map((c) => [c.what, c.was, c.now]), [
    ["Exp", "4321", "4753"],
    ["Drop place 1 (grade 5)", "100", "110"],
    ["Drop place 2 (grade 7)", "55", "61"],
  ]);
  assert.equal(got.rounded, 2);
  assert.equal(got.left, 0);
  assert.deepEqual(draftEdits(got.draft), [
    { kind: "value", column: "Exp", value: "4753" },
    { kind: "drop", place: 1, grade: "5", rate: "110" },
    { kind: "drop", place: 2, grade: "7", rate: "61" },
  ]);
});

test("a value typed before is what is scaled, and a place cleared before stays cleared", () => {
  const before = draft({ typed: { Exp: "1000" }, drops: { 1: "clear", 2: { grade: "9", rate: "10" }, 3: { grade: "4", rate: "3" } } });
  const got = scaled(before, { columns: ["Exp"], rates: true, percent: "150", rounding: "down" });
  assert.deepEqual(got.changes.map((c) => [c.what, c.was, c.now]), [
    ["Exp", "1000", "1500"],
    ["Drop place 2 (grade 9)", "10", "15"],
    ["Drop place 3 (grade 4)", "3", "4"],
  ]);
  assert.equal(got.draft.drops[1], "clear");
  assert.deepEqual(before.typed, { Exp: "1000" }, "the draft given is not changed");
});

test("what is no whole number, no column of Mobs, or a key is counted and left; 100 % changes nothing", () => {
  const odd = draft({ typed: { Exp: "12.5" } });
  const got = scaled(odd, { columns: ["Exp", "Gone", "RowID", "MobID"], rates: false, percent: "200", rounding: "nearest" });
  assert.deepEqual(got.changes, []);
  assert.equal(got.left, 4);
  assert.deepEqual(scaled(draft(), { columns: ["Exp"], rates: true, percent: "100", rounding: "up" }).changes, []);
  assert.throws(() => scaled(draft(), { columns: ["Exp"], rates: false, percent: "0", rounding: "up" }), /not a percent/);
});

test("the words say what waits and why the server's half is not offered", () => {
  assert.match(serverLine(3, 5, 2, 0), /^3 monsters read from the database: 5 values change, 2 of them rounded\. Kept, they wait in Review changes/);
  assert.match(serverLine(1, 0, 0, 1), /no value would change\. 1 value is not a whole number and stay/);
  assert.match(serverWhy(5, false, 1) ?? "", /Connect the server's database/);
  assert.match(serverWhy(5, true, 0) ?? "", /Tick EXP/);
  assert.match(serverWhy(MOST_MONSTERS + 1, true, 1) ?? "", /at most 300/);
  assert.equal(serverWhy(MOST_MONSTERS, true, 1), null);
});
