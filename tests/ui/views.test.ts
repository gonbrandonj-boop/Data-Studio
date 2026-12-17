import { test } from "node:test";
import assert from "node:assert/strict";
import type { CellKind, ColumnView } from "../../src/lib/api.ts";
import type { Chip } from "../../src/features/table/filters.ts";
import { builtinViews, BY_KIND, DEFAULT_LAYOUT, focusLayout, newViewId, readLayout, sameLayout, shownColumns, toSaved, viewKey, withColumns, withQuick, type ViewLayout } from "../../src/features/table/views.ts";

const col = (key: string, kind: CellKind): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });
test("viewKey replaces row indexes", () => {
  assert.equal(viewKey("ITEM", ["items"]), "ITEM:items");
  assert.equal(viewKey("NPCQ", ["quests", 3, "start_items"]), "NPCQ:quests.*.start_items");
});
test("readLayout falls back to defaults for missing or wrong values", () => {
  const l = readLayout({ density: "huge", sort: [{ key: "id", descending: true }, { key: 5 }], chips: "x", columns: { order: ["a", 1], widths: { a: 100, b: "w", c: 3 } } });
  assert.equal(l.density, "comfortable");
  assert.deepEqual(l.sort, [{ key: "id", descending: true }]);
  assert.deepEqual(l.chips, []);
  assert.deepEqual(l.columns, { order: ["a"], hidden: [], widths: { a: 100 }, pinned: [] });
  assert.equal(l.expression, "");
});
test("toSaved keeps the fields it does not know", () => {
  const s = toSaved({ id: "v1", name: "Mine", builtin: false, layout: { ...DEFAULT_LAYOUT, density: "compact" } }, { tileSize: 3, density: "spacious" });
  assert.equal(s.layout.tileSize, 3);
  assert.equal(s.layout.density, "compact");
});
test("sameLayout ignores key order and sees real changes", () => {
  const a = { ...DEFAULT_LAYOUT, columns: { order: [], hidden: [], widths: { a: 100, b: 90 }, pinned: [] } };
  const b = { ...DEFAULT_LAYOUT, columns: { order: [], hidden: [], widths: { b: 90, a: 100 }, pinned: [] } };
  assert.equal(sameLayout(a, b), true);
  assert.equal(sameLayout(a, { ...a, density: "compact" }), false);
});
test("builtinViews: every list has All columns and Names and text; items open on By kind and add Stats", () => {
  const cols = [{ ...col("type", "integer"), partOf: "key" }, col("key", "integer"), col("name", "utf8"), col("name_text", "codePage"), col("model", "integer"), { ...col("attack", "integer"), partOf: "fixed_record" }];
  const [first, ...item] = builtinViews("ITEM", ["items"], cols, "key");
  assert.deepEqual([first!.id, first!.layout], [BY_KIND, DEFAULT_LAYOUT]);
  assert.deepEqual(item.map((v) => v.id), ["builtin:all", "builtin:text", "builtin:item-stats"]);
  assert.deepEqual(item[1]!.layout.columns.hidden, ["model", "attack"]);
  assert.deepEqual(item[2]!.layout.columns.hidden, ["key", "name", "name_text", "model"]);
  assert.deepEqual(item[2]!.layout.columns.order.slice(0, 2), ["type", "type_id"]);
  const quick = { key: "jobs[2]", op: "in", value: "1..9", label: "Class: x", quick: "class:2" };
  assert.deepEqual(readLayout({ chips: [{ ...quick, other: 1 }, { key: "a", op: "what", value: "" }] }).chips, [quick]);
  assert.deepEqual(builtinViews("MONS", ["monsters"], cols, null).map((v) => v.id), ["builtin:all", "builtin:text"]);
  assert.deepEqual(builtinViews("sDRP", ["rows"], [col("mobid", "integer")], "mobid")[0]?.layout.columns.pinned, ["mobid"]);
  assert.deepEqual(builtinViews("MONS", ["monsters"], [col("model", "integer")], null).map((v) => v.id), ["builtin:all"]);
  const mons = builtinViews("MONS", ["monsters"], [{ ...col("mob_id", "integer"), partOf: "#" }, col("model", "integer"), col("display_name", "utf8")], null);
  assert.deepEqual(mons[1]!.layout.columns.hidden, ["model"]);
});
test("newViewId never repeats an existing id", () => {
  const a = newViewId([], 1000);
  assert.equal(a, "v" + (1000).toString(36));
  assert.notEqual(newViewId([a], 1000), a);
});

test("focusLayout drops chips and sort, sets the expression, keeps density and columns", () => {
  const work = {
    ...DEFAULT_LAYOUT,
    columns: { order: ["a"], hidden: ["b"], widths: { a: 100 }, pinned: ["a"] },
    chips: [{ key: "key", op: "between" as const, value: "1", value2: "2" }],
    expression: "old",
    sort: [{ key: "a", descending: true }],
    density: "compact" as const,
  };
  assert.deepEqual(focusLayout(work, "key=5"), { ...work, chips: [], sort: [], expression: "key=5" });
});

test("a view keeps grid or tiles; one saved before it did, or with another word, loads as the grid", () => {
  const tiles = { ...DEFAULT_LAYOUT, mode: "tiles" as const };
  const saved = toSaved({ id: "v1", name: "Mine", builtin: false, layout: tiles }, undefined).layout;
  assert.equal(saved.mode, "tiles");
  assert.deepEqual(readLayout(saved), tiles);
  const { mode: _, ...old } = DEFAULT_LAYOUT;
  assert.deepEqual(readLayout({ ...old, density: "compact" }), { ...DEFAULT_LAYOUT, density: "compact" });
  assert.equal(readLayout({ mode: "cards" }).mode, "grid");
  assert.equal(sameLayout(tiles, DEFAULT_LAYOUT), false, "choosing the tiles changes the view, as the density does");
  assert.equal(focusLayout(tiles, "key=5").mode, "tiles");
});

