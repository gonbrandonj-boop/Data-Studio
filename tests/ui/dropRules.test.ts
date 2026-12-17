import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CLIENT_LINKS, menuFor, type MenuContext } from "../../src/features/table/menu.ts";
import { bagText, dropsOf, gradesDatabase, gradesOf, noItemsWhy } from "../../src/features/legacy/dropRules.ts";
import { closedWhy, closing, placeOf } from "../../src/features/legacy/dbPairs.ts";

const base = { editable: true, readOnlyReason: "", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: false } satisfies MenuContext;
const row = (cells: Record<string, string>) => ({ columns: Object.keys(cells).map((key) => ({ key })), cells: Object.values(cells).map((text) => ({ text })) });

test("an old client's item and monster rows offer their drops by name, on a cell and on a row", () => {
  for (const target of ["cell", "row"] as const) {
    const labels = (type: string) => menuFor(target, { ...base, links: CLIENT_LINKS[type] }).items.map((i) => i.label);
    assert.ok(labels("Item").includes("Monsters that drop it…"));
    assert.ok(labels("Monster").includes("Drops…"));
    assert.ok(!labels("SkillGroup").some((l) => /drop/i.test(l)));
  }
});

test("an item is asked for by its grade, from the row as it is now; a monster's number is its database's to tell", () => {
  const item = row({ item_id: "1001", record54: "12" });
  assert.deepEqual(dropsOf("ITEM", item.columns, item.cells), { grade: 12 });
  const none = row({ record54: "0" });
  assert.deepEqual(dropsOf("ITEM", none.columns, none.cells), { grade: 0 });
  const mob = row({ mob_id: "7", record54: "3" });
  assert.deepEqual(dropsOf("MONS", mob.columns, mob.cells), "monster");
  assert.equal(dropsOf("ITEM", mob.columns.slice(0, 1), mob.cells), null, "no grade column");
});

test("an open monster editor keeps its monster while the window behind it asks again, and Drops… asks the number first", () => {
  const read = (path: string) => readFileSync(new URL(`../../src/features/${path}`, import.meta.url), "utf8");
  assert.match(read("record/MonsterServer.tsx"), /<MobEditor [^>]*mob=\{open\.mob\}/);
  assert.match(read("legacy/RowDrops.tsx"), /dbApi\.mobOf\(tableId, on, row\)/);
});

test("the items of each grade are read once, and grade 0 and places without a row are none", () => {
  assert.deepEqual(gradesOf([{ grade: "5" }, { grade: "0" }, { grade: null }, { grade: "5" }, { grade: "9" }]), ["5", "9"]);
});

test("a grade's items are named, with how many more there are", () => {
  const page = (names: (string | null)[], total: number) => ({ table: "Items", columns: ["ItemID", "itemname"].map((name) => ({ name, kind: "", identity: false })), rows: names.map((n, i) => [String(1001 + i), n]), total, offset: 0 });
  assert.equal(bagText(page(["Sword", "Axe"], 2) as never), "Sword, Axe");
  assert.equal(bagText(page(["Sword", null], 40) as never), "Sword, 1002 and 38 more");
  assert.equal(bagText(page([], 0) as never), "No item has this grade");
});

