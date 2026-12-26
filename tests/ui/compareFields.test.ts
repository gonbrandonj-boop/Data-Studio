// One record in two clients, field by field (src/features/uses/fields.ts): what differs, what only one table has,
// and which values can be taken across; other formats, code pages and meanings are said and never taken silently.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compareFields, countsOf, deltaSaid, fieldsFound, saidOf, sideSaid, tablesSaid, takeable, tickedAtFirst, writesOf, type Row, type Side } from "../../src/features/uses/fields.ts";

const side = (text: string, over: Partial<Side> = {}): Side => ({ ty: "ushort", kind: "integer", text, label: null, absent: false, editable: true, title: null, step: null, ...over });
const row = (fields: Record<string, Side>, over: Partial<Row> = {}): Row => ({
  fields: Object.fromEntries(Object.entries(fields).map(([k, s]) => [k, { ...s, step: s.step ?? k }])),
  order: Object.keys(fields),
  protectedFields: ["type", "type_id"],
  oneNumber: [],
  codePage: "windows-1252",
  format: "Episode 5",
  ...over,
});

const here = row({
  type: side("1"),
  type_id: side("1"),
  name: side("Long Sword", { ty: "[ubyte]", kind: "codePage" }),
  level: side("1"),
  attack: side("10"),
  drop_item: side("1005", { label: "Silver Powder" }),
  set: side("3", { label: "Wolf set" }),
  goods: side("[2]", { kind: "list" }),
  locked: side("7", { editable: false }),
  old_only: side("4"),
  wide: side("9"),
});
const there = row(
  {
    type: side("1"),
    type_id: side("1"),
    name: side("Épée longue", { ty: "[ubyte]", kind: "codePage" }),
    level: side("1"),
    attack: side("14"),
    drop_item: side("1009", { label: "Gold Powder" }),
    set: side("3", { label: "Bear set" }),
    goods: side("[3]", { kind: "list" }),
    locked: side("8"),
    wide: side("70000", { ty: "uint" }),
    new_only: side("5"),
  },
  { codePage: "windows-1250", format: "Episode 6" },
);

test("every field is one of: the same, different, only here, only there", () => {
  const fields = compareFields(here, there);
  assert.deepEqual(fields.map((f) => [f.key, f.state]), [
    ["type", "same"], ["type_id", "same"], ["name", "differs"], ["level", "same"], ["attack", "differs"], ["drop_item", "differs"], ["set", "same"],
    ["goods", "differs"], ["locked", "differs"], ["old_only", "onlyHere"], ["wide", "differs"], ["new_only", "onlyThere"],
  ]);
  assert.deepEqual(countsOf(fields), { same: 4, differs: 6, onlyHere: 1, onlyThere: 1, cannot: 2, careful: 3, meansOther: 1 });
  assert.equal(saidOf(countsOf(fields)), "6 fields differ, 4 are the same, 1 field only this client has, 1 field only the other has.");
});

test("what cannot be taken says why, and is never written", () => {
  const fields = compareFields(here, there);
  const why = Object.fromEntries(fields.filter((f) => f.cannot).map((f) => [f.key, f.cannot]));
  assert.deepEqual(why, {
    goods: "It holds rows of its own: only their number is compared here",
    locked: "It cannot be edited in this client's table",
    new_only: "This client's table has no such field",
  });
  // A field that says which record this is differs only when the rows are not the same record; it is never taken.
  const moved = compareFields(here, row({ ...there.fields, type_id: side("2") }));
  assert.equal(moved.find((f) => f.key === "type_id")!.cannot, "It says which record this is: it is never taken across");
  const everything = new Set(fields.map((f) => f.key));
  assert.deepEqual(writesOf(fields, everything).map((w) => w.path[0]), ["name", "attack", "drop_item", "wide"]);
  assert.deepEqual(takeable(fields).map((f) => f.key), ["name", "attack", "drop_item", "wide"]);
});

