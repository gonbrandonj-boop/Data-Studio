// The Properties panel as the row's own form (src/features/table/recordForm.ts, FormGroups.tsx): which groups and
// fields a row shows, which columns that leaves, what a typed value writes, and that the panel writes a field only
// as one change to every place it is stored in.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { byteLists, choiceOptions, controlOf, fieldEdits, fieldId, flipped, formGroups, hasForm, hexOf, isFindKey, laidOut, leftover, narrowed, oldShown, onlyFields, readKey, rowFooter, rowKeyOf, savedColumns, textsBeside, savedDiffers, savedWords, SCRUB, scrubbed, usedBy, type Item } from "../../src/features/table/recordForm.ts";
import { lookOf } from "../../src/features/table/modelLook.ts";
import { checkField, isBound, readField, storedField, writeField, type Get } from "../../src/features/record/form.ts";
import type { Step } from "../../src/lib/api.ts";

/** A one-handed sword (type 1, id 11): a few of its columns, and bytes of its record. */
const sword = (over: Record<string, string> = {}): Get => {
  const held: Record<string, string> = {
    '["key"]': "267", '["name"]': "Bastard Sword", '["name_text"]': "Bastard Sword", '["description"]': "A long blade.", '["required_level"]': "5", '["family"]': "6",
    '["jobs",0]': "1", '["jobs",1]': "1", '["jobs",2]': "0", '["jobs",3]': "1", '["jobs",4]': "0", '["jobs",5]': "0",
    '["fixed_record",4]': "5", '["fixed_record",5]': "0", '["fixed_record",6]': "6",
    '["fixed_record",7]': "1", '["fixed_record",8]': "1", '["fixed_record",9]': "0", '["fixed_record",10]': "1", '["fixed_record",11]': "0", '["fixed_record",12]': "0",
    '["fixed_record",42]': "23", '["fixed_record",43]': "0", '["fixed_record",44]': "3", '["fixed_record",45]': "0",
    ...over,
  };
  return (path: Step[]) => held[JSON.stringify(path)];
};
const type = (path: Step[]): string | undefined => (path[0] === "fixed_record" ? "ubyte" : path[0] === "name" || path[0] === "name_text" || path[0] === "description" ? "string" : path[0] === "jobs" ? "ubyte" : "ushort");
const fieldsOf = (get: Get) => formGroups("Item", get).fields;
const named = (get: Get, label: string) => fieldsOf(get).find((f) => f.label === label)!;

test("a type has a form here when the record editor has one for it; a quest keeps its own", () => {
  assert.equal(hasForm("Item"), true);
  assert.equal(hasForm("Quest"), false);
  assert.equal(hasForm("NoSuchType"), false);
  assert.deepEqual(byteLists("Item"), ["fixed_record"]);
  assert.deepEqual(byteLists("Quest"), []);
  assert.deepEqual(byteLists("NoSuchType"), []);
  assert.deepEqual(formGroups("Quest", sword()), { groups: [], fields: [] });
});

test("the row's own groups, with only the fields the row has a place for", () => {
  const { groups, fields } = formGroups("Item", sword());
  assert.deepEqual(groups.map((g) => g.name), ["General", "Requirements", "Combat"]);
  const look = groups[0]!;
  assert.deepEqual(look.items.map((i) => (i.kind === "field" ? [i.field.label, i.control] : i.set)), [["Name", "text"], ["Description", "long"]]); // no icon, model or colour: the row here holds none
  const who = groups[1]!;
  assert.deepEqual(who.items.map((i) => (i.kind === "field" ? `${i.field.label}:${i.control}` : `${i.set}:${i.fields.length}`)), ["Required level:text", "Faction:choice", "Classes:6"]);
  assert.equal(who.count, 8);
  assert.equal(fields.some((f) => f.control === "list"), false);
  // Without the record's bytes the fields stored only there are not shown, and nothing else is lost.
  const bare = formGroups("Item", (path) => (path[0] === "fixed_record" ? undefined : sword()(path)));
  assert.deepEqual(bare.groups.map((g) => g.name), ["General", "Requirements"]);
});

test("how each kind of field is edited", () => {
  assert.equal(controlOf({ label: "a", at: [["a"]] }), "text");
  assert.equal(controlOf({ label: "a", at: [["a"]], options: [[0, "None"]] }), "choice");
  assert.equal(controlOf({ label: "a", at: [["a"]], control: "flag" }), "flag");
  assert.equal(controlOf({ label: "a", at: [["a"]], control: "long" }), "long");
  assert.equal(controlOf({ label: "a", at: [["a"]], control: "icon" }), "elsewhere", "a picture is picked in the icon picker");
  // A model, a name's colour, a colour by number and a grade are picked in the panel itself.
  for (const c of ["model", "color", "grade", "rgb"] as const) assert.equal(controlOf({ label: "a", at: [["a"]], control: c }), c);
  assert.equal(controlOf({ label: "a", at: [["a"]], control: "model", options: [[0, "None"]] }), "model", "its picker comes before a list of names");
  assert.deepEqual(choiceOptions({ label: "a", at: [["a"]], options: [[0, "None"], [2, "Two"]] }, "2").map(([n]) => n), ["0", "2"]);
  assert.deepEqual(choiceOptions({ label: "a", at: [["a"]], options: [[0, "None"], [2, "Two"]] }, "9")[0], ["9", "9"]); // a number the list has no name for stays what it is
  assert.equal(flipped("0"), "1");
  assert.equal(flipped("1"), "0");
  assert.equal(flipped("7"), "0");
});

