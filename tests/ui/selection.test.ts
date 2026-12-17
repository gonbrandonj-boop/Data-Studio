import { test } from "node:test";
import assert from "node:assert/strict";
import { addRange, blockOf, contains, extend, move, select, selectAll, selectRows, isSingle, hasRow, rowSpan, oneBlockProblem, spansOf, remap, rankOf, rowSelection } from "../../src/features/table/selection.ts";

test("extend makes a block from anchor to cell in any direction", () => {
  assert.deepEqual(blockOf(extend(select({ row: 5, col: 3 }), { row: 2, col: 1 }), { rows: 10, cols: 6 }), { top: 2, left: 1, rows: 4, cols: 3 });
});
test("move clamps to the bounds and grows from the anchor", () => {
  const b = { rows: 10, cols: 6 };
  assert.deepEqual(move(select({ row: 0, col: 0 }), -1, -1, b, false).active, { row: 0, col: 0 });
  assert.deepEqual(blockOf(move(select({ row: 2, col: 2 }), 2, 1, b, true), b), { top: 2, left: 2, rows: 3, cols: 2 });
});
test("selectRows covers every column", () => {
  assert.deepEqual(blockOf(selectRows(3, 1), { rows: 10, cols: 6 }), { top: 1, left: 0, rows: 3, cols: 6 });
});
test("selectAll covers the bounds", () => {
  assert.deepEqual(blockOf(selectAll(), { rows: 4, cols: 2 }), { top: 0, left: 0, rows: 4, cols: 2 });
});
test("addRange keeps the earlier block and lists its rows once", () => {
  const b = { rows: 10, cols: 6 };
  const s = addRange(extend(select({ row: 1, col: 0 }), { row: 3, col: 0 }), { row: 2, col: 4 });
  assert.equal(isSingle(s), false);
  assert.deepEqual(spansOf(s, b), [{ top: 1, rows: 3 }]);
});
test("isSingle means one block: a dragged block is single, Ctrl+click makes it not", () => {
  const a = { row: 1, col: 1 };
  assert.equal(isSingle(extend(select(a), { row: 3, col: 2 })), true);
  assert.equal(isSingle(selectRows(1, 3)), true);
  assert.equal(isSingle(selectAll()), true);
  assert.equal(isSingle(addRange(select(a), { row: 5, col: 5 })), false);
});
test("rowSpan counts distinct rows from block extents; hasRow checks one row", () => {
  const b = { rows: 50000, cols: 6 };
  assert.deepEqual(rowSpan(selectAll(), b), { count: 50000, min: 0, max: 49999 });
  const s = addRange(extend(select({ row: 1, col: 0 }), { row: 3, col: 0 }), { row: 3, col: 4 });
  assert.deepEqual(rowSpan(s, b), { count: 3, min: 1, max: 3 });
  const t = addRange(select({ row: 9, col: 0 }), { row: 2, col: 1 });
  assert.deepEqual(rowSpan(t, b), { count: 2, min: 2, max: 9 });
  assert.equal(hasRow(t, 9, b), true);
  assert.equal(hasRow(t, 5, b), false);
  assert.deepEqual(rowSpan(selectAll(), { rows: 0, cols: 6 }), { count: 0, min: 0, max: -1 });
});
test("oneBlockProblem says what is missing", () => {
  const two = addRange(select({ row: 0, col: 0 }), { row: 2, col: 2 });
  assert.equal(oneBlockProblem(null, "copy"), "Select a block first");
  assert.equal(oneBlockProblem(two, "copy"), "Copy and paste need one block");
  assert.equal(oneBlockProblem(two, "clear"), "Clearing needs one block");
  assert.equal(oneBlockProblem(select({ row: 0, col: 0 }), "clear"), null);
});