test("another code page, another width and a number that names another thing are said and not ticked at first", () => {
  const fields = compareFields(here, there);
  const careful = Object.fromEntries(fields.filter((f) => f.careful).map((f) => [f.key, f.careful]));
  assert.match(careful.name!, /Text read as windows-1250 there and written as windows-1252 here/);
  assert.match(careful.wide!, /Stored as ushort here and as uint there/);
  assert.match(careful.drop_item!, /what it names there may be another record here/);
  assert.deepEqual(tickedAtFirst(fields), ["attack"], "only what has nothing to look at first");
  assert.deepEqual(writesOf(fields, new Set(tickedAtFirst(fields))), [{ path: ["attack"], text: "14" }]);
  // A field this client's row holds no value for is not ticked by itself: its table may refuse a value.
  const empty = compareFields(row({ model: side("", { absent: true }), level: side("1") }), row({ model: side("3"), level: side("2") }));
  assert.match(empty[0]!.careful!, /holds no value for it/);
  assert.deepEqual(tickedAtFirst(empty), ["level"]);
  // The same number under another name is said though the values are equal.
  assert.equal(fields.find((f) => f.key === "set")!.meansOther, true);
  assert.deepEqual(tablesSaid(here, there, countsOf(fields)), [
    "The two tables are of other formats (Episode 5 here, Episode 6 there): a field only one of them has cannot be taken across.",
    "Their texts are read as other code pages (windows-1252 here, windows-1250 there): a text taken across is written in this client's, and letters it does not have are refused.",
    "1 field holds the same number, which names another thing in each client.",
  ]);
  // Clients of other episodes say so first; one whose episode the studio does not know says nothing of it.
  const other = tablesSaid({ ...here, episode: "Episodes 4 to 6" }, { ...here, episode: "Episode 8" }, countsOf(compareFields(here, here)));
  assert.equal(other.length, 1);
  assert.match(other[0]!, /^The two clients are of other episodes \(Episodes 4 to 6 here, Episode 8 there\): the fields are matched by name/);
  assert.deepEqual(tablesSaid({ ...here, episode: "Episodes 4 to 6" }, here, countsOf(compareFields(here, here))), []);
  assert.deepEqual(tablesSaid({ ...here, episode: "Episodes 4 to 6" }, { ...here, episode: "Episodes 4 to 6" }, countsOf(compareFields(here, here))), []);
  // Two tables of one kind say nothing.
  const same = compareFields(here, here);
  assert.deepEqual(tablesSaid(here, here, countsOf(same)), []);
  assert.deepEqual(tickedAtFirst(same), []);
});

test("a value shows what it names, and nothing as nothing", () => {
  assert.equal(sideSaid(side("1005", { label: "Silver Powder" })), "1005 (Silver Powder)");
  assert.equal(sideSaid(side("")), "empty");
  assert.equal(sideSaid(side("3", { absent: true })), "no value");
  assert.equal(sideSaid(null), "no such field");
});

