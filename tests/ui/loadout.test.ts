// "Try a loadout" (src/features/record/loadout.ts): what an item asks of who uses it, read from its own form, and
// what a test character is kept out by, for the row as saved and as it is now.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { blocks, fitting, jobName, levelMost, measures, meterOf, needsOf, peerTops, verdict, type Needs, type Tester } from "../../src/features/record/loadout.ts";
import type { ColumnView, RowView } from "../../src/lib/api.ts";
import { readField, type Field, type Get } from "../../src/features/record/form.ts";
import { fieldId, formGroups } from "../../src/features/table/recordForm.ts";
import type { Step } from "../../src/lib/api.ts";

/** A sword of the Light for level 5, Fighter, Defender and Archer, Normal mode; attack 23 to 26. */
const sword = (over: Record<string, string> = {}): Get => {
  const held: Record<string, string> = {
    '["key"]': "267", '["name"]': "Bastard Sword", '["name_text"]': "Bastard Sword", '["required_level"]': "5", '["family"]': "2", '["mode"]': "1",
    '["jobs",0]': "1", '["jobs",1]': "1", '["jobs",2]': "0", '["jobs",3]': "1", '["jobs",4]': "0", '["jobs",5]': "0",
    '["fixed_record",4]': "5", '["fixed_record",5]': "0", '["fixed_record",6]': "2",
    '["fixed_record",7]': "1", '["fixed_record",8]': "1", '["fixed_record",9]': "0", '["fixed_record",10]': "1", '["fixed_record",11]': "0", '["fixed_record",12]': "0", '["fixed_record",13]': "1",
    '["fixed_record",42]': "23", '["fixed_record",43]': "0", '["fixed_record",44]': "3", '["fixed_record",45]': "0",
    ...over,
  };
  return (path: Step[]) => held[JSON.stringify(path)];
};
const fieldsOf = (get: Get): Field[] => formGroups("Item", get).fields;
const needs = (get: Get): Needs => needsOf(fieldsOf(get), (f) => readField(f, get))!;
const hero: Tester = { level: 5, race: 0, job: 0, mode: 1 };

test("what a row asks is read from its own form: level, faction, mode and the six classes", () => {
  assert.deepEqual(needs(sword()), { level: 5, faction: 2, mode: 1, classes: [true, true, false, true, false, false] });
  // A row with no mode asks for none; one without its classes has nothing to test.
  const noMode = (path: Step[]) => (path[0] === "mode" || (path[0] === "fixed_record" && path[1] === 13) ? undefined : sword()(path));
  assert.equal(needs(noMode).mode, 0);
  const noClasses = (path: Step[]) => (path[0] === "jobs" || (path[0] === "fixed_record" && (path[1] as number) >= 7 && (path[1] as number) <= 12) ? undefined : sword()(path));
  assert.equal(needsOf(fieldsOf(noClasses), (f) => readField(f, noClasses)), null);
  assert.equal(needsOf([], () => undefined), null);
});

test("a character is kept out by each thing it does not meet, said with the field it is about", () => {
  const n = needs(sword());
  assert.deepEqual(blocks(n, hero), []);
  assert.deepEqual(blocks(n, { ...hero, level: 4 }), [{ part: "Required level", says: "Needs level 5" }]);
  assert.deepEqual(blocks(n, { ...hero, job: 4 }), [{ part: "Classes", says: "Not for Mage" }]);
  assert.deepEqual(blocks(n, { ...hero, race: 3 }), [{ part: "Faction", says: "Light (Human, Elf) only" }]);
  assert.deepEqual(blocks(n, { ...hero, mode: 0 }), [{ part: "Lowest mode", says: "Needs Normal mode" }]);
  assert.deepEqual(blocks(n, { level: 1, race: 2, job: 2, mode: 0 }).map((r) => r.part), ["Required level", "Classes", "Faction", "Lowest mode"]);
  // The class is named as the character's side names it.
  assert.deepEqual([jobName(4, 0), jobName(4, 3), jobName(0, 2)], ["Mage", "Pagan", "Warrior"]);
  assert.deepEqual(blocks(n, { ...hero, race: 1, job: 2 }), [{ part: "Classes", says: "Not for Ranger" }]);
  // Each faction value names its races; one the form has no name for keeps nobody out.
  const of = (faction: number, race: number) => blocks({ ...n, faction }, { ...hero, race }).some((r) => r.part === "Faction");
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 9].map((f) => [0, 1, 2, 3].map((r) => (of(f, r) ? "-" : "+")).join("")), ["+---", "-+--", "++--", "--+-", "---+", "--++", "++++", "++++"]);
  // Level 0 asks for none.
  assert.deepEqual(blocks({ ...n, level: 0 }, { ...hero, level: 1 }), []);
});

