// The tabs: which Close others closes, and the middle click of a strip wider than the window.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { othersOf } from "../../src/components/tabRules.ts";

const tab = (key: string, kind: string, archiveId?: number) => ({ key, kind, archiveId });
const TABS = [tab("dashboard", "dashboard"), tab("archive:1", "archive", 1), tab("table:5", "table", 1), tab("archive:2", "archive", 2), tab("asset:1:7", "asset", 1)];

test("Close others closes all but Home and the tab itself", () => {
  assert.deepEqual(othersOf(TABS, "archive:1"), ["table:5", "archive:2", "asset:1:7"]);
  assert.deepEqual(othersOf(TABS, "dashboard"), ["archive:1", "table:5", "archive:2", "asset:1:7"]);
});

test("the client or archive a tab is in stays open with it: closing that would close the tab", () => {
  assert.deepEqual(othersOf(TABS, "table:5"), ["archive:2", "asset:1:7"]);
});

test("the middle button's press starts no scrolling of a full strip, which would take its click away", () => {
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /onMouseDown=\{\(e\) => e\.button === 1 && e\.preventDefault\(\)\}/);
});

test("Close others asks nothing, not even later when an auto-save is refused: the tab counts as kept", () => {
  const store = readFileSync("src/stores/app.ts", "utf8");
  const close = store.slice(store.indexOf("  closeTab: (key, afterSave"), store.indexOf("  openArchive: async"));
  assert.match(close, /const ask = \(text: string\) =>\s+kept\s*\? kept\(tab\.title\)\s*: get\(\)\.askConfirm/);
  assert.equal(close.match(/closeTab\(key, [^)]*, kept\)/g)?.length, 2, "handed on after a wait and after a save");
  assert.match(readFileSync("src/components/TabMenu.tsx", "utf8"), /closeTab\(key, false, false, \(title\) =>/);
});
