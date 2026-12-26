// The head over the record view's list: its name and count, the order by level, the rows that hold unsaved changes.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { countWords, editedWords, levelKey, levelOrder, levelWords, listName, nextLevel } from "../../src/features/table/listHeadRules.ts";

test("the list is called by what its rows are, with how many it shows", () => {
  assert.equal(listName("ITEM", ["items"]), "Items");
  assert.equal(listName("MONS", ["monsters"]), "Monsters");
  assert.equal(listName("ZZZZ", ["things"]), "Rows", "a list of no known thing is not given a name it does not have");
  assert.deepEqual(countWords(16949, 16949), { text: "16,949", title: "16,949 rows in this list" });
  assert.deepEqual(countWords(255, 16949), { text: "255 of 16,949", title: "255 of the list's 16,949 rows match the filter" });
  assert.equal(countWords(1, 1).title, "1 row in this list");
  assert.equal(countWords(7, undefined).text, "7");
});

test("the order by level: lowest first, highest first, the file's own order; another order is said, and replaced", () => {
  assert.equal(levelKey([{ key: "key" }, { key: "required_level" }]), "required_level");
  assert.equal(levelKey([{ key: "level" }]), "level");
  assert.equal(levelKey([{ key: "name" }]), null, "a list without a level has no such button");
  const up = nextLevel([], "level");
  assert.deepEqual(up, [{ key: "level", descending: false }]);
  const down = nextLevel(up, "level");
  assert.deepEqual(down, [{ key: "level", descending: true }]);
  assert.deepEqual(nextLevel(down, "level"), []);
  assert.deepEqual([levelOrder([], "level"), levelOrder(up, "level"), levelOrder(down, "level")], ["off", "up", "down"]);
  const other = [{ key: "name", descending: false }];
  assert.equal(levelOrder(other, "level"), "other");
  assert.equal(levelOrder([...up, ...other], "level"), "other", "level with a second key is not the plain order by level");
  assert.deepEqual(nextLevel(other, "level"), up);
  assert.match(levelWords("other", "Name"), /^Ordered by Name\. Press to order by level, lowest first\.$/);
  assert.match(levelWords("off", ""), /file's own order/);
});

test("the rows that hold unsaved changes are counted, and a count that may be short says so", () => {
  assert.equal(editedWords(0, false), null);
  assert.equal(editedWords(1, false)!.text, "1 edited");
  assert.match(editedWords(1, false)!.title, /^1 row of this list holds unsaved changes/);
  assert.equal(editedWords(2000, true)!.text, "2,000+ edited");
  assert.match(editedWords(2000, true)!.title, /^At least 2,000 rows of this list hold/);
});

test("the head stands over the list and the list still scrolls and takes the keys", () => {
  const view = readFileSync("src/features/table/TileView.tsx", "utf8");
  assert.match(view, /if \(!column\) return list;/, "tiles have no head");
  assert.match(view, /<div data-list-column className="flex min-h-0 shrink-0 flex-col border-r border-line bg-\[var\(--chrome-low\)\]" style=\{\{ width: COLUMN_WIDTH \}\}>\s+<ListHead/);
  assert.match(view, /column \? "record-list overflow-x-hidden overflow-y-auto" : "overflow-auto"/);
  assert.match(view, /edited=\{\{ rows: changed\.rows\.size, partial: changed\.partial \}\}/);
  assert.match(view, /press: \(\) => p\.setSort!\(nextLevel\(sorted, by\)\)/);
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /sort=\{sort\} setSort=\{setSort\} showChanges=\{\(\) => setChangesOpen\(true\)\} chips=\{chips\} setChips=\{setChips\} \/>/);
});
