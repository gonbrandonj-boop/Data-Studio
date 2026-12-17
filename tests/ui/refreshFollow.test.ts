// After Refresh lists an extracted folder again, a tab follows its file by name to its new place in the list, or
// says the file is gone and takes no edits; it never shows or edits the file now at its old place. The tab rules run;
// the screens reach React and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { followTabs, keptText, shownPlaces } from "../../src/features/legacy/follow.ts";
import { legacyFileKey } from "../../src/features/legacy/text.ts";
import type { Tab } from "../../src/stores/app.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const map: Tab = { key: "asset:1:5", kind: "asset", title: "EP6 · 0.wld", archiveId: 1, asset: { type: "world", entry: 5 } };
const text: Tab = { key: legacyFileKey(1, { entry: 7 }, false), kind: "legacyfile", title: "EP6 · a.txt", archiveId: 1 };
const other: Tab = { key: "asset:2:5", kind: "asset", title: "EP4 · 0.wld", archiveId: 2, asset: { type: "world", entry: 5 } };
const beside: Tab = { key: legacyFileKey(1, { root: "config.ini" }, false), kind: "legacyfile", title: "config.ini", archiveId: 1 };
const tabs = [map, text, other, beside];

test("Refresh is asked about the place of each file of the folder a tab shows, once", () => {
  assert.deepEqual(shownPlaces([...tabs, { ...map, key: "asset:1:5:t.dds" }], 1), [5, 7]);
  assert.deepEqual(shownPlaces(tabs, 3), []);
});

test("with the list reordered, each tab follows its file to its place now, and its editor reads it anew", () => {
  const now = followTabs(tabs, 1, [5, 7], [9, 3]);
  assert.deepEqual(now[0], { ...map, opened: 1, asset: { type: "world", entry: 9 } });
  assert.deepEqual(now[1], { ...text, opened: 1, entry: 3 });
  // Its key stays, so what was typed in it stays with it; another folder's tabs and files of no place are left.
  assert.equal(now[0]!.key, map.key);
  assert.equal(now[2], other);
  assert.equal(now[3], beside);
  // A file still at its place leaves its tab as it was.
  assert.equal(followTabs(tabs, 1, [5, 7], [5, 7])[0], tabs[0]);
});

test("with the file removed, its tab is gone; a tab Refresh was not asked about is gone too", () => {
  const now = followTabs(tabs, 1, [5, 7], [null, 7]);
  assert.deepEqual(now[0], { ...map, kind: "legacyfile", gone: true });
  assert.equal(now[1], text);
  assert.equal(followTabs(tabs, 1, [7], [7])[0]!.gone, true);
  // A gone tab is asked about no more, and follows nothing after.
  assert.deepEqual(shownPlaces(now, 1), [7]);
  assert.equal(followTabs(now, 1, [7], [2])[0], now[0]);
});
test("an edit after Refresh goes to the place the tab follows: its editor is given it, and shows it anew", () => {
  const app = read("src/App.tsx");
  assert.match(app, /<AssetTab key=\{`\$\{tab\.key\}\|\$\{tab\.opened \?\? 0\}`\} tabKey=\{tab\.key\} type=\{tab\.asset\.type\} archiveId=\{tab\.archiveId\} entry=\{tab\.asset\.entry\}/);
  assert.match(read("src/features/legacy/LegacyFile.tsx"), /const shown = `\$\{tab\?\.opened \?\? 0\}`;\s+return hex \? <HexView key=\{shown\} archiveId=\{archiveId\} at=\{at\} \/> : <TextEditor key=\{shown\} tabKey=\{tabKey\} archiveId=\{archiveId\} at=\{at\} \/>;/);
  assert.match(read("src/features/legacy/LegacyMapEdit.tsx"), /mapEditApi\.save\(archiveId, entry, /);
  assert.match(read("src/features/legacy/LegacyFile.tsx"), /const at = tab\?\.entry === undefined \? file\.at : \{ entry: tab\.entry \};/);
  const header = read("src/features/legacy/ExtractedHeader.tsx");
  assert.match(header, /const asked = shownPlaces\(useApp\.getState\(\)\.tabs, id\);\s+const \{ archive: view, follow, notKept \} = await legacyApi\.refresh\(id, episode8, asked\);/);
  assert.match(header, /tabs: followTabs\(s\.tabs, id, asked, follow\),\s+inspector: s\.inspector\?\.archiveId === id \? null : s\.inspector,/);
  assert.match(read("src-tauri/src/legacy/extracted.rs"), /follow: Option<Vec<usize>>,\s+\) -> CommandResult<Refreshed>/);
});

