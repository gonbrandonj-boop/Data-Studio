// The tab row's rules (C4): what a bulk close closes, where a pinned tab stands, a tab moved along the row, the tabs
// by last use and the walk through them, the open documents a text finds, and the closed tab opened again.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MOST_CLOSED, foundDocuments, movedTo, ordered, othersOf, recentAfter, reopenable, rightOf, stepIn, walkOrder, withClosed, type ClosedTab } from "../../src/components/tabRules.ts";

type T = { key: string; kind: string; archiveId?: number; pinned?: true };
const home: T = { key: "dashboard", kind: "dashboard" };
const client = (id: number): T => ({ key: `archive:${id}`, kind: "archive", archiveId: id });
const file = (n: number, id = 1, pinned = false): T => ({ key: `asset:${id}:${n}`, kind: "asset", archiveId: id, ...(pinned && { pinned: true as const }) });
const table = (n: number): T => ({ key: `table:${n}`, kind: "table" });
const keys = (tabs: readonly { key: string }[]) => tabs.map((t) => t.key);
const read = (path: string) => readFileSync(path, "utf8");

test("Close others leaves Home, the tab itself, the pinned tabs and the clients they are in", () => {
  const tabs = [home, client(1), file(1), file(2, 1, true), client(2), file(3, 2), table(7)];
  assert.deepEqual(othersOf(tabs, "table:7"), ["asset:1:1", "archive:2", "asset:2:3"], "client 1 holds a pinned tab: closing it would close that one");
  assert.deepEqual(othersOf(tabs, "asset:2:3"), ["asset:1:1", "table:7"], "its own client stays, and so does the pinned tab's");
  assert.deepEqual(othersOf([home, client(1), file(1)], "asset:1:1"), []);
  assert.deepEqual(othersOf(tabs, "nothing"), ["asset:1:1", "archive:2", "asset:2:3", "table:7"]);
});

test("Close to the right closes the tabs after it, by the same rules", () => {
  const tabs = [home, file(9, 1, true), client(1), file(1), table(7), file(2), table(8)];
  assert.deepEqual(rightOf(tabs, "asset:1:1"), ["table:7", "asset:1:2", "table:8"]);
  assert.deepEqual(rightOf(tabs, "table:8"), []);
  assert.deepEqual(rightOf(tabs, "dashboard"), ["asset:1:1", "table:7", "asset:1:2", "table:8"], "the pinned tab and its client stay");
  assert.deepEqual(rightOf(tabs, "gone"), []);
});

test("pinned tabs stand first after Home, each group in its own order", () => {
  const tabs = [home, table(1), file(2, 1, true), table(3), file(4, 1, true)];
  assert.deepEqual(keys(ordered(tabs)), ["dashboard", "asset:1:2", "asset:1:4", "table:1", "table:3"]);
  const inOrder = [home, file(2, 1, true), table(1)];
  assert.equal(ordered(inOrder), inOrder, "in order already: the same array, so nothing is drawn anew");
});

test("a tab is moved along the row within its own group, and Home stays first", () => {
  const tabs = [home, file(1, 1, true), file(2, 1, true), table(3), table(4), table(5)];
  assert.deepEqual(keys(movedTo(tabs, "table:5", "table:3")), ["dashboard", "asset:1:1", "asset:1:2", "table:5", "table:3", "table:4"]);
  assert.deepEqual(keys(movedTo(tabs, "table:3", null)), ["dashboard", "asset:1:1", "asset:1:2", "table:4", "table:5", "table:3"]);
  assert.deepEqual(keys(movedTo(tabs, "asset:1:2", "asset:1:1")), ["dashboard", "asset:1:2", "asset:1:1", "table:3", "table:4", "table:5"]);
  // Out of its group it goes as far as its group reaches.
  assert.deepEqual(keys(movedTo(tabs, "table:5", "dashboard")), ["dashboard", "asset:1:1", "asset:1:2", "table:5", "table:3", "table:4"], "nothing goes before Home or among the pinned");
  assert.deepEqual(keys(movedTo(tabs, "asset:1:1", null)), ["dashboard", "asset:1:2", "asset:1:1", "table:3", "table:4", "table:5"], "a pinned tab stays among the pinned");
  assert.equal(movedTo(tabs, "dashboard", "table:4"), tabs);
  assert.equal(movedTo(tabs, "table:4", "table:4"), tabs);
  assert.equal(movedTo(tabs, "table:3", "table:4"), tabs, "it stands there already");
  assert.equal(movedTo(tabs, "gone", null), tabs);
});

