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

test("a tab's menu puts it beside the others and back, and the strip says which tabs are on screen", () => {
  const menu = readFileSync("src/components/TabMenu.tsx", "utf8");
  // Offered only where it can be done: a tab already beside goes back; one that may not go beside is not asked.
  assert.match(menu, /\.\.\.\(beside \? \[\{ action: "back" as const, label: "Move back to the first area"/);
  assert.match(menu, /\.\.\.\(!beside && !narrow && tab && canGoBeside\(tab, isMapTab\(tab, tables\)\) \? \[\{ action: "beside" as const, label: "Show beside the others"/);
  assert.match(menu, /\.\.\.\(layout\.side\.length \? \[\{ action: "one" as const, label: "One area again", group: 3 \}\] : \[\]\)/);
  assert.match(menu, /const why = moveTab\(key, to\);\s+if \(why\) toast\("warn", why\);/, "a refusal says why");
  const strip = readFileSync("src/components/Shell.tsx", "utf8");
  assert.match(strip, /aria-selected=\{active\}\s+data-shown=\{behind \? "" : undefined\}/, "one tab is selected: the one keys go to; the other on screen is marked, not selected");
  assert.match(strip, /const where = `In the \$\{AREA_NAMES\[area\]\} area`;/, "the second, the third or the fourth");
  assert.match(strip, /\{beside && <PanelRight size=\{12\} aria-label=\{where\}/);
  // With several areas a tab goes to any other one in use, or to the next free one; alone in its area it is not
  // offered a new one, which would only move its place.
  assert.match(menu, /const further = \(\[1, 2, 3\] as const\)\.filter\(\(a\) => may && used > 1 && a !== own && a <= Math\.min\(used, 3\) && !\(a === 1 && own === 0\) && !\(a === used && lone\)\);/);
  assert.match(menu, /label: a < used \? `Move to the \$\{AREA_NAMES\[a\]\} area` : `Move to a new area, the \$\{AREA_NAMES\[a\]\}`/);
  assert.match(strip, /Keys go to <span className="text-text-0">\{target\}<\/span>/, "in words too, in the status line");
  const css = readFileSync("src/styles/studio.css", "utf8");
  assert.match(css, /\.studio-tabs \[role=tab\]\[data-shown\]::after \{[^}]*background: var\(--color-line-strong\);/, "not the gold of the tab in front");
  assert.match(css, /\.studio-area-of-two\[data-front\]::before \{\s+background: var\(--background-color-gold\);/);
});