// ---- the columns of a kind -----------------------------------------------------------------------------------------------

const PLACED = [col("key", "integer"), { ...col("word24", "integer"), place: 1 }, { ...col("model", "integer"), place: 0 }, col("quality", "integer"), col("jobs", "numbers")];
const onKind = (kind: string, more: Partial<ViewLayout> = {}): ViewLayout => ({ ...DEFAULT_LAYOUT, chips: [{ key: "key", op: "in", value: "1..2", quick: `kind:${kind}` }], ...more });

test("By kind shows the columns that matter for the kind chosen, in their order, and every column with no kind or in another view", () => {
  const shown = shownColumns(onKind("lapis"), true, PLACED, "");
  assert.deepEqual([shown.order, shown.hidden], [["model", "word24"], ["key", "quality", "jobs"]]);
  assert.equal(shownColumns(DEFAULT_LAYOUT, true, PLACED, "").hidden.length, 0);
  assert.equal(shownColumns(onKind("lapis"), false, PLACED, "").hidden.length, 0);
  assert.equal(shownColumns(onKind("other"), true, PLACED.map(({ place: _, ...c }) => c), "").hidden.length, 0, "a kind with no columns of its own");
});

test("a column the filter, a chip or the sort uses is never hidden by the kind", () => {
  const hidden = (more: Partial<ViewLayout>, filter = "") => {
    const work = onKind("lapis");
    return shownColumns({ ...work, ...more, chips: [...work.chips, ...(more.chips ?? [])] }, true, PLACED, filter).hidden;
  };
  assert.deepEqual(hidden({ sort: [{ key: "quality", descending: false }] }), ["key", "jobs"]);
  assert.deepEqual(hidden({ chips: [{ key: "quality", op: "gt", value: "1" }] }), ["key", "jobs"]);
  assert.deepEqual(hidden({}, "wolf, quality >= 5"), ["key", "jobs"]);
  assert.deepEqual(hidden({}, "word24=1||jobs[2]=1"), ["key", "quality"]);
  assert.deepEqual(hidden({}, "some quality"), ["key", "quality", "jobs"], "plain words are no column");
});

test("Lapisia keeps its own hidden columns apart from Lapis, and a hidden column in use is shown while it is", () => {
  const slot = (id: string): ViewLayout => ({ ...onKind("lapis"), chips: [...onKind("lapis").chips, { key: "key", op: "in", value: "1..2", quick: `slot:${id}` }] });
  const was = shownColumns(slot("Lapisia"), true, PLACED, "");
  const hid = withColumns(slot("Lapisia"), true, was, { ...was, hidden: [...was.hidden, "model"] });
  const hidden = (w: ViewLayout, filter = "") => shownColumns({ ...w, kinds: hid.kinds }, true, PLACED, filter).hidden;
  assert.ok(hidden(slot("Lapisia")).includes("model"));
  for (const w of [slot("Lapis"), onKind("lapis")]) assert.ok(!hidden(w).includes("model"));
  assert.ok(!hidden(slot("Lapisia"), "model>1").includes("model"));
  assert.ok(!hidden({ ...slot("Lapisia"), sort: [{ key: "model", descending: true }] }).includes("model"));
  const fighter: Chip = { key: "jobs[0]", op: "in", value: "1..255", quick: "class:0" };
  for (const w of [slot("Lapisia"), onKind("lapis")]) assert.ok(!hidden({ ...w, chips: [...w.chips, fighter] }).includes("jobs"), "a quick filter too");
  assert.ok(hidden(slot("Lapisia")).includes("key"), "the kind itself is no use of its column");
  // Another column moved while the sort shows "model": hidden again once the sort is gone.
  const sorted: ViewLayout = { ...hid, sort: [{ key: "model", descending: true }] }, seen = shownColumns(sorted, true, PLACED, "");
  const moved = withColumns(sorted, true, seen, { ...seen, order: [...seen.order].reverse() });
  assert.ok(!shownColumns(moved, true, PLACED, "").hidden.includes("model"));
  assert.ok(shownColumns({ ...moved, sort: [] }, true, PLACED, "").hidden.includes("model"));
});

test("what the user hides or moves in a kind is that kind's only, widths are every kind's, and Reset brings the kind's own back", () => {
  const work = onKind("lapis"), was = shownColumns(work, true, PLACED, "");
  const hid = withColumns(work, true, was, { ...was, hidden: [...was.hidden, "model"] });
  assert.ok(shownColumns(hid, true, PLACED, "").hidden.includes("model"));
  assert.ok(!shownColumns({ ...hid, chips: onKind("mounts").chips }, true, PLACED, "").hidden.includes("model"));
  assert.equal(shownColumns({ ...hid, chips: [] }, true, PLACED, "").hidden.length, 0, "All keeps every column");
  const view = builtinViews("ITEM", ["items"], PLACED, null)[0]!;
  assert.equal(sameLayout(work, withQuick(view, work.chips)), true, "choosing a kind is no change to the view");
  assert.equal(sameLayout(hid, withQuick(view, work.chips)), false);
  assert.equal(sameLayout(withColumns(hid, true, shownColumns(hid, true, PLACED, ""), DEFAULT_LAYOUT.columns), withQuick(view, work.chips)), true, "Restore default");
  const wide = withColumns(work, true, was, { ...was, widths: { model: 200 } });
  assert.deepEqual([wide.kinds, wide.columns.widths, wide.columns.hidden], [undefined, { model: 200 }, []]);
});
