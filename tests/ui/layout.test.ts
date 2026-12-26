import { atRight, columnWidth, roomBelow } from "../../src/features/table/common.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import type { CellKind, ColumnView } from "../../src/lib/api.ts";
import {
  columnGroups, columnOffsets, DENSITY, displayOrder, dropColumn, EMPTY_COLUMNS, fitWidth, fullOrder, groupVisible, headerRoom, isDrag, moveColumn, pageRows,
  scrollLeftFor, setGroupVisible, setHidden, setPinned, setWidth, shouldClearOnDisplay, type ColumnLayout,
} from "../../src/features/table/layout.ts";

// Direction D v31's grid rows, as measured on its Items grid: 33 standard, 25 compact. 40 is the studio's own third step.
test("densities are 25, 33 and 40 px", () => {
  assert.deepEqual(DENSITY, { compact: 25, comfortable: 33, spacious: 40 });
});
test("pageRows moves by a screen less one row, at least one", () => {
  assert.equal(pageRows(400, 40), 9);
  assert.equal(pageRows(400, 28), 13);
  assert.equal(pageRows(10, 48), 1);
});

const keys = ["a", "b", "c", "d"];
const L = (p: Partial<ColumnLayout>): ColumnLayout => ({ ...EMPTY_COLUMNS, ...p });
test("displayOrder puts pinned columns first and drops hidden ones", () => {
  assert.deepEqual(displayOrder(keys, L({ order: ["d", "c", "b", "a"], hidden: ["b"], pinned: ["a"] })), [0, 3, 2]);
});
test("columns the layout does not list come after it in schema order; unknown keys are ignored", () => {
  assert.deepEqual(fullOrder(["a", "b", "c"], L({ order: ["c", "zz", "c"] })), ["c", "a", "b"]);
  assert.deepEqual(displayOrder(keys, L({ order: ["c", "zz"] })), [2, 0, 1, 3]);
});
test("a header dropped on another takes its place, and pinned columns stay with pinned ones", () => {
  const shown = (l: ColumnLayout) => displayOrder(keys, l).map((i) => keys[i]).join("");
  assert.equal(shown(dropColumn(EMPTY_COLUMNS, keys, "a", "c")), "bcad");
  assert.equal(shown(dropColumn(EMPTY_COLUMNS, keys, "d", "b")), "adbc");
  const hidden = L({ hidden: ["b"] });
  assert.equal(shown(dropColumn(hidden, keys, "c", "a")), "cad");
  const pinned = L({ pinned: ["b", "d"] }); // shown: b d a c
  assert.equal(shown(dropColumn(pinned, keys, "d", "b")), "dbac");
  assert.equal(shown(dropColumn(pinned, keys, "c", "a")), "bdca");
  assert.equal(dropColumn(pinned, keys, "a", "d"), pinned);
  assert.equal(dropColumn(pinned, keys, "d", "c"), pinned);
  assert.equal(dropColumn(EMPTY_COLUMNS, keys, "a", "a"), EMPTY_COLUMNS);
  assert.equal(dropColumn(EMPTY_COLUMNS, keys, "a", "gone"), EMPTY_COLUMNS, "a column the list no longer has");
});
test("a press on a header that moves less than 5 px is a click, which sorts", () => {
  assert.equal(isDrag(0), false);
  assert.equal(isDrag(-4), false);
  assert.equal(isDrag(5), true);
  assert.equal(isDrag(-5), true);
});
test("moveColumn moves within the full order, clamped", () => {
  assert.deepEqual(moveColumn(EMPTY_COLUMNS, keys, "d", 0).order, ["d", "a", "b", "c"]);
  assert.deepEqual(moveColumn(EMPTY_COLUMNS, keys, "a", 99).order, ["b", "c", "d", "a"]);
});
test("the last visible column cannot be hidden", () => {
  const l = L({ hidden: ["a", "b", "c"] });
  assert.equal(setHidden(l, keys, "d", true), l);
  assert.equal(setGroupVisible(EMPTY_COLUMNS, keys, keys, false), EMPTY_COLUMNS);
  assert.deepEqual(setGroupVisible(EMPTY_COLUMNS, keys, ["a", "b"], false).hidden, ["a", "b"]);
  assert.equal(groupVisible(L({ hidden: ["b"] }), ["a", "b"]), false);
});
test("setWidth clamps and setPinned toggles", () => {
  assert.equal(setWidth(EMPTY_COLUMNS, "a", 5).widths.a, 48);
  assert.equal(setWidth(EMPTY_COLUMNS, "a", 9999).widths.a, 800);
  assert.deepEqual(setPinned(setPinned(EMPTY_COLUMNS, "b", true), "b", false).pinned, []);
});
test("columnOffsets and scrollLeftFor keep a column clear of the sticky ones", () => {
  const o = columnOffsets([100, 50, 80, 120], 1);
  assert.deepEqual(o, { left: [0, 100, 150, 230], pinnedWidth: 100, total: 350 });
  assert.equal(scrollLeftFor(0, o, 1, 0, 300, 56), null);
  assert.equal(scrollLeftFor(3, o, 1, 0, 300, 56), 106);
  assert.equal(scrollLeftFor(1, o, 1, 106, 300, 56), 0);
  assert.equal(scrollLeftFor(2, o, 1, 0, 300, 56), null);
});
test("a fitted column leaves its header whole: padding 16, sort arrow 14, its number 11.2, note icon 13", () => {
  assert.ok(fitWidth([32 + headerRoom("")], 0) >= 32 + 16 + 14 + 11.2);
  assert.ok(fitWidth([32 + headerRoom("a note")], 0) >= 32 + 16 + 14 + 11.2 + 13);
});
test("fitWidth pads and clamps", () => {
  assert.equal(fitWidth([10, 70.2], 0), 95);
  assert.equal(fitWidth([], 0), 48);
  assert.equal(fitWidth([2000], 0), 800);
  assert.equal(fitWidth([50], 150), 224);
});
test("columnGroups groups by kind and names the offset-named record values", () => {
  const col = (key: string, kind: CellKind): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });
  const g = columnGroups([col("key", "integer"), col("name", "utf8"), col("record1c", "integer"), col("record_a8", "integer"), col("jobs", "numbers"), col("fixed_record", "list")]);
  assert.deepEqual(g.map((x) => [x.id, x.keys]), [
    ["text", ["name"]],
    ["numbers", ["key", "record1c", "record_a8"]],
    ["numberLists", ["jobs"]],
    ["nested", ["fixed_record"]],
    ["unnamed", ["record1c", "record_a8"]],
  ]);
  const item = columnGroups([col("key", "integer"), col("name", "utf8"), col("record4c", "integer"), { ...col("attack", "integer"), partOf: "fixed_record" }]);
  assert.deepEqual(item.map((x) => [x.id, x.keys]), [["names", ["key", "name"]], ["attack", ["attack"]], ["trade", ["record4c"]]]);
  assert.deepEqual(columnGroups([{ ...col("mob_id", "integer"), partOf: "#" }, col("display_name", "utf8")]).map((x) => x.id), ["text", "numbers"]);
});

