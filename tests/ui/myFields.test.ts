// "My fields" (src/features/table/myFields.ts) and the rest of Properties' head as Direction D v31 has it: the chosen
// fields alone in their order, the group icons, one group alone, the fold of every group.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Binary, Box, ChartNoAxesColumnIncreasing, Coins, SlidersHorizontal, Swords, Tag, UserRoundCheck } from "lucide-react";
import { chosenOf, choices, FIRST, keptAt, keyOf, mine, MOST, moved, parseKept, toggled } from "../../src/features/table/myFields.ts";
import { groupIcon } from "../../src/features/table/groupIcon.ts";
import { formGroups } from "../../src/features/table/recordForm.ts";
import { itemForm } from "../../src/features/record/item.ts";
import type { Get } from "../../src/features/record/form.ts";
import type { Step } from "../../src/lib/api.ts";

/** A weapon with every byte of its record and each column its form reads. */
const weapon: Get = (path: Step[]) => (path[0] === "key" ? "267" : path[0] === "name" || path[0] === "name_text" ? "Bastard Sword" : path[0] === "description" ? "A long blade." : "1");
const groups = formGroups("Item", weapon).groups;

test("every field of the row's form can be chosen, the classes as one", () => {
  const all = choices(groups);
  assert.equal(new Set(all.map((c) => c.key)).size, all.length, "no two fields share a key");
  assert.deepEqual(all.filter((c) => c.group === "Requirements").map((c) => c.label), ["Required level", "Faction", "Lowest mode", "Classes"]);
  assert.equal(all.find((c) => c.label === "Classes")!.key, "set:Classes");
  assert.equal(keyOf(groups[0]!.items[0]!), "field::Name");
});

test("the set a row starts with is the reference's six, by this form's names; a kept list is read as it was kept", () => {
  const first = chosenOf(null);
  assert.deepEqual(first.map((k) => choices(groups).find((c) => c.key === k)!.label), FIRST);
  assert.deepEqual(chosenOf(["field::Name", "set:Classes"]), ["field::Name", "set:Classes"]);
  // By its names, whatever the row shown has: a form without the two attacks leaves them out and counts them, and
  // the list still names them for the rows that have them.
  const without = mine(chosenOf(null), groups.filter((g) => g.name !== "Combat"));
  assert.deepEqual([without.group.items.length, without.missing], [4, 2]);
  assert.equal(chosenOf(null).length, FIRST.length);
  assert.deepEqual(parseKept(JSON.stringify(["field::Name", "set:Classes", "field::Name"])), ["field::Name", "set:Classes"], "each once");
  assert.equal(parseKept(null), null);
  // Text that is not a list of this kind is no list: the first set is shown, and nothing is guessed from it.
  for (const bad of ["", "{", "{}", "[1]", '["name"]', JSON.stringify(Array.from({ length: MOST + 1 }, (_, i) => `field::${i}`)), JSON.stringify([`field::${"x".repeat(300)}`])]) assert.equal(parseKept(bad), null, bad.slice(0, 20));
  assert.deepEqual(parseKept("[]"), [], "an emptied list is kept as empty");
  assert.equal(keptAt("Item"), "studio.myFields.Item");
});

test("the chosen fields this row has, in their order, as one group; one the row lacks is left out and counted", () => {
  const got = mine(["field::Selling price", "set:Classes", "field::No such field", "field::Name"], groups);
  assert.deepEqual(got.group.items.map((i) => (i.kind === "flags" ? i.set : i.field.label)), ["Selling price", "Classes", "Name"]);
  assert.deepEqual([got.group.name, got.group.count, got.group.folded, got.missing], ["My fields", 8, false, 1]);
  // The same field objects as the form's own: what is typed here is written as it is there.
  const own = groups.flatMap((g) => g.items).find((i) => i.kind === "field" && i.field.label === "Name");
  assert.equal(got.group.items[2], own);
  assert.deepEqual(mine([], groups).group.items, []);
});

test("a field is put in last and taken out; moved among those this row has, the others keep their places", () => {
  assert.deepEqual(toggled(["a", "b"], "c"), ["a", "b", "c"]);
  assert.deepEqual(toggled(["a", "b"], "a"), ["b"]);
  // "x" is of another kind of row: it stays third while the rest move round it.
  const list = ["a", "b", "x", "c"], here = ["a", "b", "c"];
  assert.deepEqual(moved(list, "c", -1, here), ["a", "c", "x", "b"]);
  assert.deepEqual(moved(list, "a", 1, here), ["b", "a", "x", "c"]);
  assert.deepEqual(moved(list, "a", -1, here), list, "the first stays first");
  assert.deepEqual(moved(list, "c", 1, here), list);
  assert.deepEqual(moved(list, "x", 1, here), list, "one this row lacks is not moved here");
});

