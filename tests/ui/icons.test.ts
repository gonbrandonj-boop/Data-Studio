import { test } from "node:test";
import assert from "node:assert/strict";
import { iconSize, iconStyle } from "../../src/features/table/icons.ts";

test("iconStyle scales the atlas so one cell fills the box", () => {
  const cell = { file: "01.dds", fallback: null, columns: 4, rows: 16, column: 2, row: 1 };
  assert.deepEqual(iconStyle(cell, 32), { backgroundSize: "128px 512px", backgroundPosition: "-64px -32px" });
  assert.deepEqual(iconStyle({ ...cell, columns: 1, rows: 1, column: 0, row: 0 }, 20), { backgroundSize: "20px 20px", backgroundPosition: "0px 0px" });
});
test("iconSize fits the row", () => {
  assert.equal(iconSize(28), 20);
  assert.equal(iconSize(40), 32);
  assert.equal(iconSize(48), 32);
});
