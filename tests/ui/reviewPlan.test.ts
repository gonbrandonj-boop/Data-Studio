// A review's plan in the window (features/review/planRules.ts): what is asked, the six things a database says that
// are not a value, the three values of a conflict and the choice it waits for, and the words of each place.
import assert from "node:assert/strict";
import { test } from "node:test";
import type { TableChange } from "../../src/lib/api.ts";
import type { Beside } from "../../src/lib/legacy/dbApi.ts";
import type { Check, Destination } from "../../src/lib/legacy/reviewApi.ts";
import { afterChoices, allConfirmed, askedOf, awayWords, asksSomething, checkWords, conflictId, conflictsOf, conflictWhy, dbStateOf, destinationWords, expectsWords, planName, stateOfValue, stateWords } from "../../src/features/review/planRules.ts";
import { applyOf, changeId, dbSide, fileSide, type DbSide, type FileSide } from "../../src/features/review/rules.ts";

const change = (row: number, field: string, was: string, now: string, kind: TableChange["kind"] = "cell"): TableChange => ({
  kind, path: kind === "cell" ? ["items", row, field] : ["items", row], list: ["items"], row, id: `${1001 + row}`, idWas: null, key: null, name: "Sword", typeName: "Item", field, partOf: null, itemType: 1, was, now,
});
const shown = (row: number, grid: string, column: string, client: string, database: string, databaseNull = false) => ({ key: `${1001 + row}`, name: "Sword", row, column, grid, client, database, databaseNull, noImport: null, noWrite: null });
const beside = (differences: Beside["differences"], missing: number[] = []): Beside => ({ table: "Items", differences, paired: ["required_level", "name", "grade"], columns: ["Reqlevel", "ItemName", "Grade"], missing, adds: [], unpaired: [] });

test("six things a database says that are not a value are never shown alike", () => {
  const level = change(0, "required_level", "11", "70");
  const states = [
    dbStateOf(level, "ITEM", beside([shown(0, "required_level", "Reqlevel", "70", "", true)])),
    dbStateOf(level, "ITEM", beside([shown(0, "required_level", "Reqlevel", "70", "")])),
    dbStateOf(level, "ITEM", beside([shown(0, "required_level", "Reqlevel", "70", "0")])),
    dbStateOf(level, "ITEM", beside([], [0])),
    dbStateOf(level, "ITEM", null),
    dbStateOf(change(0, "model", "1", "2"), "ITEM", beside([])),
  ];
  assert.deepEqual(states.map((s) => s!.state), ["null", "empty", "zero", "missingRow", "unavailable", "notMapped"]);
  const words = states.map((s) => stateWords(s!.state, s!.value));
  assert.equal(new Set(words).size, 6, words.join(" | "));
  assert.ok(words.every((w) => w.trim().length > 0), "never a bare blank");
  assert.match(words[0]!, /NULL/);
  assert.doesNotMatch(words[1]!, /NULL/);
  // A value is a value; zero is told from empty in every spelling a database writes it.
  assert.deepEqual(dbStateOf(level, "ITEM", beside([shown(0, "required_level", "Reqlevel", "70", "55")])), { state: "value", value: "55" });
  assert.deepEqual(["0", "0.0", "-0", "0.00", "00"].map((v) => stateOfValue(v, false)), ["zero", "zero", "zero", "zero", "zero"]);
  assert.deepEqual(["", " ", "0x", "10"].map((v) => stateOfValue(v, false)), ["empty", "value", "value", "value"]);
  // A table no database table pairs with has no column for anything; what the review compares elsewhere says nothing.
  assert.equal(dbStateOf(level, "SETI", null)!.state, "notMapped");
  assert.equal(dbStateOf(change(0, "", "", "", "added"), "ITEM", beside([])), null);
  // The database has the new value already: that is a value, the new one.
  assert.deepEqual(dbStateOf(level, "ITEM", beside([])), { state: "value", value: "70" });
});

const sidesOf = (changes: TableChange[], read: Beside | null) => new Map<string, DbSide>(changes.map((c) => [changeId(c), dbSide(c, "ITEM", read, "not read")]));
const noFiles = new Map<string, FileSide>();

