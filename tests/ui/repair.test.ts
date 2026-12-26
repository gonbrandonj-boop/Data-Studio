// The repair of references (src/features/repair): what its dry run shows, which changes are ticked and written, and
// that only the last step writes.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { changesOf, movesAsked, planRefusal, rowsOf, tablesOf, tally, tallySaid, wouldSaid, writable, writesOf, type Move } from "../../src/features/repair/rules.ts";
import type { DryRun, Plan } from "../../src/features/repair/api.ts";
import type { Line, Seen } from "../../src/lib/legacy/graph.ts";

const seen = (target: Seen["target"], key: number, name: string | null = null, there = true): Seen => ({ target, key, name, there });
const line = (table: number, path: (string | number)[], to: Seen, holder: Seen | null = null): Line => ({ table, path, key: null, held: null, name: null, why: "", files: [], filesFound: 0, holder, to, state: to.there ? "found" : "missing" });
const table = (title: string, tableId: number | null = null) => ({ title, tableId, archiveId: 1, entry: 0, found: 0 });

const lost = seen("item", 261, null, false);
const sword = seen("item", 257, "Long Sword");
const wolf = seen("monster", 12, "Wolf");
const plan: Plan = {
  tables: [table("Item.SData"), table("Monster.SData", 7), table("NpcQuest.SData")],
  moves: [
    { from: lost, to: sword, refused: null, found: 3, lines: [line(2, ["quests", 0, "reward"], lost), line(0, ["items", 4, "record20"], lost, sword), line(2, ["quests", 3, "reward"], lost)], blocked: [null, null, null] },
    { from: wolf, to: null, refused: null, found: 1, lines: [line(2, ["quests", 1, "required_mob_id1"], wolf)], blocked: [null] },
    { from: seen("quest", 9), to: wolf, refused: "The other record is of another kind", found: 0, lines: [], blocked: [] },
  ],
  cut: false,
  unread: [],
};
const ok = (field: string, before: string, after: string) => ({ would: { fields: [{ field, before, after }] }, problem: null });
const no = (problem: string) => ({ would: null, problem });
const runs: Record<number, DryRun> = {
  0: { revision: 4, lines: [ok("record20", "1005", "1001")] },
  2: { revision: 0, lines: [ok("reward", "261", "257"), no("it names 300 now, not 261"), ok("required_mob_id1", "12", "0")] },
};

test("a move that is left as it is asks for nothing; the others go to the plan as the backend takes them", () => {
  const moves: Move[] = [{ from: lost, to: sword }, { from: wolf, to: null }, { from: seen("quest", 9), to: undefined }];
  assert.deepEqual(movesAsked(moves), [{ from: ["item", 261], to: ["item", 257] }, { from: ["monster", 12], to: null }]);
  assert.deepEqual(movesAsked([{ from: lost, to: undefined }]), []);
});

test("each table's dry run is asked its references in the order its answer is read in", () => {
  assert.deepEqual(tablesOf(plan), [0, 2]);
  // Table 2 holds references of two moves: the first move's, then the second's.
  assert.deepEqual(changesOf(plan, 2).map((c) => [c.path.join("/"), c.from, c.to]), [["quests/0/reward", 261, 257], ["quests/3/reward", 261, 257], ["quests/1/required_mob_id1", 12, null]]);
  const rows = rowsOf(plan, runs);
  assert.deepEqual(rows.map((r) => [r.table, r.line.path.join("/"), r.would ? wouldSaid(r.would) : r.problem]), [
    [0, "items/4/record20", "record20 1005 → 1001"],
    [2, "quests/0/reward", "reward 261 → 257"],
    [2, "quests/3/reward", "it names 300 now, not 261"],
    [2, "quests/1/required_mob_id1", "required_mob_id1 12 → 0"],
  ]);
  assert.equal(new Set(rows.map((r) => r.id)).size, rows.length, "a place is one row");
  // A table that could not be opened: its references cannot be written, and say why.
  const closed = rowsOf(plan, { 0: runs[0] }, { 2: "NpcQuest.SData is read only" });
  assert.deepEqual(closed.filter((r) => r.table === 2).map((r) => [r.would, r.problem]), [[null, "NpcQuest.SData is read only"], [null, "NpcQuest.SData is read only"], [null, "NpcQuest.SData is read only"]]);
  assert.match(rowsOf(plan, { 0: runs[0] })[1]!.problem!, /could not be opened/);
});

