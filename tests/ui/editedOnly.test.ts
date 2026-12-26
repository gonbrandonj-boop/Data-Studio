// "Only the rows with unsaved changes" (Direction D v31's "Only items with drafts", `main.jsx:96,132`): one chip of
// the filter, written as the table engine's own `:edited` part, switched from the head of the record view's list.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { chipFilter, chipLabel, combineFilter, EDITED, isEdited, withEdited, type Chip } from "../../src/features/table/filters.ts";
import { emptyWords, onlyWords } from "../../src/features/table/listHeadRules.ts";
import { DEFAULT_LAYOUT, readLayout, sameLayout, toSaved } from "../../src/features/table/views.ts";

const level: Chip = { key: "level", op: "gt", value: "10" };

test("the chip is the filter's own part, of no column, and is set and taken away without touching the others", () => {
  const on = withEdited([level], true);
  assert.equal(on.length, 2);
  assert.ok(isEdited(on[0]!) && on[1] === level, "first, so the last condition on an item's key stays the kind's");
  assert.equal(chipFilter(on[0]!), ":edited");
  assert.equal(chipLabel(on[0]!), "Edited rows");
  assert.equal(on[0]!.quick, EDITED);
  assert.equal(withEdited(on, true), on, "the same array when nothing changes");
  assert.deepEqual(withEdited(on, false), [level]);
  const off = [level];
  assert.equal(withEdited(off, false), off);
  // No column has its name, and it is sent all the same; a chip of a column the list does not have is still left out.
  assert.equal(combineFilter("wolf", on, ["level", "name"]), "wolf, :edited, level>10");
  assert.equal(combineFilter("", on, ["name"]), ":edited");
  assert.equal(combineFilter("", on, null), ":edited, level>10");
  // The engine reads the same word (any case), as a part of its own.
  const engine = readFileSync("crates/studio-tables/src/tables/session.rs", "utf8");
  assert.match(engine, /pub const EDITED: &str = ":edited";/);
  assert.match(engine, /if part\.eq_ignore_ascii_case\(EDITED\) \{\n\s+f\.edited = Some\(place\(part\)\);\n\s+continue;\n\s+\}/);
  assert.match(engine, /saved: filter\.edited\.map\(\|_\| self\.saved_key\(\)\),/, "the order kept for a view is not the one of before a save");
  // A quote typed and not closed does not take the chip into it: the list would show every row under a lit switch.
  assert.equal(combineFilter('name!~"abc', on, ["level", "name"]), 'name!~"abc", :edited, level>10');
  assert.equal(combineFilter('name~"a""b', on, null), 'name~"a""b", :edited, level>10');
  assert.equal(combineFilter('name~"abc"', on, null), 'name~"abc", :edited, level>10');
  assert.equal(combineFilter('name~"abc', [], null), 'name~"abc', "with no chip the text is sent as typed");
});

test("it is of this sitting: a stored view does not keep it, and it is no change to a view", () => {
  const work = { ...DEFAULT_LAYOUT, chips: withEdited([level], true) };
  assert.deepEqual(toSaved({ id: "v", name: "Mine", builtin: false, layout: work }, undefined).layout.chips, [level]);
  assert.ok(sameLayout(work, { ...DEFAULT_LAYOUT, chips: [level] }), "switching it on does not ask for the view to be saved");
  assert.ok(!sameLayout(work, DEFAULT_LAYOUT));
  // A file that holds it (written by hand, or by another build) opens without it: never a table on no rows at all.
  const read = readLayout({ chips: [{ key: ":edited", op: "notEmpty", value: "", label: "Edited rows", quick: EDITED }, level] });
  assert.deepEqual(read.chips, [level]);
});

test("the head's switch and the words of an empty list", () => {
  assert.equal(onlyWords(true, 3), "Only the rows with unsaved changes are shown. Press for every row again.");
  assert.equal(onlyWords(false, 3), "Show only the rows with unsaved changes.");
  assert.match(onlyWords(false, 0), /No row of this list holds one now\.$/);
  assert.equal(emptyWords(true), "No rows with unsaved changes here.");
  assert.equal(emptyWords(false), "No rows match the filter.");

  const head = readFileSync("src/features/table/ListHead.tsx", "utf8");
  assert.match(head, /<button type="button" data-list-only-edited aria-pressed=\{p\.only\.on\} aria-label="Only rows with unsaved changes" title=\{onlyWords\(p\.only\.on, p\.edited\.rows\)\} onClick=\{p\.only\.press\}/);
  assert.match(head, /\{edited && !p\.only\?\.on && \(/, "the count beside the name says it while the switch is on: the name keeps its room");
  const tiles = readFileSync("src/features/table/TileView.tsx", "utf8");
  assert.match(tiles, /const only = p\.chips\?\.some\(isEdited\) \?\? false;/);
  assert.match(tiles, /only=\{\(p\.info\.editable \|\| only\) && p\.chips && p\.setChips \? \{ on: only, press: \(\) => p\.setChips\?\.\(withEdited\(p\.chips \?\? \[\], !only\)\) \} : null\}/, "a table that cannot be changed has no such rows, and no switch");
  assert.match(tiles, /\{emptyWords\(only\)\}\n\s+\{only && <Button onClick=\{\(e\) => \(e\.currentTarget\.closest\("\[data-list-column\]"\)\?\.querySelector<HTMLElement>\("\[data-list-only-edited\]"\)\?\.focus\(\), p\.setChips\?\.\(withEdited\(p\.chips \?\? \[\], false\)\)\)\}>Show every row<\/Button>\}/, "an empty list says why, with the way back; the keyboard goes to the switch, as the button itself goes away");
  assert.match(tiles, /<div data-list-column className=/);
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /showChanges=\{\(\) => setChangesOpen\(true\)\} chips=\{chips\} setChips=\{setChips\} \/>/);
  // Where chips are drawn one by one it is no "column that is gone".
  assert.match(readFileSync("src/features/table/FilterChips.tsx", "utf8"), /const gone = !isEdited\(c\) && !known\.has\(chipColumn\(c\)\);/);
  // A save moves the app's count of table states, which the list's pages are read by: the saved rows leave the list.
  assert.match(readFileSync("src/features/table/useGrid.ts", "utf8"), /const key = JSON\.stringify\(\[tableId, path, filter, sort, revision, shared\]\);/);
  assert.match(readFileSync("src/stores/app.ts", "utf8"), /\? \{ tables: \{ \.\.\.s\.tables, \[tableId\]: \{ \.\.\.info, state: newestState\(info\.state, state\) \} \}, tablesRevision: s\.tablesRevision \+ 1 \}/);
});