test("the transfer is one change of this client's row, written with what was read, and the other client is only read", () => {
  const page = readFileSync("src/features/uses/CompareFields.tsx", "utf8");
  assert.equal(page.match(/api\.tableSetFields\(/g)?.length, 1);
  // The bare revision, not the rows' shape with it: found in the real window, where a transfer made on a row read
  // before another value of the table changed was still written.
  assert.match(page, /await api\.tableSetFields\(info\.tableId, \[list, view\.rows\[0\]!\.step\], writes, view\.tableRevision\);/);
  assert.doesNotMatch(page, /seenAt\(/, "no write of this window is let through because only values changed");
  assert.match(page, /const \{ info, view, list \} = both\.here;/, "the write goes to this client's table");
  assert.match(page, /if \(source\.tableRevision !== there\.view\.tableRevision\) throw new Error\(SOURCE_CHANGED\);\n(?:\s+\/\/[^\n]*\n)+\s+const state = await api\.tableSetFields/, "a source that changed since it was read is not taken from");
  assert.match(page, /if \(view\.rows\[0\]\?\.index !== first\.row\) throw new Error\(CHANGING\);/);
  assert.match(page, /Nothing was written: \$\{errorMessage\(e\)\}/);
  assert.match(page, /stepGroup\("Undo", took\.tableId\)/);
  assert.match(page, /if \(s\.tables\[id\] && !s\.tables\[id\]\.state\.dirty && s\.activeTab !== `table:\$\{id\}`\) s\.closeTab\(`table:\$\{id\}`\);/, "only an untouched table, and not the tab in front");
  const layer = readFileSync("src/features/uses/UsesLayer.tsx", "utf8");
  assert.match(layer, /const comparing = fieldsOf !== null && others\.some\(\(o\) => o\.id === fieldsOf\);/);
});

test("values read again after a refusal are not taken on a tick set for the values before", () => {
  const page = readFileSync("src/features/uses/CompareFields.tsx", "utf8");
  // A careful field ticked by hand was ticked for what was shown then: the re-read unticks it, and says so.
  assert.match(page, /The fields you ticked yourself are unticked again: look at their values as they are now\./);
  assert.match(page, /setExtra\(new Set\(\)\);\s+setAgain\(\(n\) => n \+ 1\);/);
});

test("what is not known of a record is not called another name, and not called missing", () => {
  const page = readFileSync("src/features/uses/Compare.tsx", "utf8");
  // This client's own record not read yet (or not read at all): the names are not compared, and no warning is made up.
  assert.match(page, /own === null \? \(\s+<Badge title="This client's own record is not read, so the names are not compared">not compared<\/Badge>/);
  assert.match(page, /!own\.there \? \(\s+<Badge tone="warn" title="No row of this client has this number: there is no name to compare with">not in this client<\/Badge>/);
  // A table of the other client that could not be read: "not there" is not known.
  assert.match(page, /!o\.node!\.there && o\.unread\.length \? \(/);
  assert.match(readFileSync("src/features/uses/UsesLayer.tsx", "utf8"), /This client's own record was not read: \{uses\.problem\}/);
});

test("a difference of two amounts says what taking it changes here, and nothing where a number is no amount", () => {
  assert.equal(deltaSaid(side("70"), side("15")), "\u221255 · \u221278.6%", "the destination's 70 becomes the source's 15");
  assert.equal(deltaSaid(side("24"), side("25")), "+1 · +4.2%");
  assert.equal(deltaSaid(side("0"), side("7")), "+7", "no share of nought");
  assert.equal(deltaSaid(side("1200"), side("3700")), "+2,500 · +208.3%");
  assert.equal(deltaSaid(side("1"), side("70")), "+69 · +6,900.0%");
  assert.equal(deltaSaid(side("5"), side("5")), null);
  assert.equal(deltaSaid(side("25043", { label: "Silver Powder" }), side("25044", { label: "Gold Powder" })), null, "a number that names something is no amount");
  assert.equal(deltaSaid(side("12", { kind: "codePage" }), side("13", { kind: "codePage" })), null, "a text of digits is a text");
  assert.equal(deltaSaid(side("3", { absent: true }), side("4")), null);
  assert.equal(deltaSaid(null, side("4")), null);
});

test("a field is found by its title or its own name, and the compare opens on the fields with one other client", () => {
  const fields = compareFields(here, there);
  assert.deepEqual(fieldsFound(fields, "").map((f) => f.key), fields.map((f) => f.key));
  assert.ok(fieldsFound(fields, "NAME").some((f) => f.key === "name"), "any case");
  assert.deepEqual(fieldsFound(fields, "no such field"), []);
  const layer = readFileSync("src/features/uses/UsesLayer.tsx", "utf8");
  assert.match(layer, /useState<number \| null>\(\(\) => \(asked\.mode === "compare" \? onlyOther\(asked\.archiveId\) : null\)\);/);
  assert.match(layer, /return others\.length === 1 \? others\[0\]!\.id : null;/, "with two or more others the list is shown: none is chosen for the user");
  assert.match(layer, /askUses\(\{ \.\.\.asked, archiveId: fieldsOf, mode: "compare" \}\);\n\s+setFieldsOf\(from\);/, "swapped, the window is the other client's and takes into its table");
  const page = readFileSync("src/features/uses/CompareFields.tsx", "utf8");
  assert.match(page, /Source · <span[^>]*>\{names\.there\}<\/span>/, "the client that is only read stands at the left");
  assert.match(page, /Destination · <span[^>]*>\{names\.here\}<\/span>/);
  assert.match(page, /const going = takeable\(fields\)\.filter\(\(f\) => ticked\.has\(f\.key\)\);/, "the preview lists what the write takes, no more");
});