test("a value the database holds as neither the old nor the new one is shown with all three, and waits for a choice", () => {
  const level = change(0, "required_level", "11", "70"), grade = change(1, "grade", "3", "4"), name = change(1, "name", "Axe", "Hatchet");
  const read = beside([shown(0, "required_level", "Reqlevel", "70", "55"), shown(1, "grade", "Grade", "4", "3"), shown(1, "name", "ItemName", "Hatchet", "", true)]);
  const changes = [level, grade, name], sides = sidesOf(changes, read), all = new Set(changes.map(changeId));
  const found = conflictsOf(changes, all, sides, noFiles, { database: true }, read);
  // The grade is only behind (the database holds the old 3): no conflict. The level and the NULL name are.
  assert.deepEqual(found.map((c) => [c.was, c.now, c.theirsWords]), [["11", "70", "55"], ["Axe", "Hatchet", "NULL (no value)"]]);
  assert.equal(conflictWhy(found, {}), "The server holds 2 values differently: choose what happens to each");
  const one = { [conflictId(found[0]!)]: "mine" } as const;
  assert.equal(conflictWhy(found, one), "The server holds 1 value differently: choose what happens to it");
  const both = { ...one, [conflictId(found[1]!)]: "skip" } as const;
  assert.equal(conflictWhy(found, both), null);
  // A choice is of the three values it was made on. The database's value changed since (55, now 60), or the table's
  // (70, now 80): the old choice is none, and the save waits again.
  const later = beside([shown(0, "required_level", "Reqlevel", "70", "60"), shown(1, "grade", "Grade", "4", "3"), shown(1, "name", "ItemName", "Hatchet", "", true)]);
  assert.equal(conflictWhy(conflictsOf(changes, all, sidesOf(changes, later), noFiles, { database: true }, later), both), "The server holds 1 value differently: choose what happens to it");
  const retyped = [change(0, "required_level", "11", "80"), grade, name];
  const readAgain = beside([shown(0, "required_level", "Reqlevel", "80", "55"), shown(1, "grade", "Grade", "4", "3"), shown(1, "name", "ItemName", "Hatchet", "", true)]);
  assert.equal(conflictWhy(conflictsOf(retyped, new Set(retyped.map(changeId)), sidesOf(retyped, readAgain), noFiles, { database: true }, readAgain), both), "The server holds 1 value differently: choose what happens to it");
  // "skip" leaves the database's value: the change still goes to the client, and no statement is made for it.
  const settled = afterChoices(sides, "database", found, both);
  const apply = applyOf(changes, all, settled, { client: true, database: true });
  assert.deepEqual(apply.picks.map((p) => `${p.key} ${p.column}`), ["1001 Reqlevel", "1002 Grade"]);
  assert.equal(apply.keep.length, 3);
  // Nothing is a conflict where the database is not written, the change is not ticked, or nothing was read.
  assert.deepEqual(conflictsOf(changes, all, sides, noFiles, { database: false }, read), []);
  assert.deepEqual(conflictsOf(changes, new Set(), sides, noFiles, { database: true }, read), []);
  assert.deepEqual(conflictsOf(changes, all, sidesOf(changes, null), noFiles, { database: true }, null), []);
});

test("the server's own file is held against the old value too", () => {
  const quest = { ...change(0, "experience", "100", "250"), path: ["quests", 0, "experience"], list: ["quests"] };
  const file = { kind: "NpcQuest" as const, name: "NpcQuest.SData", seen: "abc", values: [{ path: quest.path, server: "180", same: false }], refused: null };
  const files = new Map([[changeId(quest), fileSide(quest, file, "")]]);
  const found = conflictsOf([quest], new Set([changeId(quest)]), new Map(), files, { database: false, file: true }, null);
  assert.deepEqual(found.map((c) => [c.where, c.was, c.now, c.theirs]), [["file", "100", "250", "180"]]);
  const left = afterChoices(files, "file", found, { [conflictId(found[0]!)]: "skip" });
  assert.equal(left.get(changeId(quest))!.kind, "none");
  // The file only behind: nothing to choose.
  const behind = new Map([[changeId(quest), fileSide(quest, { ...file, values: [{ path: quest.path, server: "100", same: false }] }, "")]]);
  assert.deepEqual(conflictsOf([quest], new Set([changeId(quest)]), new Map(), behind, { database: false, file: true }, null), []);
});

test("what is asked is what the one button would do, and nothing is asked of nothing", () => {
  const keep: [TableChange["kind"], (string | number)[]][] = [["cell", ["items", 0, "required_level"]], ["cell", ["items", 1, "grade"]]];
  const pick = { key: "1001", column: "Reqlevel", client: "70", database: "11" };
  const o = { index: 2, fileSeen: null, extra: [] };
  // The client alone.
  assert.deepEqual(askedOf(7, { keep, picks: [], file: [] }, o), { seen: 7, client: keep, file: null, database: null });
  // The database with the client; and alone, the client's file left.
  assert.deepEqual(askedOf(7, { keep, picks: [pick], file: [] }, o).database, { index: 2, picks: [pick], extra: [], adds: [] });
  assert.deepEqual(askedOf(7, { keep: [], picks: [pick], file: [] }, o).client, []);
  // A monster's server-only values alone are a database save.
  assert.ok(askedOf(7, { keep: [], picks: [], file: [] }, { ...o, extra: [{ mob: 5, edits: [] }] }).database);
  // The server's file takes the same changes as the client, or goes alone: never the database in the same save.
  const filed = askedOf(7, { keep, picks: [pick], file: [keep[0]!] }, { ...o, fileSeen: "abc" });
  assert.deepEqual(filed, { seen: 7, client: [keep[0]], file: { keep: [keep[0]], seen: "abc" }, database: null });
  assert.deepEqual(askedOf(7, { keep: [], picks: [], file: [keep[0]!] }, { ...o, fileSeen: "abc" }).client, []);
  assert.equal(asksSomething(askedOf(7, { keep: [], picks: [], file: [] }, o)), false);
  assert.equal(asksSomething(filed), true);
});