test("a column stored under a shown field is not listed again; the rest are the row's identity and one group", () => {
  const get = sword();
  const used = usedBy(fieldsOf(get), get);
  for (const key of ["name", "name_text", "description", "required_level", "family", "jobs", "fixed_record"]) assert.equal(used({ key }), true, key);
  assert.equal(used({ key: "stack_maximum" }), false);
  assert.equal(used({ key: "key" }), false);
  assert.equal(used({ key: "job_0", partOf: "jobs" }), true);
  const columns = [{ key: "key" }, { key: "name" }, { key: "stack_maximum" }, { key: "model" }, { key: "fixed_record" }, { key: "quality" }];
  const groups = [{ name: "Identity", cols: [0] }, { name: "Text", cols: [1] }, { name: "Numbers", cols: [5, 2, 3] }, { name: "Lists and records", cols: [4] }];
  assert.deepEqual(leftover(groups, columns, used), [{ name: "Identity", cols: [0] }, { name: "Other values", cols: [2, 3, 5] }]);
  assert.deepEqual(leftover([{ name: "Text", cols: [1] }], columns, used), []);
});

test("the field search keeps a group whose name answers whole, and of another the fields that answer", () => {
  const { groups } = formGroups("Item", sword());
  assert.equal(narrowed(groups, "  "), groups);
  assert.deepEqual(narrowed(groups, "attack").map((g) => [g.name, g.count]), [["Combat", groups[2]!.count]]);
  const classes = narrowed(groups, "fighter");
  assert.deepEqual(classes.map((g) => g.name), ["Requirements"]);
  assert.deepEqual(classes[0]!.items.map((i) => (i.kind === "flags" ? i.fields.map((f) => f.label) : i.field.label)), [["Fighter / Warrior"]]);
  assert.deepEqual(narrowed(groups, "no such field"), []);
});

test("a typed value goes to every place of its field that does not hold it yet, or is refused with its reason", () => {
  const get = sword();
  // The level is a column and two bytes of the record.
  assert.deepEqual(fieldEdits(named(get, "Required level"), get, "70", type), { value: "70", edits: [{ path: ["required_level"], text: "70" }, { path: ["fixed_record", 4], text: "70" }] });
  // Only in the record, as two bytes: 300 over an attack of 23 is a spread of 277, 21 and 1.
  assert.deepEqual(fieldEdits(named(get, "Max attack"), get, "300", type), { value: "300", edits: [{ path: ["fixed_record", 44], text: "21" }, { path: ["fixed_record", 45], text: "1" }] });
  // What is there already is not written again.
  assert.deepEqual(fieldEdits(named(get, "Min attack"), get, "23", type), { value: "23", edits: [] });
  assert.deepEqual(fieldEdits(named(get, "Name"), get, "Bastard Sword", type), { value: "Bastard Sword", edits: [] });
  // A name whose second place differs is brought into line by writing the first.
  const split = sword({ '["name_text"]': "Old" });
  assert.deepEqual(fieldEdits(named(split, "Name"), split, "Bastard Sword", type), { value: "Bastard Sword", edits: [{ path: ["name_text"], text: "Bastard Sword" }] });
  const refused = fieldEdits(named(get, "Min attack"), get, "sharp", type);
  assert.ok("why" in refused && refused.why.length > 0);
  const tooMuch = fieldEdits(named(get, "Max attack"), get, "70000", type);
  assert.ok("why" in tooMuch);
});

test("an item's lowest and highest attack: shown as the tooltip says them, stored as the attack and its spread", () => {
  // The sword holds attack 23 and spread 3 (item.ts; tooltip.ts "attack-power a - a+spread"): 23 to 26.
  const get = sword();
  const least = named(get, "Min attack"), most = named(get, "Max attack");
  assert.deepEqual([readField(least, get), readField(most, get)], ["23", "26"]);
  const rec = (byte: number, text: string) => ({ path: ["fixed_record", byte], text });
  // The lowest typed leaves the highest where it is: what it gives up goes to the spread, in the same change.
  assert.deepEqual(fieldEdits(least, get, "20", type), { value: "20", edits: [rec(42, "20"), rec(44, "6")] });
  assert.deepEqual(fieldEdits(least, get, "26", type), { value: "26", edits: [rec(42, "26"), rec(44, "0")] });
  assert.deepEqual(fieldEdits(least, get, "23", type), { value: "23", edits: [] });
  assert.deepEqual(fieldEdits(least, get, "27", type), { why: "must be 26 or less: Max attack is 26. Raise it first" });
  assert.ok("why" in fieldEdits(least, get, "-1", type));
  // The highest typed is written as how far it is above the lowest.
  assert.deepEqual(fieldEdits(most, get, "300", type), { value: "300", edits: [rec(44, "21"), rec(45, "1")] });
  assert.deepEqual(fieldEdits(most, get, "26", type), { value: "26", edits: [] });
  assert.deepEqual(fieldEdits(most, get, "23", type), { value: "23", edits: [rec(44, "0")] });
  assert.deepEqual(fieldEdits(most, get, "22", type), { why: "must be 23 or more: Min attack is 23. Lower it first" });
  assert.deepEqual(fieldEdits(most, get, "65558", type), { value: "65558", edits: [rec(44, "255"), rec(45, "255")] });
  assert.deepEqual(fieldEdits(most, get, "65559", type), { why: "must be 65558 or less: it is stored as how far it is above Min attack (23), 65535 at most" });
  assert.ok("why" in fieldEdits(most, get, "sharp", type));
  // A number written another way is the same number: never its text as the spread.
  assert.deepEqual(fieldEdits(most, get, "0x20", type), { value: "32", edits: [rec(44, "9")] });
  assert.deepEqual(fieldEdits(least, get, "+20", type), { value: "20", edits: [rec(42, "20"), rec(44, "6")] });
  // A spread the lowest cannot hand its whole number to: the two are 65,535 apart at most.
  const wide = sword({ '["fixed_record",44]': "255", '["fixed_record",45]': "255" });
  assert.equal(readField(named(wide, "Max attack"), wide), "65558");
  assert.deepEqual(fieldEdits(named(wide, "Min attack"), wide, "22", type), { why: "must be 23 or more while Max attack is 65558: how far apart they are is stored, 65535 at most. Lower Max attack first" });
  assert.deepEqual(fieldEdits(named(wide, "Min attack"), wide, "30", type), { value: "30", edits: [rec(42, "30"), rec(44, "248")] });
  // Unchecked text writes nothing, never a number that was not asked for.
  assert.deepEqual(writeField(most, get, "5"), []);
  assert.deepEqual(writeField(least, get, "99"), []);
  assert.deepEqual(writeField(most, get, "sharp"), []);
  // One edit of the lowest is one field that differs from the saved row: the highest still shows 26.
  const edited = sword({ '["fixed_record",42]': "20", '["fixed_record",44]': "6" });
  assert.deepEqual([...savedDiffers(fieldsOf(edited), edited, get)], [[fieldId(named(edited, "Min attack")), "23"]]);
  // Put back, the row is byte for byte as it was.
  assert.deepEqual(fieldEdits(named(edited, "Min attack"), edited, "23", type), { value: "23", edits: [rec(42, "23"), rec(44, "3")] });
});

