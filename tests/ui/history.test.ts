// The History of a table (src/features/history): named snapshots that are there after a restart and are put back as
// one change; what its window says, and that it writes nothing but through the backend's own checks.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { diffSaid, grouped, keptSaid, lookSaid, NAME_MOST, nameProblem } from "../../src/features/history/rules.ts";
import type { Kept } from "../../src/features/history/api.ts";

const kept = (over: Partial<Kept> = {}): Kept => ({ file: "0001700000000-0.snap", name: "Before the event", at: 1_700_000_000_000, size: 2048, unsaved: 0, auto: false, problem: null, ...over });

test("a name is one line, not empty and not too long, as the backend takes it", () => {
  assert.equal(nameProblem("Before the event"), null);
  assert.equal(nameProblem("   "), "Give the snapshot a name");
  assert.equal(nameProblem("x".repeat(NAME_MOST)), null);
  assert.equal(nameProblem("x".repeat(NAME_MOST + 1)), `A name is at most ${NAME_MOST} characters`);
  assert.equal(nameProblem("two\nlines"), "A name is one line of text");
  const rust = readFileSync("src-tauri/src/table_history.rs", "utf8");
  assert.match(rust, new RegExp(`const NAME_MOST: usize = ${NAME_MOST};`), "the same limit on both sides");
});

test("what putting a snapshot back would change is said before it is done", () => {
  assert.equal(diffSaid({ field: "items", now: 4120, then: 4118 }), "items: 4,120 rows now, 4,118 rows in the snapshot");
  assert.equal(diffSaid({ field: "items", now: 1, then: 1 }), "items: 1 row, with other values");
  assert.equal(diffSaid({ field: "version", now: null, then: null }), "version: another value");
  assert.match(lookSaid([]), /there is nothing to put back/);
  assert.match(lookSaid([{ field: "items", now: 2, then: 3 }]), /changes 1 list of the table, as one change\. One Undo takes it back, nothing is saved by it, and the table as it is now is kept as a snapshot first\./);
  assert.match(lookSaid([{ field: "a", now: 1, then: 2 }, { field: "b", now: 1, then: 2 }]), /changes 2 lists/);
});

test("a snapshot says when it was taken and what the table held unsaved; one that does not read says why", () => {
  const when = () => "14 Nov 2023, 22:13", size = () => "2.00 KiB";
  assert.equal(keptSaid(kept(), when, size), "14 Nov 2023, 22:13 · 2.00 KiB, of the table as saved");
  assert.equal(keptSaid(kept({ unsaved: 3 }), when, size), "14 Nov 2023, 22:13 · 2.00 KiB, with 3 unsaved changes at the time");
  assert.equal(keptSaid(kept({ problem: "its values are not whole" }), when, size), "It does not read: its values are not whole");
  const all = [kept({ file: "c" }), kept({ file: "b", auto: true }), kept({ file: "a" })];
  assert.deepEqual(grouped(all).own.map((k) => k.file), ["c", "a"]);
  assert.deepEqual(grouped(all).auto.map((k) => k.file), ["b"]);
});

test("the window looks before it puts back, puts back what it looked at, and removes only after a second press", () => {
  const page = readFileSync("src/features/history/HistoryLayer.tsx", "utf8");
  assert.match(page, /const done = await historyApi\.restore\(tableId, look\.kept\.file, look\.revision\)\.catch\(\(e: unknown\) => \{\s+setLook\(null\);[^\n]*\n\s+throw e;\s+\}\);/, "the revision it looked at goes with the restore, and a refused one drops the look it was made from");
  assert.equal(page.match(/historyApi\.restore\(/g)?.length, 1);
  assert.match(page, /disabled=\{busy \|\| look\.differs\.length === 0 \|\| !info\.editable\}/);
  assert.match(page, /removing === k\.file \? \(\s+<>\s+<Button tone="danger" disabled=\{busy\} onClick=\{\(\) => void remove\(k\.file\)\}>Remove it for good<\/Button>/);
  assert.match(page, /stepGroup\("Undo", tableId\)/);
  assert.match(page, /They are not a save: the client's files change only when you save\./);
  const api = readFileSync("src/features/history/api.ts", "utf8");
  assert.deepEqual([...api.matchAll(/invoke<[^(]+\("(\w+)"/g)].map((m) => m[1]), ["table_history", "table_history_keep", "table_history_look", "table_history_restore", "table_history_remove"]);
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  for (const name of ["table_history", "table_history_keep", "table_history_look", "table_history_restore", "table_history_remove"]) assert.match(lib, new RegExp(`table_history::${name},`));
});

test("the backend keeps snapshots in the studio's own folder, whole or not at all, and never outside a table's folder", () => {
  const rust = readFileSync("src-tauri/src/table_history.rs", "utf8");
  assert.match(rust, /profile\.join\(crate::edition::NAME\);\s+studio\.join\(FOLDER\)\.join\(Journals::key\(of, title\)\)/);
  assert.match(rust, /file\.sync_all\(\)\?;\s+drop\(file\);\s+std::fs::rename\(&temp, dir\.join\(&name\)\)/, "written whole under another name, then renamed");
  assert.match(rust, /stem\.bytes\(\)\.all\(\|b\| b\.is_ascii_digit\(\) \|\| b == b'-'\)/, "a file name with a folder in it is refused");
  assert.match(rust, /if doc\.session\.revision\(\) != revision \{/);
  assert.match(rust, /let before = keep_in\(dir, doc, &label, true\)/, "the table as it is now is kept first");
  assert.doesNotMatch(rust, /remove_dir|remove_dir_all/);
});

test("History is a command of the table in front, and the Changes panel leads to it", () => {
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /"table\.history": \(\) => \{\s+const s = useApp\.getState\(\);\s+const tableId = s\.tabs\.find\(\(t\) => t\.key === s\.activeTab\)\?\.tableId;\s+if \(tableId !== undefined\) askHistory\(tableId\);/);
  assert.match(readFileSync("src/features/drawer/ChangesPanel.tsx", "utf8"), /onClick=\{\(\) => askHistory\(tableId\)\}/);
});