test("each place says what goes there, what the save insists on and what is read again", () => {
  const client: Destination = { kind: "client", changes: 1, of: "x", startAgain: "Start the game client again." };
  const database: Destination = { kind: "database", index: 0, server: "SQL Server 127.0.0.1:1433", database: "PS_GameDefs", user: "", picks: [], extra: [], adds: [], statements: ["UPDATE …"], rows: 1, values: 1, added: 0, of: "t", writing: true, startAgain: "Not known" };
  assert.match(destinationWords(client).detail, /^1 change\./);
  assert.match(destinationWords(database).title, /PS_GameDefs, on SQL Server 127\.0\.0\.1:1433/);
  assert.match(destinationWords(database).detail, /expects exactly 1 row;/);
  assert.match(destinationWords({ ...database, writing: false }).detail, /Writing is off/);
  assert.match(destinationWords({ ...database, values: 2, added: 1, rows: 3 }).detail, /^2 values and 1 new row\. .*exactly 3 rows/);
  assert.match(expectsWords(2), /exactly 2 rows/);
  assert.equal(planName({ id: "0123456789abcdef0123" }), "0123456789ab");
  const ok: Check = { destination: "client", ok: true, how: "Read again.", wrong: [] };
  const bad: Check = { destination: "database", ok: false, how: "Read again.", wrong: ["Reqlevel of 1001 holds 55, not 70."] };
  assert.match(checkWords(ok).text, /^The client's change list holds what was saved\./);
  assert.match(checkWords(bad).text, /^The database was not confirmed\..*holds 55, not 70/);
  assert.equal(allConfirmed([ok]), true);
  assert.equal(allConfirmed([ok, bad]), false);
  assert.equal(allConfirmed([]), false, "no check is no confirmation");
});

test("a save that answers after its review was closed is said in full, and never as more than its checks", () => {
  const ok = { destination: "client", ok: true, how: "Read again.", wrong: [] } as const;
  const bad = { destination: "database", ok: false, how: "Read again.", wrong: ["1001 Reqlevel: holds 5."] } as const;
  assert.equal(awayWords("Item", [ok], [], "C:/work/reviews/1.json"), "Review changes of Item: the save was made; every place was read again and holds it. Its record: C:/work/reviews/1.json");
  assert.equal(awayWords("Item", [ok, bad], ["The table was closed."], null), "Review changes of Item: the save was made; 1 of 2 places could not be confirmed when read again. The table was closed. No record of it was kept.");
  assert.match(awayWords("Item", [], [], null), /no place was read again/);
});

test("Review is on screen beside the tab it was asked from and beside its table's own, and waits behind any other", async () => {
  const { reviewOnScreen } = await import("../../src/features/review/frame.ts");
  const open = ["home", "client", "items", "map"];
  // Asked from Quick edit over the client's page: beside that page, and beside the item table's own tab.
  assert.equal(reviewOnScreen(["client", null], open, "client", ["items"]), true);
  assert.equal(reviewOnScreen(["items", null], open, "client", ["items"]), true);
  // Behind a map or Home it waits: a pane left there would read as that document's.
  assert.equal(reviewOnScreen(["map", null], open, "client", ["items"]), false);
  assert.equal(reviewOnScreen(["home", null], open, "client", ["items"]), false);
  // Two areas: its table in the one that is not in front is still on screen.
  assert.equal(reviewOnScreen(["map", "items"], open, undefined, ["items"]), true);
  // The tab it was asked from was closed: only its table's counts.
  assert.equal(reviewOnScreen(["home", null], ["home", "items"], "client", ["items"]), false);
  // Neither is left (the table is open with no tab): it shows, since nothing else could bring it back.
  assert.equal(reviewOnScreen(["home", null], ["home"], "client", []), true);
  assert.equal(reviewOnScreen(["home", null], ["home"], undefined, []), true);
});
