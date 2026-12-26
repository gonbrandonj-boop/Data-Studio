import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { changedRowsOf, CHANGES_PAGE, MOST_CHANGES } from "../../src/features/table/changedRows.ts";

test("the rows with a dot are those that hold a change: a value, a value inside the row, or the row itself when added", () => {
  const changes = [
    { kind: "cell" as const, path: ["items", 10, "level"] },
    { kind: "cell" as const, path: ["items", 10, "name"] }, // the same row twice: one dot
    { kind: "cell" as const, path: ["items", 12, "record", 55] }, // a byte of the row's record
    { kind: "added" as const, path: ["items", 40] },
    { kind: "removed" as const, path: ["items", 7] }, // gone from the list: no row to mark
    { kind: "cell" as const, path: ["other", 3, "x"] },
    { kind: "cell" as const, path: ["items"] },
    { kind: "cell" as const, path: ["items", "count"] }, // no row of the list
  ];
  assert.deepEqual([...changedRowsOf(changes, ["items"])].sort((a, b) => a - b), [10, 12, 40]);
  assert.deepEqual([...changedRowsOf(changes, ["other"])], [3]);
  assert.deepEqual([...changedRowsOf(changes, ["none"])], []);
  // A list inside a row: its own rows, not its parent's.
  const inside = [{ kind: "cell" as const, path: ["skills", 4, "levels", 2, "power"] }, { kind: "cell" as const, path: ["skills", 5, "levels", 1, "power"] }];
  assert.deepEqual([...changedRowsOf(inside, ["skills", 4, "levels"])], [2]);
  assert.deepEqual([...changedRowsOf(inside, ["skills"])].sort(), [4, 5]);
  // A row removed from a list inside a row is a change of that row, and no row of its own list: the same rows as the
  // filter's `:edited` part leaves (session/changes.rs `changed_rows`).
  const gone = [{ kind: "removed" as const, path: ["npcs", 0, "shop_items", 1] }, { kind: "removed" as const, path: ["npcs", 3] }];
  assert.deepEqual([...changedRowsOf(gone, ["npcs"])], [0]);
  assert.deepEqual([...changedRowsOf(gone, ["npcs", 0, "shop_items"])], []);
  assert.match(readFileSync("crates/studio-tables/src/tables/session/changes.rs", "utf8"), /let inside = found\.kind != ChangeKind::Removed \|\| found\.path\.len\(\) > list\.len\(\) \+ 1;/);
  assert.ok(MOST_CHANGES >= CHANGES_PAGE && CHANGES_PAGE > 0);
});

test("the dots are read only while the table has unsaved changes, never while a change runs, and it only reads", () => {
  const hook = readFileSync("src/features/table/useChangedRows.ts", "utf8");
  assert.match(hook, /const dirty = on && info\.state\.dirty;/);
  assert.match(hook, /useRenewed\(info\.tableId, dirty \? info\.state : undefined, RENEW_DELAY, \(\) => \(dirty \? readChanges\(info\.tableId\) : Promise\.resolve\(null\)\)\)/, "a clean table is not asked; a changed one a moment after each change (useRenewed waits for a running change)");
  assert.match(hook, /return \{ changes: all, partial: total > all\.length \};/, "more changes than were read: said, not hidden");
  assert.doesNotMatch(hook, /tableSet|tableApply|tableRevert|tableUndo/, "it only reads");
  assert.match(hook, /const moved = readAt\.current\.shape !== shape;/, "rows added or removed since the read: no row is marked until it is read again");
  const tiles = readFileSync("src/features/table/TileView.tsx", "utf8");
  assert.match(tiles, /const changed = useChangedRows\(p\.info, p\.head\?\.path, p\.head\?\.shape, true\);/);
  assert.match(tiles, /changed=\{changed\.rows\.has\(r\.index\)\}/, "by the row's place in the table, not in the page shown");
  assert.match(readFileSync("src/features/table/RecordCentre.tsx", "utf8"), /\{p\.edited === "new" \? "New" : "Unsaved"\}/, "the head says it of the selected row, from what Properties counted");
});