test("a bound number never writes what its place cannot hold, and says only advice that helps", () => {
  const rec = (byte: number, text: string) => ({ path: ["fixed_record", byte], text });
  const type = () => undefined;
  // Unchecked text (a caller that skipped the check): nothing, never the number folded into two bytes.
  const far = sword({ '["fixed_record",42]': "100", '["fixed_record",43]': "0", '["fixed_record",44]': "50", '["fixed_record",45]': "0" });
  assert.deepEqual(writeField(named(far, "Max attack"), far, "65636"), [], "a spread of 65,536 would be written as 0");
  assert.deepEqual(writeField(named(far, "Max attack"), far, "65635"), [rec(44, "255"), rec(45, "255")]);
  const top = sword({ '["fixed_record",42]': "255", '["fixed_record",43]': "255", '["fixed_record",44]': "255", '["fixed_record",45]': "255" });
  assert.deepEqual(writeField(named(top, "Min attack"), top, "0"), [], "a spread of 131,070 would be written as 65,534");
  assert.match(checkField(named(top, "Min attack"), top, "0", type) ?? "", /^must be 65535 or more while Max attack is 131070/);
  assert.deepEqual(writeField(named(top, "Min attack"), top, "65535"), [rec(42, "255"), rec(43, "255"), rec(44, "255"), rec(45, "255")]);
  // "Lower it first" is said of a number the other could make room for; none makes room for one under 0.
  const none = sword({ '["fixed_record",42]': "0", '["fixed_record",44]': "0" });
  assert.equal(checkField(named(none, "Max attack"), none, "-1", type), "must be 0 or more: Min attack is 0");
  assert.equal(checkField(named(far, "Max attack"), far, "90", type), "must be 100 or more: Min attack is 100. Lower it first");
  // The record editor reads a refused one again when the other's box is left, never while it is typed in: "120"
  // passes 1 and 12, and neither is a number to write the waiting one against.
  const editor = readFileSync("src/features/record/RecordEditor.tsx", "utf8");
  assert.match(editor, /if \(!rec \|\| document\.activeElement\?\.hasAttribute\("data-bound"\)\) return;/);
  assert.match(editor, /if \(isBound\(f\)\) setLeft\(\(n\) => n \+ 1\);/);
  assert.match(editor, /\}, \[draft, left\]\);/);
  assert.match(readFileSync("src/features/record/FormFields.tsx", "utf8"), /data-bound=\{isBound\(f\) \? "" : undefined\} onBlur=\{isBound\(f\) \? \(\) => form\.settle\(f\) : undefined\}/);
  // Properties: a bound number typed while the other's change is on its way is not refused by the row as drawn.
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  assert.match(form, /const now = bound && `\$\{info\.tableId\}\|\$\{JSON\.stringify\(s\.rows\.list\)\}\|\$\{s\.row\.index\}` === shownAt\.current \? latest\.current\.form : s\.form;/, "by the row as drawn now, not as it was when the typing began");
  assert.match(form, /const why = "why" in check && !\(bound && pending\.current\.size > 0\) \? check\.why : null;/);
  // A change that ends lets go of what it held, by its own number: never of a later change that holds the same text.
  assert.match(form, /const release = \(id: string, n: number\) => pending\.current\.get\(id\)\?\.n === n &&/);
  assert.match(form, /const mine = hold\(id, at, text\);/);
  assert.match(form, /release\(id, mine\);/);
  // The database's highest attack is its two numbers added, compared with the one shown and offered whole.
  const db = readFileSync("src/features/record/useDbRow.ts", "utf8");
  assert.match(db, /const sum = String\(Number\(own\.text\) \+ Number\(under\.text\)\);\s*return \{ agrees: sum === readField\(f, get\), text: sum, low: false \};/);
});

test("a changed number shows what it was saved as in its own box, only where both fit whole", () => {
  assert.equal(oldShown("19", "20", "one"), "19");
  assert.equal(oldShown("19", "20", "pair"), "19");
  assert.equal(oldShown("1200", "1500", "pair"), null, "no room beside each other: never half a number");
  assert.equal(oldShown("1200", "1500", "one"), "1200");
  assert.equal(oldShown("19", "20", "cell"), null);
  assert.equal(oldShown(undefined, "20", "one"), null, "as saved");
  assert.equal(oldShown("Old name", "New", "one"), null, "numbers only: a text has its own line in the Edits view");
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  assert.match(form, /const old = !p\.wasShown && here === null && item\.control === "text" \? oldShown\(p\.was\?\.get\(idOf\(f\)\), value, how\) : null;/, "not over typed text, and not in the Edits view, which has its own line");
  assert.match(form, /<div className="relative min-w-0 flex-1">\s*\{input\}/, "always wrapped: a box that gained a wrapper would lose the keyboard");
});