test("the character the dock starts with is one the saved row fits", () => {
  const n = needs(sword());
  assert.deepEqual(fitting(n), { level: 5, race: 0, job: 0, mode: 1 });
  assert.deepEqual(blocks(n, fitting(n)), []);
  assert.deepEqual(fitting({ level: 0, faction: 5, mode: 3, classes: [false, false, false, false, true, false] }), { level: 1, race: 2, job: 4, mode: 3 });
  // An item for no class at all: the first there is, kept out by it and said so.
  const nobody = { level: 1, faction: 6, mode: 0, classes: [false, false, false, false, false, false] };
  assert.deepEqual(blocks(nobody, fitting(nobody)), [{ part: "Classes", says: "Not for Fighter" }]);
});

test("the dock's line: a changed level first, then whether the row as it is now can be used; a risk is an edit that keeps out who could use it", () => {
  const saved = needs(sword());
  assert.deepEqual(verdict(saved, saved, hero), { text: "Eligible", risk: false, reasons: [] });
  const raised = needs(sword({ '["required_level"]': "9", '["fixed_record",4]': "9" }));
  assert.deepEqual(verdict(saved, raised, hero), { text: "Lv 5 → 9", risk: true, reasons: [{ part: "Required level", says: "Needs level 9" }] });
  const noFighter = needs(sword({ '["jobs",0]': "0", '["fixed_record",7]': "0" }));
  assert.deepEqual(verdict(saved, noFighter, hero), { text: "Restricted", risk: true, reasons: [{ part: "Classes", says: "Not for Fighter" }] });
  // Kept out of the saved row already: restricted, and no risk of this edit's making.
  assert.deepEqual(verdict(saved, saved, { ...hero, job: 5 }), { text: "Restricted", risk: false, reasons: [{ part: "Classes", says: "Not for Priest" }] });
  assert.equal(levelMost(saved, raised, hero), 80);
  assert.equal(levelMost(saved, { ...raised, level: 200 }, hero), 200);
});

test("the numbers under the character: saved, current and how far each moved, where the row has them", () => {
  const was = sword(), now = sword({ '["required_level"]': "9", '["fixed_record",4]': "9", '["fixed_record",42]': "20", '["fixed_record",44]': "6" });
  const fields = fieldsOf(now);
  // The panel knows the saved text of what differs by the field's id (recordForm.ts `savedDiffers`).
  const saved = new Map(fieldsOf(was).map((f) => [fieldId(f), readField(f, was)!]));
  const rows = measures(fields, (f) => readField(f, now), (f) => saved.get(fieldId(f)));
  assert.deepEqual(rows, [
    { label: "Required level", saved: "5", now: "9", change: "+4" },
    { label: "Min attack", saved: "23", now: "20", change: "−3" },
    { label: "Max attack", saved: "26", now: "26", change: "" },
  ]);
});