test("each group has the reference's icon by its name, in every item's form", () => {
  assert.deepEqual(["General", "Requirements", "Combat", "Stat bonuses", "Economy & sockets", "Appearance", "Inside values"].map(groupIcon), [Tag, UserRoundCheck, Swords, ChartNoAxesColumnIncreasing, Coins, Box, Binary]);
  assert.equal(groupIcon("A group nobody named"), SlidersHorizontal);
  // The form of each kind of item names its first groups as the reference does.
  const names = (type: number) => itemForm((path) => (path[0] === "key" ? String(type * 256 + 1) : "1")).map((g) => g.name);
  assert.deepEqual(names(1).slice(0, 6), ["General", "Requirements", "Combat", "Stat bonuses", "Economy & sockets", "Appearance"]);
  assert.deepEqual(names(16).slice(0, 3), ["General", "Requirements", "Combat"]);
});

test("Properties' head: one group alone, My fields, the fold of every group, the search behind Find", () => {
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /<option value="">All properties<\/option>\s*\{shownForm && <option value=\{MINE\}>My fields<\/option>\}\s*\{\(shownForm\?\.groups \?\? \[\]\)\.map\(\(g\) => <option key=\{g\.name\} value=\{g\.name\}>\{g\.name\}<\/option>\)\}\s*<option value=\{COLUMNS\}>Every column, as the table stores it<\/option>/);
  assert.match(panel, /const personal = !!shownForm && !!p\.docked && personals\.has\(listKey\) && !edits && query\.trim\(\) === "" && section === null;/, "never over Edits, a search or one group alone");
  assert.match(panel, /onClick=\{\(\) => scope\(personal \? "" : MINE\)\} onContextMenu=\{\(e\) => \(e\.preventDefault\(\), setCustomizing\(true\)\)\}/, "a press shows them, a right-click chooses them");
  assert.match(panel, /<IconButton icon=\{ChevronLeft\} label="The group before" onClick=\{\(\) => step\(-1\)\} \/>\s*<IconButton icon=\{ChevronRight\} label="The next group" onClick=\{\(\) => step\(1\)\} \/>\s*<IconButton icon=\{PanelsTopLeft\} label="All properties again" onClick=\{\(\) => scope\(""\)\} \/>/);
  assert.match(panel, /label=\{some \? "Close every group" : "Open every group"\} data-form-fold/);
  assert.match(panel, /className=\{cx\("relative mx-4 mt-3 flex shrink-0 items-center", !findShown && "hidden"\)\}/, "the field search is put away until Find");
  assert.match(panel, /keepFields\(typeName, list\);/, "kept by the kind of row");
  const store = readFileSync("src/features/table/myFieldsStore.ts", "utf8");
  assert.match(store, /localStorage\.setItem\(keptAt\(typeName\), JSON\.stringify\(list\)\);/);
  assert.match(store, /useRev\.setState\(\(s\) => \(\{ rev: s\.rev \+ 1 \}\)\);/, "every open panel reads the new list at once: none writes an older one over it");
  assert.match(panel, /if \(document\.activeElement && document\.activeElement !== document\.body\) return;\s*fields\.current\?\.closest\("aside"\)\?\.querySelector<HTMLElement>\("\[data-form-scope\] select"\)\?\.focus\(\);/, "a button that goes away with its press hands the keyboard to the menu");
  assert.doesNotMatch(readFileSync("src/features/table/myFields.ts", "utf8") + readFileSync("src/features/table/MyFieldsDialog.tsx", "utf8"), /api\.|writeField|tableSet/, "a way of reading the form: it writes nothing to a table");
  // A class button says the name its side has for the class, and its whole name to a screen reader.
  const item = readFileSync("src/features/record/item.ts", "utf8");
  assert.match(item, /short: label\.split\(" \/ "\)\[fury \? 1 : 0\]/);
  assert.match(readFileSync("src/features/table/FormGroups.tsx", "utf8"), /aria-label=\{f\.short !== undefined && f\.short !== f\.label \? f\.label : undefined\}/);
});
