import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { GridView, Identity, RowView } from "../../src/lib/api.ts";
import { isPinnedRow, pinnedFilter, pinsOfList, type Pin } from "../../src/lib/pins.ts";
import { PINNED, withPinned } from "../../src/features/record/pinnedRows.ts";
import type { Chip } from "../../src/features/table/filters.ts";

const table = (file: string, over: Partial<Pin> = {}): Pin => ({ kind: "archive", home: "C:\\Clients\\Aurora\\data.sah", file, record: null, name: file, sub: "", ...over });
const record = (file: string, key: string, name: string, field: string | null = "id", over: Partial<Pin> = {}): Pin => table(file, { record: { list: "items", field, key }, name, ...over });
const row = (index: number, name: string, id: string): RowView => ({ index, step: index, label: `#${index}`, name, cells: [{ text: id }, { text: name }] }) as unknown as RowView;
const head = (identity: Identity | null): GridView => ({ path: ["items"], identity, columns: [{ key: "id" }, { key: "name" }], rows: [] }) as unknown as GridView;

test("a list's pinned rows are those of its own table and client, and a row is known by its key", () => {
  const all = [
    table("data\\item.sdata"),
    record("data\\item.sdata", "1011", "Bastard Sword"),
    record("DATA\\ITEM.SDATA", "1001", "Long Sword"), // the same file, written another way
    record("data\\item.sdata", "7", "Elsewhere", "id", { home: "C:\\Clients\\Borea\\data.sah" }), // an identically named file of another client
    record("data\\monster.sdata", "1011", "Wolf"),
    table("data\\item.sdata", { record: { list: "other", field: "id", key: "1011" }, name: "In another list" }),
  ];
  const mine = pinsOfList(all, table("data\\item.sdata"), "items");
  assert.deepEqual(mine.map((p) => p.name), ["Bastard Sword", "Long Sword"], "never another client's rows, another table's, another list's, nor the table's own pin");
  const keyed = head({ field: "id" } as Identity);
  assert.equal(isPinnedRow(mine, keyed, row(10, "Bastard Sword", "1011")), true);
  assert.equal(isPinnedRow(mine, keyed, row(10, "Renamed", "1011")), true, "its key proves it, also under another name");
  assert.equal(isPinnedRow(mine, keyed, row(11, "Bastard Sword", "1012")), false, "a name alone is no proof");
  assert.equal(isPinnedRow([], keyed, row(10, "Bastard Sword", "1011")), false);
});

test("in a list whose rows keep their place a pin is of the place and the name together", () => {
  const placed = head({ by: "position" } as Identity);
  const pins = [record("data\\monster.sdata", "5", "Gray Wolf", null)];
  assert.equal(isPinnedRow(pins, placed, row(5, "Gray Wolf", "x")), true);
  assert.equal(isPinnedRow(pins, placed, row(5, "Brown Bear", "x")), false, "another row stands there now: it is not the pinned one");
  assert.equal(isPinnedRow(pins, placed, row(6, "Gray Wolf", "x")), false);
});

test("the filter for the pinned rows is their numbers in order, each once, or says why there is none", () => {
  assert.deepEqual(pinnedFilter([record("f", "1011", "b"), record("f", "1001", "a"), record("f", "1011", "b again")]), { key: "id", value: "1001|1011" });
  assert.match((pinnedFilter([]) as { why: string }).why, /No row of this list is pinned/);
  assert.match((pinnedFilter([record("f", "5", "Gray Wolf", null)]) as { why: string }).why, /known by their place/);
  assert.match((pinnedFilter([record("f", "sword_a", "a")]) as { why: string }).why, /known by a text/);
  assert.match((pinnedFilter([record("f", "1", "a"), record("f", "2", "b", "code")]) as { why: string }).why, /Quick Edit/, "two kinds of key: no one column finds both");
});

test("the pinned-rows condition is one chip that follows the pins and leaves the others alone", () => {
  const other: Chip = { key: "level", op: "gt", value: "10" };
  const kind: Chip = { key: "type", op: "in", value: "1|2", label: "Kind: Weapons", quick: "kind:weapons" };
  const on = withPinned([other, kind], { key: "id", value: "1001|1011" }, true);
  assert.deepEqual(on, [{ key: "id", op: "in", value: "1001|1011", label: "Pinned rows", quick: PINNED }, other, kind], "first: the last condition on an item's key stays the kind's, which names the columns");
  assert.equal(withPinned(on, { key: "id", value: "1001|1011" }, null), on, "nothing changed: the same chips, so nothing is read again");
  assert.equal(withPinned(on, { key: "id", value: "1001|1011" }, true), on);
  const more = withPinned(on, { key: "id", value: "1001|1011|2001" }, null);
  assert.equal(more[0]!.value, "1001|1011|2001", "a row pinned while it is on joins the list");
  assert.deepEqual(more.slice(1), [other, kind]);
  assert.deepEqual(withPinned(on, { why: "none left" }, null), [other, kind], "the last pin let go: every row again, not an empty list");
  assert.deepEqual(withPinned(on, { key: "id", value: "1001" }, false), [other, kind]);
  const off = [other, kind];
  assert.equal(withPinned(off, { key: "id", value: "1001" }, null), off, "it is never set on its own");
  assert.equal(withPinned(off, { key: "id", value: "1001" }, false), off);
  assert.equal(withPinned(off, { why: "no pins" }, true), off, "no filter finds them: nothing is set");
});