test("every reference that can be written is ticked at first; one that cannot has no tick and is never written", () => {
  const rows = rowsOf(plan, runs);
  const all = new Set(writable(rows));
  assert.equal(all.size, 3);
  assert.deepEqual(tally(rows, all), { ticked: 3, left: 0, cannot: 1, tables: 2 });
  assert.equal(tallySaid(tally(rows, all)), "3 references in 2 tables would be written; 1 reference cannot be written and stays as it is.");
  const some = new Set([rows[0]!.id]);
  assert.equal(tallySaid(tally(rows, some)), "1 reference in 1 table would be written; 2 references left as they are; 1 reference cannot be written and stays as it is.");
  assert.equal(tallySaid(tally(rows, new Set())), "Nothing would be written; 3 references left as they are; 1 reference cannot be written and stays as it is.");
  // Ticking the one that cannot be written by its id writes nothing of it.
  const forced = new Set([...all, rows[2]!.id]);
  const open = { 0: { tableId: 31, revision: 4 }, 2: { tableId: 32, revision: 0 } };
  const writes = writesOf(rows, forced, open);
  assert.deepEqual(writes.map((w) => [w.tableId, w.revision, w.changes.map((c) => c.path.join("/"))]), [[31, 4, ["items/4/record20"]], [32, 0, ["quests/0/reward", "quests/1/required_mob_id1"]]]);
  assert.deepEqual(writesOf(rows, some, open).map((w) => w.tableId), [31], "a table with nothing ticked is not written");
  assert.deepEqual(writesOf(rows, all, { 0: open[0] }).map((w) => w.tableId), [31]);
});

test("a plan that is not whole writes nothing", () => {
  assert.equal(planRefusal(plan), null);
  assert.match(planRefusal({ ...plan, cut: true })!, /Nothing is written from a plan that is not whole/);
  const layer = readFileSync("src/features/repair/RepairLayer.tsx", "utf8");
  assert.match(layer, /disabled=\{busy !== null \|\| !count\?\.ticked \|\| !!refusal\}/);
});

