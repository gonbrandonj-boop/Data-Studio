// An icon sheet's cells on the texture page (v31 TEX-007): the cut is the client's own rule told by the engine, a
// cell is counted from zero and placed from one, and a saved cell is that level's exact part and nothing else.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { baseRect, cellAt, cellFile, cellPlace, cellShare, gridOf, levelRect, noCellWhy } from "../../src/features/texture/atlasRules.ts";

const base = { width: 512, height: 512 };

test("a sheet's cells follow from the count across and its own size", () => {
  assert.deepEqual(gridOf(4, base), { columns: 4, rows: 4, edge: 128 });
  assert.deepEqual(gridOf(16, base), { columns: 16, rows: 16, edge: 32 });
  // Episode 4's sheets are 128 x 256: eight rows of whole icons, four across (table/icons.ts sheetRows).
  assert.deepEqual(gridOf(4, { width: 128, height: 256 }), { columns: 4, rows: 8, edge: 32 });
  // No sheet: no count from the engine, or a size that is not whole square icons.
  assert.equal(gridOf(null, base), null);
  assert.equal(gridOf(undefined, base), null);
  assert.equal(gridOf(1, base), null);
  assert.equal(gridOf(16, { width: 500, height: 512 }), null);
  assert.equal(gridOf(4, { width: 512, height: 300 }), null);
});

test("a cell is counted from zero along the rows and placed from one", () => {
  const grid = gridOf(4, base)!;
  // v31's sample: 4 x 4 cells of 128 pixels; the first cell of the second row is cell 4, "Row 2 · Column 1".
  const cell = cellAt(grid, base, base, 100, 200)!;
  assert.deepEqual(cell, { index: 4, column: 0, row: 1 });
  assert.equal(cellPlace(cell), "Row 2 · Column 1");
  assert.deepEqual(cellAt(grid, base, base, 0, 0), { index: 0, column: 0, row: 0 });
  assert.deepEqual(cellAt(grid, base, base, 511, 511), { index: 15, column: 3, row: 3 });
  assert.deepEqual(cellAt(grid, base, base, 128, 127), { index: 1, column: 1, row: 0 }, "a cell starts at its own first pixel");
  // A pixel of a lower level is in the cell its own place of the base is in.
  const mip2 = { width: 128, height: 128 };
  assert.deepEqual(cellAt(grid, base, mip2, 25, 50), cell);
  assert.deepEqual(cellAt(grid, base, { width: 1, height: 1 }, 0, 0), { index: 10, column: 2, row: 2 }, "the one pixel of the last level stands at the middle");
});

test("a cell's rectangle is exact in the base and in every level that holds whole cells", () => {
  const grid = gridOf(4, base)!;
  const cell = { index: 6, column: 2, row: 1 };
  assert.deepEqual(baseRect(grid, cell), [256, 128, 128, 128]);
  assert.deepEqual(levelRect(grid, base, cell), [256, 128, 128, 128]);
  // v31: mip 4 of the 512 sample is 32 x 32, a cell there 8 x 8.
  assert.deepEqual(levelRect(grid, { width: 32, height: 32 }, cell), [16, 8, 8, 8]);
  assert.deepEqual(levelRect(grid, { width: 4, height: 4 }, cell), [2, 1, 1, 1]);
  // Smaller than a pixel: no cell is made up from a shared pixel.
  assert.equal(levelRect(grid, { width: 2, height: 2 }, cell), null);
  assert.equal(levelRect(grid, { width: 1, height: 1 }, cell), null);
  // A sheet whose side is not a power of two times its level's: a level rounded down holds no whole cells, even
  // where its size divides by the count across (132 wide, 4 across: level 3 is 16 wide, a true cell 4.125).
  const odd = gridOf(4, { width: 132, height: 132 })!;
  assert.deepEqual(levelRect(odd, { width: 132, height: 132 }, cell), [66, 33, 33, 33]);
  assert.equal(levelRect(odd, { width: 16, height: 16 }, cell), null);
  assert.equal(noCellWhy(grid, { width: 32, height: 32 }), null);
  assert.match(noCellWhy(grid, { width: 2, height: 2 })!, /2 × 2 holds no whole cells/);
  // A level that is not the sheet cut smaller (a chain made for another size) holds none either.
  assert.equal(levelRect(grid, { width: 32, height: 16 }, cell), null);
  assert.deepEqual(cellShare(grid, cell), { x: 0.5, y: 0.25, w: 0.25, h: 0.25 });
});