test("the tabs by last use follow the one in front, and Ctrl+Tab walks them from there", () => {
  const tabs = [home, table(1), table(2), table(3)];
  let recent = ["dashboard"];
  recent = recentAfter(recent, tabs, "dashboard", "table:1");
  recent = recentAfter(recent, tabs, "table:1", "table:3");
  assert.deepEqual(recent, ["table:3", "table:1", "dashboard"]);
  assert.deepEqual(walkOrder(recent, tabs, "table:3"), ["table:3", "table:1", "dashboard", "table:2"], "a tab never in front comes last, in the row's order");
  // One press goes to the tab used before; pressed again while held, one further back; Shift goes the other way.
  assert.equal(stepIn(4, 0, 1), 1);
  assert.equal(stepIn(4, 1, 1), 2);
  assert.equal(stepIn(4, 0, -1), 3);
  assert.equal(stepIn(4, 3, 1), 0);
  assert.equal(stepIn(0, 0, 1), 0);
  // A closed tab leaves the list.
  assert.deepEqual(recentAfter(recent, [home, table(3)], "table:3", "table:3"), ["table:3", "dashboard"]);
  // Two presses of Ctrl+Tab, each let go, go there and back.
  const there = recentAfter(recent, tabs, "table:3", "table:1");
  assert.deepEqual(walkOrder(there, tabs, "table:1")[1], "table:3");
});

test("an open document is found by any part of its name, its file, its client or its kind", () => {
  const docs = [
    { key: "a", title: "Aurora · Item.SData", also: ["Aurora · Table", "Item"] },
    { key: "b", title: "Aurora · dem_face001.dds", also: ["Aurora · Texture", "#4812"] },
    { key: "c", title: "Borea · Monster.SData", also: ["Borea · Table · in the second area"] },
    { key: "d", title: "Monster notes.csv", also: ["Table", "C:/work/Monster notes.csv"] },
  ];
  assert.deepEqual(keys(foundDocuments(docs, "")), ["a", "b", "c", "d"]);
  assert.deepEqual(keys(foundDocuments(docs, "monster")), ["d", "c"], "a title that begins with the text comes first");
  assert.deepEqual(keys(foundDocuments(docs, "borea table")), ["c"], "every word, anywhere");
  assert.deepEqual(keys(foundDocuments(docs, "TEXTURE")), ["b"]);
  assert.deepEqual(keys(foundDocuments(docs, "4812")), ["b"], "by its number in the client");
  assert.deepEqual(keys(foundDocuments(docs, "second area")), ["c"]);
  assert.deepEqual(keys(foundDocuments(docs, "c:/work")), ["d"]);
  assert.deepEqual(foundDocuments(docs, "nothing like it"), []);
});