test("the dock stands under Properties' head, reads the row through its form and writes nothing", () => {
  const dock = readFileSync("src/features/table/LoadoutDock.tsx", "utf8");
  assert.doesNotMatch(dock, /writeField|fieldWrite|api\./, "a way of reading: no write of any kind");
  assert.match(dock, /const t = own \?\? fitting\(saved\);/, "until a value is chosen, a character the saved row fits");
  assert.match(dock, /was\.get\(fieldId\(f\)\) \?\? readField\(f, get\)/, "the saved row: the saved text of what differs, the row's own of the rest");
  // A row with no saved values says so, and claims no saved verdict; the dock stays open from row to row.
  assert.match(dock, /\{unsaved === "new" \? "Not saved yet" : "Not read"\}/);
  assert.match(dock, /const open = useTester\(\(s\) => s\.open\);/);
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /part === "Classes" \? '\[data-flag-set="Classes"\] \[data-flag\]' :/, "the classes' own buttons, whatever stands before them");
  assert.match(panel, /<div ref=\{fields\}[^\n]*\n\s*\{shownForm && p\.docked && tie !== "close" && <LoadoutDock fields=\{shownForm\.fields\} get=\{shownForm\.get\} was=\{saved\.fields\} unsaved=\{saved\.state === "new" \? "new" : saved\.state === "unread" \? "unread" : null\} peers=\{row \? \{ info, list: p\.rows\.list, row, columns, revision: p\.revision \} : undefined\} onReveal=\{reveal\} \/>\}/, "first in the panel's own list: it scrolls away with the form and never takes the form's room");
});

test("the bars: each number against the highest among the rows of its kind, the rows with no name left out", () => {
  const columns = ["required_level", "attack", "attack_spread", "slots", "record4c", "record50"].map((key) => ({ key }) as ColumnView);
  const row = (index: number, cells: (string | null)[], more: Partial<RowView> = {}) => ({ index, cells: cells.map((text) => (text === null ? null : { text })), ...more }) as unknown as RowView;
  const rows = [row(0, ["1", "19", "2", "0", "100", "10"]), row(1, ["40", "210", "35", "2", "90000", "9000"]), row(2, ["80", "999", "999", "6", "1", "1"], { namePlaceholder: true })];
  const tops = peerTops("ITEM", rows, columns);
  // The highest attack is the attack and its spread together, as the tooltip says it; the "???" row counts for none.
  assert.deepEqual([...tops], [["Required level", 40], ["Min attack", 210], ["Max attack", 245], ["Lapis slots", 2], ["Purchasing price", 90000], ["Selling price", 9000]]);
  assert.deepEqual([...peerTops("ITEM", [], columns)], [], "no rows: no bars");
  assert.deepEqual([...peerTops("QUEST", rows, columns)], [], "a list the Lineup has no numbers for");
  assert.deepEqual([meterOf("19", 210), meterOf("210", 210), meterOf("0", 210), meterOf("500", 210), meterOf("x", 210), meterOf("5", 0)], [9, 100, 0, 100, 0, 0]);
  // Read only while the dock is open, by the one call that reads rows; the dock itself calls nothing.
  const hook = readFileSync("src/features/table/usePeerTops.ts", "utf8");
  assert.deepEqual(hook.match(/\bapi\.\w+/g), ["api.tableView"]);
  assert.match(hook, /const key = on && info \? JSON\.stringify\(\[info\.tableId, p\.list, filter\]\) : null;/);
  assert.match(hook, /\(e: unknown\) => live && setGot\(\{ key, stamp, value: \{ failed: errorMessage\(e\) \} \}\)/, "a read that fails is said, with no bars");
  const dock = readFileSync("src/features/table/LoadoutDock.tsx", "utf8");
  assert.match(dock, /const among = usePeerTops\(open && !!now && !!saved, peers\);/, "a row the dock has nothing to say of reads nothing");
  assert.match(hook, /if \(last\?\.key === key && last\.stamp === stamp\) return setGot\(last\);/, "another row of the same kind, nothing edited since: no second read");
  assert.match(dock, /<span className="sr-only">, the highest of its kind \{top\.toLocaleString\("en-US"\)\}<\/span>/, "the bar's top is read out too");
  assert.match(dock, /Math\.max\(among\.tops\.get\(m\.label\) \?\? 0, Number\(m\.now\) \|\| 0, unsaved \? 0 : Number\(m\.saved\) \|\| 0\)/, "never shorter than the row's own two numbers");
});