test("a saved cell's file is named by its sheet, its index and its level", () => {
  const cell = { index: 4, column: 0, row: 1 };
  assert.equal(cellFile("interface\\icon\\icon_01.dds", cell, 0), "icon_01-cell4.png");
  assert.equal(cellFile("interface\\icon\\icon_01.dds", cell, 4), "icon_01-cell4-mip4.png");
  assert.equal(cellFile("interface/icon/my sheet.dds", cell, 1), "my_sheet-cell4-mip1.png");
});

test("the page takes the cut from the engine and saves a cell as a part of the level, writing nothing else", () => {
  const editor = readFileSync(new URL("../../src/features/TextureEditor.tsx", import.meta.url), "utf8");
  const part = readFileSync(new URL("../../src/features/texture/AtlasCell.tsx", import.meta.url), "utf8");
  const api = readFileSync(new URL("../../src/lib/api.ts", import.meta.url), "utf8");
  const engine = readFileSync(new URL("../../src-tauri/src/commands/texture_part.rs", import.meta.url), "utf8");
  // The count across is the engine's word; the page never guesses a sheet from a picture or a name.
  assert.match(editor, /gridOf\(info\.atlasColumns, \{ width: baseW, height: baseH \}\)/);
  assert.doesNotMatch(editor, /interface\\\\icon/i);
  // Cells are read while the current picture stands alone, and the section is drawn only then.
  assert.match(editor, /const cell = grid && mode === "current" && read \? cellAt\(/);
  assert.match(editor, /\{grid && mode === "current" && \(\s*<AtlasCell /);
  // The save: the level shown, the cell's own part of it, through the export that writes one file.
  assert.match(editor, /api\.textureExport\(info\.textureId, false, n, file, part, planesOf\(ch\)\)/);
  assert.match(api, /invoke<number>\("texture_export", \{ textureId, replacement, level, part, shown, file \}\)/);
  assert.match(part, /aria-disabled=\{why \? true : undefined\}/, "a save that cannot run keeps the keyboard and says why");
  assert.match(part, /aria-disabled:opacity-\[\.43\]/, "and looks off");
  assert.match(part, /onClick=\{\(\) => !why && onSave\(cell\)\}/);
  // Only a pinned pixel's cell is saved: a cell under the pointer is gone before the pointer reaches the button.
  assert.match(part, /\{pinned && \(\s*<Button/);
  assert.match(editor, /<AtlasCell grid=\{grid\} cell=\{cell\} pinned=\{pin !== null\}/);
  // Nothing is read off the picture while another level is being fetched: its places are the level before's.
  assert.match(editor, /if \(!box \|\| loading\) return null;/);
  assert.match(editor, /if \(pin\) return onPin\(null\);\s+\/\/[^\n]+\n\s+if \(loading\) return;/, "nor is a pin set by the key from the level before");
  // A file window that cannot open is said: it is asked inside the try of both saves.
  assert.equal(editor.match(/try \{\s+(?:\/\/[^\n]+\n\s+)?const file = await api\.saveFile\(/g)?.length, 2);
  // The outline is the view's: drawn on the canvas beside the grid, only with one picture shown.
  assert.match(editor, /const mr = mark && sides\.length === 1 \? rectOf\(sides\[0\]!, 0\) : null;/);
  // The engine: a file opened from disk is never a sheet by its name, and a part past the level is refused.
  assert.match(engine, /if doc\.file\.is_some\(\) \{\s*return None;/);
  assert.match(engine, /is not inside the level of/);
});