test("the closed tab opened again is the newest whose client is still open", () => {
  const a: ClosedTab = { title: "Aurora · Item.SData", archiveId: 1, table: { archiveId: 1, entry: 40 } };
  const b: ClosedTab = { title: "notes.csv", table: { file: "C:/work/notes.csv" } };
  const c: ClosedTab = { title: "Borea · face.dds", archiveId: 2, tab: {} };
  let closed = withClosed(withClosed(withClosed([], a), b), c);
  assert.deepEqual(closed.map((x) => x.title), ["Borea · face.dds", "notes.csv", "Aurora · Item.SData"]);
  assert.equal(reopenable(closed, new Set([1, 2])), c);
  assert.equal(reopenable(closed, new Set([1])), b, "client 2 is closed: its tab cannot open; a file on the disk needs no client");
  assert.equal(reopenable([a, c], new Set()), null);
  closed = withClosed(closed, { ...a });
  assert.deepEqual(closed.map((x) => x.title), ["Aurora · Item.SData", "Borea · face.dds", "notes.csv"], "closed twice: kept once, newest");
  let many: ClosedTab[] = [];
  for (let n = 0; n < MOST_CLOSED + 5; n++) many = withClosed(many, { title: `t${n}`, table: { file: `f${n}` } });
  assert.equal(many.length, MOST_CLOSED);
  assert.equal(many[0]!.title, `t${MOST_CLOSED + 4}`);
});

test("the store keeps the pins first, the walk apart from the last-use list, and a look out of the way of work", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /return \{ tabs: \[\.\.\.ordered\(s\.tabs\.map\(\(t\) => \(t\.key !== key \? t : on \? \{ \.\.\.plain, pinned: true as const \} : plain\)\)\)\] \};/, "a pinned tab goes first, and is no look any more");
  assert.match(store, /if \(!s\.tabWalk && \(s\.activeTab !== was\.activeTab \|\| s\.tabs\.length !== was\.tabs\.length\)\) \{/, "while Ctrl is held the order does not change under the walk");
  assert.match(store, /set\(\(s\) => \(s\.tabWalk \? \{ tabWalk: null, recent: recentAfter\(s\.recent, s\.tabs, s\.tabWalk\.from, s\.activeTab\) \} : \{\}\)\)/, "letting go: the tab reached is the last used, the one it began on the one before");
  assert.match(store, /if \(s\.pending !== was\.pending && s\.tabs\.some\(\(t\) => t\.preview && s\.pending\[t\.key\]\)\)/, "a look with work that is not saved is a tab like the others");
  assert.match(store, /get\(\)\.closeTab\(before\.key, false, false, \(\) => get\(\)\.keepTab\(before\.key\)\);/, "the look before closes without a question, or stays");
  assert.match(store, /if \(tab\.gone \|\| tab\.kind === "archive" \|\| tab\.kind === "scene" \|\| tab\.kind === "dashboard"\) return null;/, "what cannot be opened again is not offered");
  assert.match(store, /const open = tab\.kind === "archive" \? get\(\)\.closed\.filter\(\(c\) => c\.archiveId !== tab\.archiveId\) : get\(\)\.closed;/, "a closing client takes its tabs' way back with it");
  const walk = read("src/components/TabWalk.tsx");
  assert.match(walk, /if \(document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;/, "a dialog keeps its own Tab");
  assert.match(walk, /const onUp = \(e: KeyboardEvent\) => e\.key === "Control" && useApp\.getState\(\)\.endWalk\(\);/);
  assert.match(walk, /window\.addEventListener\("blur", away\);/, "a window that loses the keyboard ends the walk");
  const drag = read("src/components/tabDrag.ts");
  assert.match(drag, /if \(Math\.hypot\(e\.clientX - d\.x, e\.clientY - d\.y\) < START\) return;/, "a press that does not travel is a click");
  assert.match(drag, /if \(e\.button !== 0 \|\| key === "dashboard" \|\| \(e\.target as HTMLElement\)\.closest\("button"\)\) return;/);
  const menu = read("src/components/TabMenu.tsx");
  assert.match(menu, /else if \(act === "others"\) closeMany\(othersOf\(s\.tabs, at\.key\)\);/);
  assert.match(menu, /else if \(act === "right"\) closeMany\(rightOf\(s\.tabs, at\.key\)\);/);
  const list = read("src/components/OpenDocuments.tsx");
  assert.match(list, /useApp\.getState\(\)\.closeTab\(d\.key\)/, "closing from the list is the tab's own close: unsaved work is asked about");
  assert.match(list, /if \(e\.nativeEvent\.isComposing\) return;/);
});