test("the star is the studio's own pin: one store, heard everywhere, and never set without the list being known", () => {
  const open = readFileSync("src/lib/pinMake.ts", "utf8");
  assert.doesNotMatch(open, /legacy\/actions|from "\.\/openPin"/, "making a pin loads none of the code that opens clients (tests/ui/legacyStartup.test.ts)");
  assert.match(open, /export const unpin = \(pin: Pin\): void => \(savePins\(dropPin\(savedPins\(\), pin\)\), said\(\)\);/);
  assert.match(open, /export const pin = \(p: Pin\): void => \(savePins\(putPin\(savedPins\(\), p\)\), said\(\)\);/, "a pin made in Quick Edit shows on the star at once, and the other way round");
  assert.match(open, /window\.addEventListener\("storage", \(e\) => \(e\.key === null \|\| e\.key === "studio\.pins"\) && said\(\)\)/, "and one made in another window of the studio");
  assert.match(open, /if \(!table \|\| path\.length !== 1 \|\| typeof list !== "string"\) return null;/, "a row inside a record is not pinned");
  assert.match(open, /if \(shown && \(shown\.name !== row\.name \|\| shown\.label !== row\.label \|\| keyOf\(head, shown\)\?\.key !== keyOf\(head, row\)\?\.key\)\) return "moved";/, "the row is read anew and set against the one the menu showed: another row at its place is not pinned");
  assert.match(readFileSync("src/features/table/useMenuActions.ts", "utf8"), /toggleRowPin\(a\.info, a\.path, index, a\.row\(position\)\)/);
  const hook = readFileSync("src/features/record/usePinnedRows.ts", "utf8");
  assert.match(hook, /useSyncExternalStore\(pinsHeard\.subscribe, pinsHeard\.rev\)/);
  assert.match(hook, /const pins = pinsOfList\(savedPins\(\), table, list\);/);
  assert.doesNotMatch(hook, /localStorage/, "no second store beside lib/pins.ts");
  const star = readFileSync("src/features/record/RowStar.tsx", "utf8");
  assert.doesNotMatch(star, /localStorage/);
  assert.match(star, /useEffect\(\(\) => \{\s*if \(!pinned\.can\) return;\s*const next = withPinned\(chips, filter, null\);\s*if \(next !== chips\) setChips\(next\);/, "while the list is not known the condition is left as it is");
  assert.match(star, /aria-disabled=\{!on && why \? true : undefined\}/, "off, it keeps the keyboard and says why; on, it can always be taken off");
  assert.match(star, /catch \(e\) \{\s*toast\("error", `The pin was not kept: \$\{errorMessage\(e\)\}`\);/, "a pin the store cannot keep is said");
  // Where it is reached from: the record's head, the lists, the toolbar, the row's menu, the commands.
  assert.match(readFileSync("src/features/table/RecordCentre.tsx", "utf8"), /\{row && p\.row === row && <RowStar info=\{info\} head=\{p\.head\} row=\{row\} \/>\}/);
  assert.match(readFileSync("src/features/table/TileView.tsx", "utf8"), /pinned=\{pins\.has\(r\)\}/);
  // The grid (v31's grid.jsx:201): the same mark after the name of a pinned row, only in a table's own list and only
  // on a row that has been read; a row redrawn for nothing else is not redrawn for it (the row compares every prop).
  const grid = readFileSync("src/features/table/Grid.tsx", "utf8");
  assert.match(grid, /const pins = usePinnedRows\(info, head\);\s*const starred = \(r: RowView \| undefined\): boolean => isList && pins\.can && !!r && pins\.has\(r\);/);
  assert.match(grid, /starred=\{starred\(row\(vi\.index\)\)\}/);
  const gridRow = readFileSync("src/features/table/GridRow.tsx", "utf8");
  assert.match(gridRow, /<Hl text=\{r\.name\} words=\{p\.search\} \/>\s*<\/span>\s*\)\}\s*(?:\{\/\*[^*]*\*\/\}\s*)?\{p\.starred && <PinnedMark \/>\}\s*<\/div>/, "in the row's own head, after its name: it stays in place when the table scrolls sideways");
  assert.match(gridRow, /if \(k === "editing" \? onRow\(a\) !== onRow\(b\) : a\[k\] !== b\[k\]\) return false;/);
  assert.match(readFileSync("src/features/table/Toolbar.tsx", "utf8"), /<PinnedOnly info=\{p\.info\} head=\{p\.head && stepsEqual\(p\.head\.path, p\.views\.path\) \? p\.head : null\} chips=\{p\.views\.chips\} setChips=\{p\.views\.setChips\} \/>/);
  assert.match(readFileSync("src/features/table/useMenuActions.ts", "utf8"), /case "star": return index === null \? undefined : void toggleRowPin\(a\.info, a\.path, index, /);
  assert.match(readFileSync("src/features/table/views.ts", "utf8"), /\.\.\.\(c\.quick === PINNED && \{ value: "" \}\)/, "which rows are pinned is no change to a saved view");
  assert.match(readFileSync("src/features/table/menu.ts", "utf8"), /\(action === "star" && !\(c\.star && c\.oneRow\)\)/, "one row at a time");
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /"row\.star": \(\) => \{/);
});