test("a gone tab shows no editor, and what was typed in it, to type again", () => {
  // Any gone tab is a file tab, shown by LegacyFile before any editor; its key and title stay.
  const gone = followTabs(tabs, 1, [5, 7], [null, null]);
  assert.deepEqual(gone[0], { ...map, kind: "legacyfile", gone: true });
  assert.deepEqual(gone[1], { ...text, kind: "legacyfile", gone: true });
  const file = read("src/features/legacy/LegacyFile.tsx");
  assert.match(file, /const tab = useApp\(\(s\) => s\.tabs\.find\(\(t\) => t\.key === tabKey\)\);\s+if \(tab\?\.gone\) return <GoneFile tabKey=\{tabKey\} \/>;/);
  assert.match(read("src/features/legacy/changes.ts"), /!t\.gone && replaced\.includes\(t\.asset\.entry\)/);
  const words = (op: { op: string }) => `edit ${op.op}`;
  assert.equal(keptText(undefined, words), "");
  assert.equal(keptText({ base: "b", seen: "s", ops: [], list: null }, words), "");
  const ops = [{ op: "set" as const, list: "place0", row: 0, column: "x", value: "5.5" }];
  assert.equal(keptText({ base: "b", seen: "s", ops, list: null, refused: [{ op: { op: "delete", list: "place2", at: 1 }, why: "w" }] }, words), "edit set\nedit delete");
  assert.equal(keptText({ text: "a", typed: "typed text", sha256: "x" }, words), "typed text");
  assert.equal(keptText({ base: "b", sets: [{ n: 1 }] }, words), JSON.stringify({ base: "b", sets: [{ n: 1 }] }, null, 2));
});

// Each map edit, save and heights out names the tab's file as its first reading had it, beside its
// place; the backend refuses one whose place holds another file now (refresh_follow_tests.rs runs that).
test("a map tab's edits name its file, pinned by their first reading; a job queued before Refresh still names it", async () => {
  const { editInTurn, keptAfter } = await import("../../src/lib/legacy/mapEditApi.ts");
  const answer = (title: string) => ({ title, seen: "s", base: "b", ops: [], lists: [], names: {}, side: null, rows: null }) as never;
  const first = keptAfter({ base: null, seen: null, ops: [], list: null }, answer("world\\a.wld"));
  assert.equal(first.name, "world\\a.wld");
  assert.equal(keptAfter(first, answer("world\\b.wld")).name, "world\\a.wld", "never taken from a later answer");
  let kept = first;
  const sent: (string | undefined)[] = [];
  const conflict = Object.assign(new Error("This tab's file world\\a.wld is not at its place …"), { code: "conflict" });
  const op = { op: "set" as const, list: "place0", row: 0, column: "x", value: "5.5" };
  await assert.rejects(
    editInTurn("t", { get: () => kept, set: (d) => (kept = d) }, (d) => ({ ...d, ops: [op] }), (d) => (sent.push(d.name), Promise.reject(conflict))),
  );
  assert.deepEqual(sent, ["world\\a.wld"]);
  assert.equal(kept.refused?.length, 1, "a refused edit stays listed, with why");
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(page, /mapEditApi\.edit\(archiveId, entry, d\.name \?\? null, d\.base, d\.ops, d\.list\)/);
  assert.match(page, /mapEditApi\.save\(archiveId, entry, d\.name \?\? view\.title, /);
  assert.match(page, /mapEditApi\.heightsOut\(archiveId, entry, d\(\)\.name \?\? view\.title, /);
});

test("an episode not kept after the folder was listed again: the tabs follow first, then its words show", () => {
  const header = read("src/features/legacy/ExtractedHeader.tsx");
  assert.match(header, /tabs: followTabs\(s\.tabs, id, asked, follow\),[\s\S]*?\}\)\);\s+\/\/[^\n]*\n\s+if \(notKept\) toast\("error", notKept, "message"\);/);
  assert.match(read("src-tauri/src/legacy/extracted.rs"), /pub not_kept: Option<String>,/);
});

test("a text tab that followed its file saves what was typed when the file holds the bytes typed over", () => {
  const editor = read("src/features/legacy/TextEditor.tsx");
  assert.match(editor, /const moved = left\?\.at !== undefined && left\.at !== atKey && left\.sha256 === f\.sha256;/);
  assert.match(editor, /seen: moved \? f\.seen : left\.seen/);
  assert.match(editor, /typed: textRef\.current, at: atKey \} satisfies Draft/);
});