test("shouldClearOnDisplay: only a real change of the same view clears", () => {
  const v = (key: string | null, path = "[]") => ({ key, path });
  assert.equal(shouldClearOnDisplay(v(null), v("0,1,2")), false); // the first head of a view
  assert.equal(shouldClearOnDisplay(v("0"), v(null)), false);
  assert.equal(shouldClearOnDisplay(v("0,1,2"), v("0,1,2")), false);
  assert.equal(shouldClearOnDisplay(v("0,1,2"), v("0,2")), true); // hide
  assert.equal(shouldClearOnDisplay(v("0,1,2"), v("2,1,0")), true); // reorder or pin
  assert.equal(shouldClearOnDisplay(v("0,1,2", "a"), v("0,1", "b")), false); // another view: the path effect clears
});
test("numbers, and the title over them, stand at the right unless a name is beside them", () => {
  for (const kind of ["integer", "float", "numbers"] as const) assert.deepEqual([atRight(kind, false), atRight(kind, true)], [true, false]);
  for (const kind of ["utf8", "codePage", "bool", "list"] as const) assert.equal(atRight(kind, false), false);
});
test("a column's first width keeps its title whole when a sort by two columns comes: padding 16, arrow 14, number 11.2, note 13", () => {
  const cooldown = { key: "cooldown", step: "cooldown", ty: "uint", kind: "integer", editable: true, note: "", fixedLen: null, title: "Cooldown" } as const;
  assert.ok(columnWidth(cooldown) >= 61 + 16 + 14 + 11.2); // 61: "Cooldown" in the header's font, wide for its length
  assert.ok(columnWidth({ ...cooldown, note: "a note" }) >= 61 + 16 + 14 + 11.2 + 13);
});

test("the row header (numbers and names) is dragged wider like a column, and kept with the layout", async () => {
  const { ROW_HEAD, setWidth: width, EMPTY_COLUMNS: none } = await import("../../src/features/table/layout.ts");
  assert.equal(width(none, ROW_HEAD, 300).widths[ROW_HEAD], 300);
  const fs = await import("node:fs");
  const grid = fs.readFileSync(new URL("../../src/features/table/Grid.tsx", import.meta.url), "utf8");
  assert.ok(grid.includes("onMouseDown={(e) => startResize(e, ROW_HEAD, -1)}"), "its edge in the header");
  assert.ok(grid.includes("const w0 = hi < 0 ? numberCol"), "dragged from its own width");
  const editor = fs.readFileSync(new URL("../../src/features/TableEditor.tsx", import.meta.url), "utf8");
  assert.ok(editor.includes("const numberCol = layout.widths[ROW_HEAD] ??"), "the dragged width is used");
});

test("a panel under a toolbar button is no taller than the window has room for", async () => {
  const fs = await import("node:fs");
  const common = fs.readFileSync(new URL("../../src/features/table/common.ts", import.meta.url), "utf8");
  // The Columns panel at the least window (1100 x 680): its top at 222, the table's card cut at 638, where 70% of the
  // window would end 60 px under the card.
  assert.equal(roomBelow(222, 638), 404);
  assert.ok(222 + roomBelow(222, 638) < 638, "its last buttons are in the card");
  assert.equal(roomBelow(222.4, 920), 685);
  assert.equal(roomBelow(700, 638), 0, "never negative");
  assert.ok(common.includes("roomBelow(panel.getBoundingClientRect().top, lowerEdge(panel))"), "down to the box that cuts it, not the window");
  assert.ok(common.includes("if (panel.getBoundingClientRect().height > room) panel.style.maxHeight = `${room}px`;"), "the panel is held to it");
});