test("a number's name dragged sideways moves the number: after a slack, a step at a time, never under 0, written once", () => {
  assert.deepEqual(SCRUB, { slack: 4, step: 4, coarse: 10 });
  assert.deepEqual([0, 3, 4, 9, -8, -400].map((dx) => scrubbed(19, dx, false)), [19, 19, 20, 21, 17, 0]);
  assert.deepEqual([4, 8, -4].map((dx) => scrubbed(19, dx, true)), [29, 39, 9]);
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  assert.match(form, /if \(!s\.moved && Math\.abs\(dx\) < SCRUB\.slack\) return;/, "a press that does not move changes nothing");
  assert.match(form, /if \(s\?\.moved && live\.current\?\.id === idOf\(f\)\) end\(live\.current, true\);/, "one change when the drag ends, checked as typed text is");
  assert.match(form, /if \(s\?\.moved && live\.current\?\.id === idOf\(f\)\) setSession\(null\); \/\/ a drag the system took away writes nothing/);
  // The drag goes on from what stands in the box, typed text included: never from the row's older number over it.
  assert.match(form, /const typedNow = live\.current\?\.id === idOf\(f\) \? live\.current\.text : value;\s*if \(!\/\^\\d\+\$\/\.test\(typedNow\)\) return;\s*scrub\.current = \{ id: idOf\(f\), x: e\.clientX, base: Number\(typedNow\), moved: false \};/);
  assert.match(form, /editable && !p\.wasShown && item\.control === "text" && \/\^\\d\+\$\/\.test\(value\) && checkField\(item\.field, form\.get, "x", form\.typeOf\) !== null/, "whole numbers in a plain box only");
});

test("Ctrl+Shift+F is Properties' field search, by the key's place too; the grid's Ctrl+F stays its own", () => {
  const key = (over: object) => ({ key: "F", code: "KeyF", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false, isComposing: false, repeat: false, ...over });
  assert.equal(isFindKey(key({})), true);
  assert.equal(isFindKey(key({ key: "а", code: "KeyF" })), true, "a layout whose F is another letter");
  assert.equal(isFindKey(key({ shiftKey: false })), false);
  assert.equal(isFindKey(key({ altKey: true })), false, "AltGr is Ctrl+Alt");
  assert.equal(isFindKey(key({ repeat: true })), false);
  assert.match(readFileSync("src/features/table/keys.ts", "utf8"), /if \(key === "f"\) return e\.shiftKey \? null : \{ type: "find" \};/, "the grid leaves the key with Shift to the panel");
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /if \(!isFindKey\(e\) \|\| e\.defaultPrevented \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;/);
  assert.match(panel, /const box = e\.target instanceof Element \? e\.target\.closest\("input, textarea, select, \[contenteditable\]"\) : null;\s*if \(box && !box\.closest\('aside\[aria-label="Record"\]'\)\) return;/, "text typed in the grid or a filter keeps the keyboard");
  assert.match(panel, /onIsolate=\{p\.docked \? scope : undefined\}/, "Alt with a press on a group's name shows it alone");
});

test("a bound field as the row stores it: its own number, its own places, under that number's name", () => {
  const get = sword();
  const least = named(get, "Min attack"), most = named(get, "Max attack");
  const spread = storedField(most), attack = storedField(least);
  assert.deepEqual([spread.label, readField(spread, get), isBound(spread)], ["Attack spread", "3", false]);
  assert.deepEqual([attack.label, readField(attack, get), isBound(attack)], ["Min attack", "23", false]);
  assert.equal(storedField(most), spread, "one object for a field");
  assert.deepEqual(spread.at, most.at);
  // The attack moved alone takes the highest with it: the spread stays.
  assert.deepEqual(fieldEdits(attack, get, "300", type), { value: "300", edits: [{ path: ["fixed_record", 42], text: "44" }, { path: ["fixed_record", 43], text: "1" }] });
  assert.deepEqual(fieldEdits(spread, get, "9", type), { value: "9", edits: [{ path: ["fixed_record", 44], text: "9" }] });
  const name = named(get, "Name");
  assert.equal(storedField(name), name);
  assert.equal(isBound(most) && isBound(least), true);
});

test("lists read beside a row are that row's at one revision of the table", () => {
  const row = { index: 3, step: 3 as Step };
  assert.notEqual(readKey(1, ["items"], row, 4), readKey(1, ["items"], row, 5));
  assert.equal(rowKeyOf(1, ["items"], row), rowKeyOf(1, ["items"], { ...row }));
  assert.notEqual(rowKeyOf(1, ["items"], row), rowKeyOf(1, ["items"], { index: 4, step: 4 }));
  assert.notEqual(rowKeyOf(1, ["items"], row), rowKeyOf(2, ["items"], row));
});

