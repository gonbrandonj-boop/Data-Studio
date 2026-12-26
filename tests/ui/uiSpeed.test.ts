import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { RowView } from "../../src/lib/api.ts";
import { refetchPlan, sameRow } from "../../src/features/table/pages.ts";
import { keyedCache } from "../../src/lib/keyedCache.ts";
import { knownPlace, type Around } from "../../src/features/record/neighbour.ts";
import { sameShown } from "../../src/features/record/form.ts";
import { atlasCache } from "../../src/features/table/atlases.ts";

const row = (text: string, extra: Partial<RowView> = {}): RowView => ({
  index: 3, step: 3, label: "3", cells: [{ text, kind: "integer", absent: false, editable: true }, { text: "x", kind: "utf8", absent: false, editable: true, label: "L" }], ...extra,
});

test("after an edit the pages shown are read again and the others dropped", () => {
  assert.deepEqual(refetchPlan([0, 1, 2, 5], new Set([1, 2])), { refetch: [1, 2], drop: [0, 5] });
  assert.deepEqual(refetchPlan([0], new Set()), { refetch: [], drop: [0] });
  assert.deepEqual(refetchPlan([], new Set([0])), { refetch: [], drop: [] });
});

test("sameRow tells a changed cell, name or icon from an unchanged row", () => {
  assert.equal(sameRow(row("1"), row("1")), true);
  assert.equal(sameRow(row("1"), row("2")), false, "a cell's text");
  assert.equal(sameRow(row("1"), row("1", { name: "Sword" })), false, "a name came");
  assert.equal(sameRow(row("1", { name: "A" }), row("1", { name: "B" })), false);
  const icon = { file: "a.dds", fallback: null, columns: 4, rows: 4, column: 1, row: 0 };
  assert.equal(sameRow(row("1", { icon }), row("1", { icon: { ...icon } })), true, "an equal icon of another object");
  assert.equal(sameRow(row("1", { icon }), row("1", { icon: { ...icon, column: 2 } })), false);
  const fewer = row("1");
  fewer.cells.pop();
  assert.equal(sameRow(row("1"), fewer), false, "another number of cells");
  const labelled = row("1");
  labelled.cells[0]!.label = "Named";
  assert.equal(sameRow(row("1"), labelled), false, "a label came");
});

test("keyedCache answers a key once per version, and forgets failures and old versions", async () => {
  const cache = keyedCache<string>();
  let calls = 0;
  const load = (v: string) => () => (calls++, Promise.resolve(v));
  assert.equal(await cache.get("a", "v1", "k", load("one")), "one");
  assert.equal(await cache.get("a", "v1", "k", load("two")), "one", "kept");
  assert.equal(calls, 1);
  assert.equal(await cache.get("b", "v1", "k", load("b")), "b", "another scope is its own");
  assert.equal(await cache.get("a", "v2", "k", load("new")), "new", "a new version forgets the old answers");
  assert.equal(await cache.get("a", "v2", "k", load("again")), "new");
  cache.set("a", "v2", "k", "written");
  assert.equal(await cache.get("a", "v2", "k", load("no")), "written", "a write's answer is kept");
  await assert.rejects(cache.get("a", "v2", "bad", () => Promise.reject(new Error("no"))));
  assert.equal(await cache.get("a", "v2", "bad", load("ok")), "ok", "a failure is asked again");
});

test("Next and Previous reuse the rows read beside, only at the same revision, filter and sort", () => {
  const around: Around = { from: 4, rows: [{ index: 10, step: 10 }, { index: 7, step: 7 }, { index: 22, step: 22 }], revision: "1|5", filter: "f", sort: "[]" };
  const now = { revision: "1|5", filter: "f", sort: "[]" };
  assert.deepEqual(knownPlace(around, 22, now), { position: 6, step: 22 });
  assert.deepEqual(knownPlace(around, 10, now), { position: 4, step: 10 });
  assert.equal(knownPlace(around, 99, now), null, "not a row read beside");
  assert.equal(knownPlace(around, 22, { ...now, revision: "2|5" }), null, "an edit since");
  assert.equal(knownPlace(around, 22, { ...now, filter: "g" }), null);
  assert.equal(knownPlace(around, 22, { ...now, sort: '[{"key":"a"}]' }), null);
  assert.equal(knownPlace(null, 22, now), null);
});

test("sameShown compares a field's reading by value and leaves functions out", () => {
  const f = { label: "A", at: [["a"]], options: [[1, "one"]], warn: () => true };
  assert.equal(sameShown(f, { label: "A", at: [["a"]], options: [[1, "one"]], warn: () => false }), true);
  assert.equal(sameShown(f, { ...f, at: [["b"]] }), false);
  assert.equal(sameShown(f, { ...f, label: "B" }), false);
  assert.equal(sameShown({ text: "1", beside: { agrees: true } }, { text: "1", beside: { agrees: false } }), false);
  assert.equal(sameShown({ text: "1", unit: undefined }, { text: "1" }), true);
  assert.equal(sameShown({ text: "1" }, { text: "1", unit: "s" }), false);
});

test("an atlas cache rearmed for a new editor tells its first failure again, without fetching again", async () => {
  let loads = 0;
  const cache = atlasCache({ load: () => (loads++, Promise.reject(new Error("gone"))), url: () => "u", revoke: () => undefined });
  const a = cache.get({ file: "x.dds", fallback: null, columns: 1, rows: 1, column: 0, row: 0 });
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(a.done, true);
  assert.equal(cache.reportOnce(), true);
  assert.equal(cache.reportOnce(), false);
  cache.rearm();
  assert.equal(cache.reportOnce(), true);
  cache.get({ file: "x.dds", fallback: null, columns: 1, rows: 1, column: 0, row: 0 });
  assert.equal(loads, 1, "kept until cleared or retried");
});

test("a search starts soon enough after a key that its results are painted within 100 ms", () => {
  // docs/PERFORMANCE.md: the search itself and its painting took about 35 ms at the 95th percentile's worst (46 ms), so the
  // wait before it may be 50 ms at most.
  const MOST_WAIT_MS = 50;
  /** The wait `name`, set in `file`, and waited in each of `users` (Find and Quick edit share one). */
  const wait = (file: string, name: string, users: readonly string[]): number => {
    const value = new RegExp(`^(?:export )?const ${name} = (\\d+);$`, "m").exec(readFileSync(file, "utf8"));
    assert.ok(value, `${file} names ${name}`);
    for (const user of users) assert.match(readFileSync(user, "utf8"), new RegExp(`\\}?, ${name}\\);`), `${user} waits ${name}`);
    return Number(value[1]);
  };
  const waits = [
    ["src/features/findRules.ts", "SEARCH_AFTER_MS", ["src/features/Find.tsx", "src/components/QuickTables.tsx"]],
    ["src/features/table/useViews.ts", "FILTER_AFTER_MS", ["src/features/table/useViews.ts"]],
  ] as const;
  for (const [file, name, users] of waits) {
    const ms = wait(file, name, users);
    assert.ok(ms > 0 && ms <= MOST_WAIT_MS, `${name} is ${ms} ms`);
  }
});
