// Problems lists what the check found in every open table, not only the one in front
// (docs/REDESIGN.md C10; src/features/drawer/rules.ts, ProblemsPanel.tsx).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { MOST_OTHERS, checkWords, otherTables } from "../../src/features/drawer/rules.ts";

const tab = (key: string, kind: string, tableId?: number) => ({ key, kind, title: key, ...(tableId !== undefined && { tableId }) });

test("the other open tables: each once, in the tabs' order, never the one in front", () => {
  const tabs = [tab("home", "home"), tab("a", "table", 1), tab("client", "archive"), tab("b", "table", 2), tab("b2", "table", 2), tab("pic", "asset"), tab("c", "table", 3), tab("broken", "table")];
  assert.deepEqual(otherTables(tabs, 2).tables.map((t) => t.key), ["a", "c"]);
  assert.deepEqual(otherTables(tabs, null).tables.map((t) => t.key), ["a", "b", "c"], "a client's page in front: every open table; one shown in two tabs is one table");
  assert.deepEqual(otherTables(tabs, 1), { tables: [tabs[3], tabs[6]], rest: 0 });
  assert.deepEqual(otherTables([tab("a", "table", 1)], 1), { tables: [], rest: 0 }, "one table open, and in front: no others");
  assert.deepEqual(otherTables([], null), { tables: [], rest: 0 });
});

test("no more are checked than the panel says, and it says how many are left", () => {
  const many = Array.from({ length: MOST_OTHERS + 4 }, (_, i) => tab(`t${i}`, "table", i + 1));
  const got = otherTables(many, 1);
  assert.equal(got.tables.length, MOST_OTHERS);
  assert.equal(got.rest, 3, "the one in front is not among those left");
  assert.equal(got.tables[0]!.key, "t1");
});

test("what a check found is said in words", () => {
  assert.equal(checkWords(0, 0), "No problems");
  assert.equal(checkWords(1, 0), "1 error");
  assert.equal(checkWords(2, 1), "2 errors, 1 warning");
  assert.equal(checkWords(0, 5), "5 warnings");
});

test("the panel checks each as it checks the one in front, and a press brings a table to the front", () => {
  const panel = readFileSync(new URL("../../src/features/drawer/ProblemsPanel.tsx", import.meta.url), "utf8");
  assert.match(panel, /function OtherTable\(\{ tabKey, tableId, title \}[^)]*\) \{\s+const info = useApp\(\(s\) => s\.tables\[tableId\]\);\s+const \{ value: issues, stale, error \} = useRenewed\(tableId, info\?\.state, RENEW_DELAY, \(\) => api\.tableValidate\(tableId\)\);/, "read when the panel opens and a moment after the table changed, never while a change runs");
  assert.match(panel, /onClick=\{\(\) => useApp\.getState\(\)\.activate\(tabKey\)\}/);
  assert.match(panel, /const tabs = useApp\(\(s\) => s\.tabs\);\s+const \{ tables, rest \} = otherTables\(tabs, front\);/, "the list is made outside the selector");
  assert.match(panel, /<OtherTables front=\{tableId\} /);
  assert.match(panel, /error \? "Could not be checked" : !issues \? "Checking…" : checkWords\(errors, warnings\)/, "a check that failed is said, never shown as no problems");
});