test("spansOf merges the selected rows into ascending runs", () => {
  const b = { rows: 100, cols: 6 };
  const s = addRange(addRange(extend(select({ row: 10, col: 0 }), { row: 12, col: 2 }), { row: 11, col: 4 }), { row: 40, col: 1 });
  assert.deepEqual(spansOf(s, b), [{ top: 10, rows: 3 }, { top: 40, rows: 1 }]);
  assert.deepEqual(spansOf(selectAll(), b), [{ top: 0, rows: 100 }]);
  assert.deepEqual(spansOf(selectAll(), { rows: 0, cols: 6 }), []);
});
test("spansOf covers whole-row and whole-column modes, clamps extras and merges adjacent blocks", () => {
  const b = { rows: 20, cols: 4 };
  assert.deepEqual(spansOf(selectRows(2, 5), b), [{ top: 2, rows: 4 }]);
  assert.deepEqual(spansOf({ ...selectAll(), mode: "cols", anchor: { row: 0, col: 1 }, active: { row: 0, col: 2 } }, b), [{ top: 0, rows: 20 }]);
  assert.deepEqual(spansOf(addRange(select({ row: 1, col: 0 }), { row: 19, col: 0 }), { rows: 20, cols: 4 }), [{ top: 1, rows: 1 }, { top: 19, rows: 1 }]);
  assert.deepEqual(spansOf(addRange(select({ row: 5, col: 0 }), { row: 50, col: 0 }), b), [{ top: 5, rows: 1 }]);
  assert.deepEqual(spansOf(addRange(select({ row: 5, col: 0 }), { row: 6, col: 0 }), b), [{ top: 5, rows: 2 }]);
});

test("remap keeps a cell block on the same rows after they move", () => {
  const b = { rows: 10, cols: 6 };
  const out = remap(extend(select({ row: 2, col: 1 }), { row: 4, col: 2 }), b, [{ top: 2, rows: 3 }], [7, 8, 9])!;
  assert.deepEqual(blockOf(out, b), { top: 7, left: 1, rows: 3, cols: 2 });
  assert.deepEqual(out.active, { row: 9, col: 2 });
});
test("remap drops rows that left the view and splits what is no longer adjacent", () => {
  const b = { rows: 10, cols: 6 };
  const out = remap(extend(select({ row: 0, col: 0 }), { row: 2, col: 0 }), b, [{ top: 0, rows: 3 }], [5, null, 1])!;
  assert.deepEqual(spansOf(out, b), [{ top: 1, rows: 1 }, { top: 5, rows: 1 }]);
  assert.deepEqual(out.active, { row: 1, col: 0 });
  assert.equal(isSingle(out), false);
});
test("remap returns null when every selected row left the view", () => {
  assert.equal(remap(select({ row: 3, col: 0 }), { rows: 10, cols: 6 }, [{ top: 3, rows: 1 }], [null]), null);
});
test("remap keeps whole-row selections whole rows", () => {
  const b = { rows: 10, cols: 6 };
  const out = remap(selectRows(1, 2), b, [{ top: 1, rows: 2 }], [4, 5])!;
  assert.deepEqual(blockOf(out, b), { top: 4, left: 0, rows: 2, cols: 6 });
  assert.equal(out.mode, "rows");
});
test("remap keeps only the active block past MAX_RUNS", () => {
  const b = { rows: 2000, cols: 2 };
  const positions = Array.from({ length: 1000 }, (_, i) => i * 2);
  const out = remap(selectRows(0, 999), b, [{ top: 0, rows: 1000 }], positions)!;
  assert.equal(isSingle(out), true);
  assert.deepEqual(out.active, { row: 1998, col: 0 });
});
test("rankOf finds a position inside merged spans", () => {
  assert.equal(rankOf([{ top: 2, rows: 3 }, { top: 10, rows: 2 }], 11), 4);
  assert.equal(rankOf([{ top: 2, rows: 3 }], 9), -1);
});