test("the menu and the record editor open the same window, for an old client only", () => {
  const read = (path: string) => readFileSync(new URL(`../../src/features/${path}`, import.meta.url), "utf8");
  assert.match(read("table/usePick.ts"), /drops = archive\?\.client && \/\^\(ITEM\|MONS\)\$\//);
  assert.match(read("record/RecordEditor.tsx"), /p\.drops && rec/);
});

const db = (database: string, state: "offline" | "readOnly" | "writing" = "readOnly") => ({ engine: "sqlServer" as const, host: "pc", port: 1433, database, user: "", state });

test("an editor keeps the database it was opened on: closed, it is neither the next open one nor gone", () => {
  const a = db("Game"), b = db("Test");
  assert.equal(placeOf({ server: null, connections: [db("Game", "offline"), b] }, a), 0, "the same connection, whatever its state");
  assert.equal(placeOf({ server: null, connections: [b, db("Game", "writing")] }, a), 1, "by what it is, not by its place");
  assert.equal(placeOf({ server: null, connections: [b] }, a), -1);
  assert.equal(closedWhy({ server: null, connections: [a] }, a), null);
  assert.match(closedWhy({ server: null, connections: [db("Game", "offline"), b] }, a)!, /Game.*closed/);
  assert.match(closedWhy(undefined, a)!, /closed/);
});

test("the windows on a database stay when their connection closes", () => {
  const read = (path: string) => readFileSync(new URL(`../../src/features/legacy/${path}`, import.meta.url), "utf8");
  assert.doesNotMatch(read("RowDrops.tsx"), /index=\{open\[0\]/);
  assert.match(read("DbTables.tsx"), /if \(!connection\) return <>\{editors\}<\/>;/);
  for (const file of ["MobEditor.tsx", "DbSync.tsx", "SkillEditor.tsx"]) {
    assert.match(read(file), /useDbWindow\(/, file);
    assert.match(read(file), /onClose=\{win\.close\}/, `${file}: Escape, X and a click outside`);
    assert.doesNotMatch(read(file), /onClick=\{onClose\}/, `${file}: Close`);
    assert.match(read(file), /\{ save: true \}/, file);
    assert.match(read(file), /\{win\.writing\}/, file);
  }
});

test("a grade is looked up only after its bags were read, and no answer of another database is shown", () => {
  const view = readFileSync(new URL("../../src/features/legacy/GradesView.tsx", import.meta.url), "utf8");
  assert.match(view, /load\(\)\.then\(\(read\) => \(read && ask !== undefined/);
  assert.equal(view.match(/if \(asked !== open\.current\) return/g)?.length, 4, "both answers and both refusals");
});

test("a window on a database closes only when no save runs, and asks before typed values go", () => {
  const none = { saving: false, away: false, unsaved: null };
  assert.equal(closing(none), "close");
  assert.equal(closing({ ...none, unsaved: "1 change" }), "ask");
  assert.equal(closing({ ...none, unsaved: "1 change", saving: true }), "stay", "its answer must reach the user");
  assert.equal(closing({ ...none, away: true }), "stay", "a question or the connect dialog has the keys");
});

test("Connect… from a window starts with that window's connection", () => {
  assert.match(readFileSync(new URL("../../src/features/legacy/DbConnect.tsx", import.meta.url), "utf8"), /const first = of \?\? \(saved \?/);
  assert.match(readFileSync(new URL("../../src/features/legacy/useDbWindow.tsx", import.meta.url), "utf8"), /<DbConnect archiveId=\{archiveId\} of=\{connection\} saved/);
});

test("a comparison and its picks are for one database, and are read again after a reconnect, also under Grades", () => {
  const sync = readFileSync(new URL("../../src/features/legacy/DbSync.tsx", import.meta.url), "utf8");
  assert.match(sync, /const reread = async \(\) => \{\s+setPlan\(null\);\s+if \(!compared\) return;/);
  assert.match(sync, /setCompared\(null\);[^\n]*\n\s+setPicked\(new Set\(\)\);\s+if \(!grades && index >= 0\)/);
});

test("the items of a grade are missing for a reason that is said, and only where they are missing", () => {
  const [mine, other] = [{ clientId: 3 }, { clientId: 4 }];
  // A client's list: its own database, no other client's.
  assert.equal(gradesDatabase([other, mine], 3), mine);
  assert.equal(noItemsWhy([other, mine], 3), null);
  for (const open of [[], [other]]) assert.match(noItemsWhy(open, 3)!, /^Connect this client's database/);
  // A file of the disk: the one that is open.
  assert.equal(gradesDatabase([other], 0), other);
  assert.equal(noItemsWhy([other], 0), null);
  assert.match(noItemsWhy([], 0)!, /^Connect a client's database/);
  assert.match(noItemsWhy([mine, other], 0)!, /^More than one database/);
});