test("the panel writes a field as one change of its own row, and says text it could not write", () => {
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  // One write, of every place together, queued behind a running save or change, from the row as it is read at that moment.
  // The write itself is one function, the form's and the tried value's under an item's model (fieldWrite.ts).
  const write = readFileSync("src/features/table/fieldWrite.ts", "utf8");
  assert.match(form, /const done = await writeFieldNow\(info\.tableId, rows, r, form\.get, f, base, text, said, \(\.\.\.a\) => latest\.current\.run\(\.\.\.a\)\);/);
  assert.match(write, /const now = await readRowNow\(tableId, rows\.list, r, like\);/);
  assert.match(write, /const at = \{ path: now\.path, rows: \{ list: rows\.list, count: now\.count \}, seen: now\.seen \};/);
  assert.match(write, /typedSet\(tableId, at, said, undefined, \(seen\) => api\.tableSetFields\(tableId, at\.path, done\.edits\.map/);
  assert.match(write, /return \(await run\(set, undefined, undefined, true\)\) \? \{ value: done\.value \} : \{ refused: true \};/);
  assert.equal(write.match(/\bapi\.\w+\(/g)?.length, 1); // no other backend call that writes
  assert.equal(form.match(/\bapi\.\w+\(/g), null, "the form itself calls the backend nowhere");
  // Refused, with the text, when the rows moved, when the value changed under the typing, when it is no value of the field, when the read fails.
  assert.match(write, /if \(!now \|\| now\.count !== rows\.count\) return \{ lost: "was not written: the rows moved" \};/);
  assert.match(write, /if \(base !== null && \(readField\(f, now\.get\) \?\? ""\) !== base\) return \{ lost: "changed while you typed" \};/);
  assert.match(write, /if \("why" in done\) return \{ lost: done\.why \};/);
  assert.match(form, /if \("lost" in done\) return lost\(done\.lost\);/);
  assert.match(form, /const lost = \(why: string\) => latest\.current\.toast\("error", `\$\{f\.label\} \$\{why\}\. \$\{notApplied\(text\)\}`, true\);/);
  assert.match(form, /catch \(e\) \{\n        lost\(`was not written: \$\{errorMessage\(e\)\}`\);/);
  assert.match(form, /return latest\.current\.toast\("error", notApplied\(said\), true\);/);
  // The form's changes go one after the other.
  assert.match(form, /return \(turn\.current = turn\.current\.then\(job, job\)\);/);
  // Typed text ends once, goes to the row it was typed on when another row is shown or the panel goes, and is typed on from what is being written.
  assert.match(form, /if \(live\.current !== s\) return;/);
  assert.match(form, /void change\(s\.field, s\.rows, s\.row, s\.base, s\.text\);/);
  assert.match(form, /if \(s && sessionRow !== shownRow\) ending\.current\(s, true\);/);
  assert.match(form, /if \(s && s\.text !== s\.base\) ending\.current\(s, true\);/);
  assert.match(form, /const held = pending\.current\.get\(idOf\(f\)\);\s*return \(held\?\.row === shownRow \? held\.text : undefined\) \?\? readField\(f, form\.get\) \?\? "";/); // a second press sees the first at once
  // What is on its way to one row is never drawn on, or typed on from, another row shown meanwhile.
  assert.match(form, /const at = `\$\{info\.tableId\}\|\$\{JSON\.stringify\(rows\.list\)\}\|\$\{r\.index\}`;\s*const mine = hold\(id, at, text\);/);
  assert.match(form, /!gone\.current && shownAt\.current === at && \(readField\(f, latest\.current\.form\.get\) \?\? ""\) !== done\.value/);
  assert.match(form, /onClick=\{\(\) => set\(f, flipped\(shown\(f\)\)\)\}/);
  assert.match(form, /const base = shown\(f\);/);
  assert.match(form, /onBlur: \(\) => live\.current\?\.id === idOf\(f\) && end\(live\.current, true\),/);
  assert.match(form, /if \(why !== null && !leaving\) return latest\.current\.toast\("warn"/);
  assert.match(form, /if \(why !== null\) return latest\.current\.toast\("error", `\$\{s\.field\.label\} \$\{why\}\. \$\{notApplied\(s\.text\)\}`, true\);/);
  assert.match(form, /e\.nativeEvent\.isComposing/);
  assert.doesNotMatch(form, /(disabled|readOnly)[^\n]{0,40}fresh/); // no field is switched off while the row is read again: the keyboard stays in it
  assert.match(form, /const labelId = `\$\{uid\}-\$\{gi\}-\$\{ii\}`;/); // an id in a list of ids has no space
  assert.match(form, /const open = p\.single \|\| p\.searching \|\| /); // a search opens a closed group
  const hook = readFileSync("src/features/table/useRecordForm.ts", "utf8");
  assert.match(hook, /if \(!row \|\| row\.index !== at\.index \|\| row\.step !== at\.step\) return null;/); // another row stands there now
  assert.match(hook, /if \(lists\.some\(\(\[, v\]\) => v\.tableRevision !== head\.tableRevision\)\) return null;/); // the row and its bytes are of one revision
  assert.match(hook, /seen: seenAt\(head\)/);
  assert.match(hook, /if \(!views\) return "reading";\n    if \(failed\) return "unread";/); // no form over a list that could not be read
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /onEditing\(editing \|\| typing\);/); // the grid's keys and auto-save wait while a form field is typed in
  assert.match(panel, /const left = shownForm \? leftover\(every, columns, shownForm\.used\) : every;/);
  assert.match(panel, /const raw = byColumns\.has\(listKey\);/); // each list has its own
  assert.match(panel, /label=\{raw \? "Show the row's own groups" : "Show every column under its own name, as the table stores it"\}/); // every column stays in reach
  assert.match(panel, /more=\{tie !== "close" \? p\.more : undefined\}/); // the enchant material's name stays under the description
  assert.match(panel, /form === "unread" && <p role="status"/);
});

test("a colour number is shown in the well by its low three bytes", () => {
  assert.equal(hexOf("0"), "#000000");
  assert.equal(hexOf("255"), "#0000ff");
  assert.equal(hexOf("16711680"), "#ff0000");
  assert.equal(hexOf(String(0xff123456)), "#123456", "the fourth byte is not the well's");
  assert.equal(hexOf("-1"), "#ffffff", "a signed column's -1");
  assert.equal(hexOf(""), "#000000");
  assert.equal(hexOf("abc"), "#000000");
  assert.equal(hexOf("12.9"), "#00000c");
});

test("a model looked at in the panel's picker is drawn by its own row's stage only", () => {
  const edits = [{ path: ["model"] as Step[], text: "7" }];
  const look = { tableId: 3, row: 12, edits };
  assert.equal(lookOf(look, 3, 12), edits, "the same list each time: the stage is not asked again for nothing");
  assert.equal(lookOf(look, 3, 13), null, "another row");
  assert.equal(lookOf(look, 4, 12), null, "the same place of another table");
  assert.equal(lookOf(look, 3, undefined), null);
  assert.equal(lookOf(null, 3, 12), null);
});

test("the panel's pickers write as its other fields do, and the model picker writes nothing while it looks", () => {
  const groups = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  // A colour pressed is one change at once; the one that is set already writes nothing.
  assert.match(groups, /onClick=\{\(\) => value !== String\(n\) && set\(f, String\(n\)\)\}/);
  // The well's colour is typed text: written when the well is left, as a number box's text is.
  assert.match(groups, /onChange=\{\(e\) => typed\(f, String\(parseInt\(e\.target\.value\.slice\(1\), 16\)\)\)\}/);
  assert.match(groups, /onChoose=\{\(model\) => \(live\.current\?\.id === idOf\(f\) && \(live\.current = null, setSession\(null\)\), set\(f, String\(model\)\)\)\}/, "a model chosen is written once, not also as typed text");
  const model = readFileSync("src/features/table/FormModel.tsx", "utf8");
  assert.doesNotMatch(model, /tableSet|table_set|api\./, "the picker itself writes nothing");
  assert.match(model, /invoke<Choices>\("legacy_model_choices", \{ tableId, list, row, draft: \[\] \}\)/);
  assert.match(model, /useEffect\(\(\) => \(\) => lookEnd\(tableId, row\), \[tableId, row\]\);/, "a picker that goes lets the stage draw the row as it is");
  assert.match(model, /if \(choices && !\("why" in choices\) && choices\.skin\) return <>\{p\.elsewhere\}<\/>;/, "a weapon skin's model is another table's: the full editor's picker");
  assert.match(readFileSync("src/features/table/RecordCentre.tsx", "utf8"), /edits=\{look \?\? NO_EDITS\}/);
});

test("the model picker of a table that cannot be edited takes no typing, keeps the keyboard while its list is read, and the colour well's Escape cancels", () => {
  const read = (p: string) => readFileSync(p, "utf8");
  const picker = read("src/features/record/ModelPicker.tsx");
  assert.match(picker, /inputMode="numeric" disabled=\{locked\}/);
  assert.match(picker, /disabled=\{locked \|\| \(reading && !well\)\} readOnly=\{well && reading\}/, "in Properties a write does not switch the name box off under the keyboard");
  assert.match(picker, /onClick=\{\(\) => !open && !reading && show\(""\)\}/);
  assert.match(read("src/features/table/FormModel.tsx"), /well locked=\{!p\.editable\}/);
  const groups = read("src/features/table/FormGroups.tsx");
  assert.match(groups, /typing=\{here !== null\} editable=\{editable\}/);
  assert.match(groups, /type="color"[^\n]*onBlur=\{shared\.onBlur\} onKeyDown=\{\(e\) => onKey\(e, f, false\)\}/, "Escape puts the typed colour back before the panel's own Escape leaves the field");
});

test("short numbers stand beside each other, three under very short names on a line, and nothing moves from its place", () => {
  const n = (label: string): Item => ({ kind: "field", control: "text", field: { label, at: [[label]] } });
  const choice = (label: string): Item => ({ kind: "field", control: "choice", field: { label, at: [[label]] } });
  const short = (i: Extract<Item, { kind: "field" }>) => i.control === "text";
  // v31's Combat: a pair, a choice on its own line, a pair.
  assert.deepEqual(laidOut([n("Min attack"), n("Max attack"), choice("Speed"), n("Reach"), n("Defense")], short), [{ kind: "pair", at: [0, 1] }, { kind: "one", at: 2 }, { kind: "pair", at: [3, 4] }]);
  // An odd one out keeps a line of its own; a long name stands alone and pairs with nothing.
  assert.deepEqual(laidOut([n("Attack"), n("Reach"), n("Defense")], short), [{ kind: "pair", at: [0, 1] }, { kind: "one", at: 2 }]);
  assert.deepEqual(laidOut([n("Stack"), n("Purchasing price"), n("Lasts")], short), [{ kind: "one", at: 0 }, { kind: "one", at: 1 }, { kind: "one", at: 2 }]);
  // The nine bonuses: three lines of three. Two very short names are a pair; four are three and one.
  assert.deepEqual(laidOut(["HP", "SP", "MP", "STR", "DEX", "REC", "INT", "WIS", "LUC"].map(n), short), [{ kind: "three", at: [0, 1, 2] }, { kind: "three", at: [3, 4, 5] }, { kind: "three", at: [6, 7, 8] }]);
  assert.deepEqual(laidOut([n("HP"), n("SP")], short), [{ kind: "pair", at: [0, 1] }]);
  assert.deepEqual(laidOut(["HP", "SP", "MP", "STR"].map(n), short), [{ kind: "three", at: [0, 1, 2] }, { kind: "three", at: [3] }]);
  // What is no plain number (a choice, flags, a number with words under it) is one to a line, whatever its name.
  assert.deepEqual(laidOut([choice("A"), choice("B"), { kind: "flags", set: "Classes", fields: [] }], short), [{ kind: "one", at: 0 }, { kind: "one", at: 1 }, { kind: "one", at: 2 }]);
  assert.deepEqual(laidOut([n("Attack"), n("Reach")], () => false), [{ kind: "one", at: 0 }, { kind: "one", at: 1 }]);
  assert.deepEqual(laidOut([], short), []);
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  assert.match(form, /const laid = laidOut\(g\.items, short\);/);
  assert.match(form, /!cell\?\.label && otherCopy\(f, form\.get\) === null && !p\.more\?\.\[columnOf\(f\)\?\.key \?\? ""\]/, "a number with a name, a warning or an action under it keeps its line");
  assert.match(form, /how === "pair" && "@min-\[340px\]:col-span-2"/, "beside each other only where the panel has the room");
});

test("what of a row is not as last saved: the fields and the columns that differ, each with its saved value", () => {
  const lvl = { label: "Level", at: [["level"]] }, str = { label: "STR", at: [["str"]] }, gone = { label: "Gone", at: [["nowhere"]] };
  const speed = { label: "Speed", at: [["speed"]], options: [[0, "None"], [3, "Normal"]] as [number, string][] };
  const row = (v: Record<string, string>) => Object.assign((path: (string | number)[]) => v[String(path[0])], {});
  const now = row({ level: "44", str: "0", speed: "3" }), was = row({ level: "5", str: "0", speed: "0" });
  const differs = savedDiffers([lvl, str, gone, speed], now, was);
  assert.deepEqual([...differs], [[fieldId(lvl), "5"], [fieldId(speed), "0"]], "an equal field and a field with no place are left out");
  assert.equal(savedDiffers([lvl], now, now).size, 0);
  assert.equal(savedDiffers([lvl], now, row({})).size, 0, "a field the saved row has no place for is not said to differ");
  // The words a saved value is shown in.
  assert.equal(savedWords(speed, "choice", "0"), "None");
  assert.equal(savedWords(speed, "choice", "9"), "9", "a number no choice names is itself");
  assert.equal(savedWords(lvl, "flag", "0"), "No");
  assert.equal(savedWords(lvl, "flag", "1"), "Yes");
  assert.equal(savedWords(lvl, "text", ""), "(empty)");
  assert.equal(savedWords(lvl, "text", "5"), "5");
  // Columns outside the form, by key; a column a field is stored in is the field's.
  const cols = [{ key: "id" }, { key: "level" }, { key: "note" }, { key: "fresh" }];
  const cells = [{ text: "1001" }, { text: "44" }, { text: "new words" }, { text: "x" }];
  const savedCols = [{ key: "note" }, { key: "id" }, { key: "level" }], savedCells = [{ text: "old words" }, { text: "1001" }, { text: "5" }];
  assert.deepEqual([...savedColumns(cols, cells, savedCols, savedCells, (c) => c.key === "level")], [["note", "old words"]], "by key, whatever the order; the saved row's missing column is left out");
  assert.deepEqual([...savedColumns(cols, cells, savedCols, savedCells, () => false)], [["level", "5"], ["note", "old words"]]);
});

test("Edits leaves the changed fields alone, one to a line, and the form's other pins hold", () => {
  const f = (label: string, set?: string) => ({ label, at: [[label]], ...(set && { set, control: "flag" as const }) });
  const groups = [
    { name: "A", folded: true, count: 3, items: [{ kind: "field" as const, control: "text" as const, field: f("Level") }, { kind: "field" as const, control: "text" as const, field: f("STR") }, { kind: "flags" as const, set: "Classes", fields: [f("Fighter", "Classes"), f("Mage", "Classes")] }] },
    { name: "B", folded: false, count: 1, items: [{ kind: "field" as const, control: "text" as const, field: f("Price") }] },
  ];
  const ids = new Set([fieldId(f("STR")), fieldId(f("Mage", "Classes"))]);
  const left = onlyFields(groups, ids);
  assert.equal(left.length, 1, "a group with nothing changed is gone");
  assert.equal(left[0]!.folded, false, "what is left is open");
  assert.equal(left[0]!.count, 2);
  assert.deepEqual(left[0]!.items.map((i) => (i.kind === "flags" ? i.fields.map((x) => x.label) : i.field.label)), ["STR", ["Mage"]]);
  assert.deepEqual(onlyFields(groups, new Set()), []);
  const form = readFileSync("src/features/table/FormGroups.tsx", "utf8");
  assert.match(form, /if \(p\.wasShown \|\| item\.control !== "text"/, "with the saved values under them, fields stand one to a line");
  assert.match(form, /\{p\.wasShown && \(\s*\/\/ The same line and button whether the field differs or not/, "the saved value's line is in the Edits view only: an edit moves nothing in the form");
  assert.match(form, /data-form-back aria-disabled=\{was === undefined \? true : undefined\}[^\n]*onClick=\{\(\) => was !== undefined && set\(f, was\)\}/, "Put back is one change by the form's own write, and stays where it is once the field is as saved");
  assert.match(form, /if \(before && before\.id !== idOf\(f\) && before\.text !== before\.base\) end\(before, true\);/, "typed text of a field that went away is written or said, never dropped");
  assert.match(form, /if \(laidKept\.current\.row !== laidRow\) laidKept\.current = \{ row: laidRow, by: new Map\(\) \};/, "how the fields stand is kept while the row is shown: a write moves no field");
  assert.match(form, /\{blocksOf\(laidOf\(g\)\)\.map\(/);
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /const edits = only !== null && only\.at === rowAt;/, "the view is of the row it was opened on: another row shows every field");
  assert.match(panel, /if \(only\.at !== rowAt\) return setOnly\(null\);/);
  assert.match(panel, /onlyFields\(shownForm\.groups, only\.fields\)/, "the view holds the fields it has: none leaves it while it is open");
  assert.match(panel, /setOnly\(\{ at: rowAt, fields: new Set\(\[\.\.\.only\.fields, \.\.\.saved\.fields\.keys\(\)\]\)/, "a field changed while the view is open joins it");
  assert.match(panel, /searching=\{query\.trim\(\) !== "" \|\| edits\}/, "a group that was closed is open in the Edits view: no changed field is hidden");
  assert.match(panel, /aria-disabled=\{!edits && saved\.count === 0 \? true : undefined\} onClick=\{\(\) => \(edits \? setOnly\(null\) : saved\.count > 0 && setOnly\(/, "the open view is always left by its button");
  const hook = readFileSync("src/features/table/useSavedFields.ts", "utf8");
  assert.match(hook, /const at = row && info\.state\.dirty \? /, "a table without unsaved edits is not asked");
  assert.match(hook, /if \(!got \|\| got\.at !== at \|\| \(form && !form\.fresh\) \|\| \(own && !own\.fresh\)\) return READING;/, "never another row's answer, never against lists a moment old");
  assert.match(hook, /return now\.state === "reading" && last\.current\?\.row === rowKey \? last\.current\.value : now;/, "what was known of the same row stands while it is read again");
  assert.match(hook, /const timer = setTimeout\(\(\) => \{\s*api\.tableSavedRow\(/, "asked once the selection rests");
  assert.doesNotMatch(hook, /tableSet|tableApply|invoke\(/, "it only reads");
});

test("the line under Properties says where a row's unsaved fields go, and offers the table's save", () => {
  const at = { count: 3 as number | "new", table: "Item.SData", file: null as string | null, shown: false, busy: false };
  assert.equal(rowFooter({ ...at, count: 0 }), null, "a row as it was saved has no line");
  const three = rowFooter(at)!;
  assert.equal(three.text, "3 unsaved · Item.SData");
  assert.equal(three.press, true);
  assert.match(three.title, /^3 fields of this row are not in Item\.SData as last saved\. Press to see only them/);
  assert.equal(three.save, "Save to change list");
  assert.match(three.saveTitle, /in the client's change list: these 3 fields and every other unsaved edit of Item\.SData \(Ctrl\+S\)$/, "the save is the table's, of every row, and says so");
  assert.equal(three.off, null);
  const one = rowFooter({ ...at, count: 1 })!;
  assert.equal(one.text, "1 unsaved · Item.SData");
  assert.match(one.title, /^1 field of this row is not in Item\.SData as last saved\. Press to see only it,/);
  assert.match(one.saveTitle, /this field and every other/);
  // A table opened from a file on the disk is saved over that file.
  const file = rowFooter({ ...at, file: "D:\\x\\Item.SData" })!;
  assert.equal(file.save, "Save file");
  assert.match(file.saveTitle, /^Save the table over D:\\x\\Item\.SData: /);
  // A row with no saved values has no fields to show alone: it says so and is no button.
  const added = rowFooter({ ...at, count: "new" })!;
  assert.equal(added.text, "New row · Item.SData");
  assert.equal(added.press, false);
  assert.match(added.saveTitle, /: this row and every other unsaved edit/);
  // While only the edited fields are shown the same place leads back, also once every one of them is put back.
  const shown = rowFooter({ ...at, shown: true })!;
  assert.deepEqual([shown.text, shown.title, shown.press, shown.off], ["Properties", "Show every field again", true, null]);
  const putBack = rowFooter({ ...at, count: 0, shown: true })!;
  assert.deepEqual([putBack.text, putBack.press, putBack.off], ["Properties", true, "This row is as it was saved"]);
  assert.equal(rowFooter({ ...at, busy: true })!.off, "The table is busy: wait for it");

  const line = readFileSync("src/features/table/RowFooter.tsx", "utf8");
  assert.match(line, /aria-disabled=\{said\.off !== null \? true : undefined\} title=\{said\.off \?\? said\.saveTitle\} onClick=\{\(\) => said\.off === null && p\.onSave\(\)\}/, "off, the save keeps the keyboard, says why and does nothing");
  assert.doesNotMatch(line, /\sdisabled=/);
  assert.match(line, /return \(\) => \{ if \(el\?\.contains\(document\.activeElement\)\) home\.current\(\); \};\s*\}, \[\]\);/, "the keyboard is never left on a line that went: asked as the line itself goes, while it is still in the page");
  assert.doesNotMatch(line, /return null/, "it is the panel that takes the line out, whole (seen in the window: a line that emptied itself had lost the keyboard by then)");
  assert.equal(three.lead, "3 unsaved");
  assert.match(line, /\{said\.lead\}\{said\.text !== said\.lead && <span className="@max-\[359px\]\/props:sr-only">/, "the narrowest panel shows the count; the table's name is still read out, and in the hint");
  assert.equal((line.match(/<button /g) ?? []).length, 1, "the left side is one button in every state: the keyboard is never on something that is swapped away");
  assert.match(line, /aria-pressed=\{p\.shown\} aria-disabled=\{said\.press \? undefined : true\} onClick=\{\(\) => said\.press && p\.onShow\(\)\}/);
  assert.match(line, /at\.scrollIntoView\(\{ block: "nearest" \}\)/, "the field being typed in stays in sight when the line comes");
  // Everything the save writes is named, as the head's own hint names it.
  assert.equal(textsBeside("SData, texts from Item_Text.csv"), "Item_Text.csv");
  assert.equal(textsBeside("SData"), null);
  assert.match(readFileSync("src/features/table/FileHeader.tsx", "utf8"), /const beside = \/texts from \(\.\+\)\$\/\.exec\(info\.format\)\?\.\[1\];/, "the same reading of the format as the head's");
  assert.match(rowFooter({ ...at, file: "D:\\x\\Item.SData", also: "Item_Text.csv" })!.saveTitle, /^Save the table over D:\\x\\Item\.SData and Item_Text\.csv: /);
  assert.match(rowFooter({ ...at, half: true })!.saveTitle, /of Item\.SData\. The client's map edits of this tab are kept in the client's change list too \(Ctrl\+S\)$/);
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /const footer = row && tie !== "close" && p\.save \? rowFooter\(\{ count: saved\.state === "new" \? "new" : saved\.count, table: tableTitle\(info\), file: info\.file, shown: edits, busy: p\.save\.busy, also: textsBeside\(info\.format\), half \}\) : null;/);
  assert.match(panel, /\{footer \? \(\s*<RowFooter said=\{footer\} shown=\{edits\} onSave=\{p\.save!\.run\} home=\{footerGone\}/);
  assert.match(panel, /onShow=\{\(\) => setOnly\(edits \? null : \{ at: rowAt, fields: new Set\(saved\.fields\.keys\(\)\), columns: new Set\(saved\.columns\.keys\(\)\) \}\)\}/, "the same view as the head's Edits");
  assert.match(panel, /const footerGone = \(\) => \{ lineWent\.current = true; p\.panelRef\.current\?\.querySelector<HTMLElement>\("\[data-form-edits\]"\)\?\.focus\(\{ preventScroll: true \}\); \};/);
  assert.match(panel, /lineWent\.current = false;\s*if \(document\.activeElement === document\.body\) p\.focusGrid\(\);/, "and where the head's Edits went with the row, the list of rows");
  assert.match(panel, /const footerKept = !footer && !!row && saved\.state === "reading" && footerWas\.current;/, "while another row's saved values are read the line's place stays as it was");
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /save=\{\{ run: \(\) => void save\.stage\(\), busy \}\}/, "the head's own save, not a second one");
});