test("remap split runs keep their columns (cells mode)", () => {
  const b = { rows: 10, cols: 6 };
  const s = extend(select({ row: 0, col: 1 }), { row: 2, col: 3 });
  const out = remap(s, b, [{ top: 0, rows: 3 }], [5, null, 1])!;
  assert.deepEqual(out.extra, [{ top: 5, left: 1, rows: 1, cols: 3 }]);
  assert.deepEqual(blockOf(out, b), { top: 1, left: 1, rows: 1, cols: 3 });
  assert.equal(contains(out, { row: 5, col: 2 }, b), true);
  assert.equal(contains(out, { row: 1, col: 3 }, b), true);
});
test("remap split runs keep whole rows (rows mode)", () => {
  const b = { rows: 10, cols: 6 };
  const out = remap(selectRows(5, 7), b, [{ top: 5, rows: 3 }], [9, 6, 7])!;
  assert.deepEqual(out.extra, [{ top: 9, left: 0, rows: 1, cols: 6 }]);
  assert.equal(contains(out, { row: 9, col: 5 }, b), true);
  assert.equal(contains(out, { row: 6, col: 5 }, b), true);
});
test("remap main block takes its own columns when the primary's rows all leave the view", () => {
  const b = { rows: 10, cols: 6 };
  const s = addRange(extend(select({ row: 0, col: 1 }), { row: 1, col: 2 }), { row: 4, col: 4 });
  const out = remap(s, b, [{ top: 0, rows: 2 }, { top: 4, rows: 1 }], [null, null, 7])!;
  assert.deepEqual(blockOf(out, b), { top: 7, left: 4, rows: 1, cols: 1 });
  assert.deepEqual(out.active, { row: 7, col: 4 });
  assert.deepEqual(out.anchor, { row: 7, col: 4 });
});

test("remap keeps the whole block when its rows reorder among themselves", () => {
  const b = { rows: 20, cols: 4 };
  const down = remap(selectRows(10, 14), b, [{ top: 10, rows: 5 }], [12, 10, 14, 11, 13])!;
  assert.deepEqual(blockOf(down, b), { top: 10, left: 0, rows: 5, cols: 4 });
  assert.deepEqual([down.anchor.row, down.active.row], [10, 14]);
  const up = remap(selectRows(14, 10), b, [{ top: 10, rows: 5 }], [12, 10, 14, 11, 13])!;
  assert.deepEqual(blockOf(up, b), { top: 10, left: 0, rows: 5, cols: 4 });
  assert.deepEqual([up.anchor.row, up.active.row], [14, 10]);
});

test("rowSelection changes only for rows whose selection changed", () => {
  const b = { rows: 10, cols: 6 };
  const s = extend(select({ row: 2, col: 1 }), { row: 4, col: 3 });
  assert.equal(rowSelection(s, 7, b), "");
  assert.equal(rowSelection(null, 3, b), "");
  assert.equal(rowSelection(s, 3, b), rowSelection(extend(select({ row: 1, col: 1 }), { row: 4, col: 3 }), 3, b));
  assert.notEqual(rowSelection(s, 4, b), rowSelection(s, 3, b));
});
test("rowSelection agrees with contains/hasRow for every shape, extras included", () => {
  const b = { rows: 8, cols: 5 };
  const split = addRange(extend(select({ row: 1, col: 0 }), { row: 2, col: 1 }), { row: 5, col: 3 });
  for (const s of [split, selectRows(2, 4), selectAll(), extend(select({ row: 3, col: 2 }), { row: 6, col: 4 })]) {
    for (let r = 0; r < b.rows; r++) {
      const any = Array.from({ length: b.cols }, (_, c) => contains(s, { row: r, col: c }, b)).some(Boolean);
      assert.equal(rowSelection(s, r, b) !== "", any || s.active.row === r, `row ${r}`);
      assert.equal(hasRow(s, r, b), any);
    }
  }
  assert.notEqual(rowSelection(split, 5, b), rowSelection(addRange(split, { row: 5, col: 4 }), 5, b));
});