test("only the last step writes, a refusal writes nothing and says so, and one Undo takes the repair back", () => {
  const layer = readFileSync("src/features/repair/RepairLayer.tsx", "utf8");
  assert.equal(layer.match(/repairApi\.write\(/g)?.length, 1);
  assert.match(layer, /const written = await repairApi\.write\(asked\.archiveId, ran\.serial, writesOf\(ran\.rows, ticked, ran\.open\)\);/);
  assert.match(layer, /Nothing was written\. Run the dry run again/);
  assert.match(layer, /setRan\(null\);/, "a refused write goes back to the dry run");
  assert.match(layer, /const state = await stepGroup\("Undo", first\.tableId\);/);
  assert.match(layer, /<input type="checkbox" className="mt-0\.5" disabled=\{!r\.would\} checked=\{!!r\.would && ticked\.has\(r\.id\)\}/);
  assert.match(layer, /if \(s\.tables\[id\] && !s\.tables\[id\]\.state\.dirty && s\.activeTab !== `table:\$\{id\}`\) s\.closeTab\(`table:\$\{id\}`\);/, "a table the dry run opened and left alone is closed again");
  const api = readFileSync("src/features/repair/api.ts", "utf8");
  assert.deepEqual([...api.matchAll(/invoke<[^(]+\("(\w+)"/g)].map((m) => m[1]), ["legacy_repair_plan", "legacy_repair_missing", "table_repoint_plan", "table_repoint_many"]);
  // The dry run and the plan change nothing (src-tauri checks/repair.rs): only table_repoint_many commits.
  const rust = readFileSync("src-tauri/src/checks/repair.rs", "utf8");
  assert.equal(rust.match(/\.session\.repoint\(/g)?.length, 1);
  assert.match(rust, /if doc\.session\.revision\(\) != table\.revision \{\s+return Err\(no\("it changed meanwhile: look at what changes again"\)\);/);
});

test("the repair is reached from the client's command, the check of links and a record's references", () => {
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /"client\.repair": \(\) => \{\s+const id = clientOf\(useApp\.getState\(\)\);\s+if \(id !== null\) askRepair\(\{ archiveId: id \}\);/);
  assert.match(readFileSync("src/features/LinkCheck.tsx", "utf8"), /kind === "links" && check && check\.found > 0 && <Button onClick=\{\(\) => \(onClose\(\), askRepair\(\{ archiveId \}\)\)\}/);
  assert.match(readFileSync("src/features/uses/UsesLayer.tsx", "utf8"), /askRepair\(\{ archiveId: asked\.archiveId, from: u\.node \}\)/);
});

test("a window that goes while its tables are read or written closes none of them under the call", () => {
  for (const file of ["src/features/repair/RepairLayer.tsx", "src/features/uses/CompareFields.tsx"]) {
    const page = readFileSync(file, "utf8");
    assert.match(page, /gone\.current = true;\s+if \(under\.current === 0\) closeAdded\(\);/, `${file}: not while a call is at them`);
    assert.match(page, /under\.current -= 1;[\s\S]{0,60}if \(gone\.current && under\.current === 0\) closeAdded\(\);/, `${file}: once the call is done`);
    assert.match(page, /for \(const id of added\.current\.splice\(0\)\) if \(s\.tables\[id\] && !s\.tables\[id\]\.state\.dirty && s\.activeTab !== `table:\$\{id\}`\) s\.closeTab/, `${file}: only the untouched ones, and not the tab in front`);
  }
  const layer = readFileSync("src/features/repair/RepairLayer.tsx", "utf8");
  assert.match(layer, /if \(!writing\.current\) close\(\);/, "the window stays while references are written");
  assert.match(layer, /if \(!ran\) return;\s+writing\.current = true;/, "from the press itself, not from the next drawing of the window");
  assert.match(layer, /onClick=\{\(\) => \(dropSecondClick\(\), void run\(\)\)\}/, "a double click on the dry run is no click on the write that takes its place");
  assert.match(layer, /setPicking\(true\), move\.to === null && set\(undefined\)/, "choosing to point elsewhere takes back 'set to nothing' until a record is picked");
  const picker = readFileSync("src/features/repair/Picker.tsx", "utf8");
  assert.match(picker, /if \(of === text\.trim\(\)\) pick\(found\[at\]\);/, "Enter takes no answer to an earlier text");
  assert.match(picker, /e\.key === "Escape" && \(text \|\| found\.length > 0\)/, "Esc puts the search away, not the repair");
  assert.doesNotMatch(picker, /id="repair-pick/, "two pickers on the page have their own ids");
});

test("a reference that would not find the record it is pointed at has no tick, whatever its table's dry run said", () => {
  // The item table looks its own references up in its own rows, and the record is a row of another table alone.
  const why = "this table looks such a reference up in its own rows, and none of them is that record";
  const moves = plan.moves.map((m, i) => (i === 0 ? { ...m, blocked: [null, why, null] } : m));
  const rows = rowsOf({ ...plan, moves }, runs);
  const own = rows.find((r) => r.table === 0)!;
  assert.equal(own.would, null, "the dry run of the table alone would have written it");
  assert.match(own.problem!, /^This table looks such a reference up in its own rows/);
  assert.ok(!writable(rows).includes(own.id));
  const all = new Set([...writable(rows), own.id]);
  assert.deepEqual(writesOf(rows, all, { 0: { tableId: 5, revision: 4 }, 2: { tableId: 9, revision: 0 } }).map((t) => t.tableId), [9], "ticked by other means, it is still not written");
  // The other lines of the same move stand as they did.
  assert.deepEqual(rows.filter((r) => r.table === 2).map((r) => !!r.would), [true, false, true]);
});

test("the write is given the client and the index its plan was listed from", () => {
  const api = readFileSync(new URL("../../src/features/repair/api.ts", import.meta.url), "utf8");
  assert.match(api, /write: \(id: number, serial: number, tables: RepairTable\[\]\) => invoke<RepairDone\[\]>\("table_repoint_many", \{ id, serial, tables \}\)/);
  const layer = readFileSync(new URL("../../src/features/repair/RepairLayer.tsx", import.meta.url), "utf8");
  assert.match(layer, /repairApi\.write\(asked\.archiveId, ran\.serial, writesOf\(ran\.rows, ticked, ran\.open\)\)/);
  assert.match(layer, /serial = a\.indexed\.built\?\.serial \?\? 0/);
});
