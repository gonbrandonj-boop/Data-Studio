import { test } from "node:test";
import assert from "node:assert/strict";
import { exportName, iconSize, iconStyle, inSheet, sheetRows, usersOf } from "../../src/features/table/icons.ts";
import { readFileSync } from "node:fs";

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

test("the picker says who else shows an icon before its picture is replaced", () => {
  assert.equal(usersOf({ users: [], moreUsers: 0 }), "No other row shows it.");
  assert.equal(usersOf({ users: ["Noble Long Sword"], moreUsers: 0 }), "Also shown by Noble Long Sword: a new picture is theirs too.");
  assert.equal(usersOf({ users: ["A", "B", "C"], moreUsers: 14 }), "Also shown by A, B, C and 14 more: a new picture is theirs too.");
});

test("an icon saved as a PNG is offered a name of its sheet and its value", () => {
  assert.equal(exportName("11.dds", 37), "icon-11-37.png");
  assert.equal(exportName("icon_somo.DDS", 0), "icon-icon_somo-0.png");
  assert.equal(exportName("a b?.tga", 5), "icon-a_b_-5.png", "nothing a file name cannot hold");
});

test("the picker's two buttons act on the icon the keys are on, and only for a table of a client", () => {
  const picker = readFileSync(new URL("../../src/features/table/IconPicker.tsx", import.meta.url), "utf8");
  assert.ok(picker.includes("const chosen = choices[at];"));
  assert.ok(picker.includes("editApi.iconReplace(from, chosen.cell, file, seen)"), "the sheet's cell, the picture and the index the view shows");
  assert.ok(picker.includes("keepChanges(did.client);"), "the change list shows the sheet's Replace");
  assert.ok(picker.includes("editApi.iconExport(from, chosen.cell, file)"));
  assert.equal(picker.split("disabled={from === null || busy}").length - 1, 2, "both are off without a client, and while one runs");
});

test("an icon is as high as it is wide: a sheet's rows are counted from the sheet, not named", () => {
  const cell = { file: "01.dds", fallback: null, columns: 4, rows: 16, column: 1, row: 2 };
  assert.equal(sheetRows(cell, [128, 512]), 16);
  assert.equal(sheetRows(cell, [128, 256]), 8, "Episode 4's numbered sheets: 8 rows of whole icons");
  assert.equal(sheetRows(cell, [128, 128]), 4);
  assert.equal(sheetRows({ columns: 16, rows: 16 }, [512, 512]), 16);
  assert.equal(sheetRows({ columns: 8, rows: 16 }, [256, 512]), 16);
  assert.equal(sheetRows(cell), 16, "before the sheet is read: the rows named");
  assert.equal(sheetRows(cell, [130, 512]), 16, "a sheet that is not whole icons across");
  assert.equal(sheetRows(cell, [128, 100]), 16, "nor down");
  assert.equal(sheetRows({ columns: 0, rows: 16 }, [128, 512]), 16);
  assert.deepEqual(iconStyle(cell, 32, [128, 256]), { backgroundSize: "128px 256px", backgroundPosition: "-32px -64px" });
  assert.deepEqual(iconStyle(cell, 32), { backgroundSize: "128px 512px", backgroundPosition: "-32px -64px" });
});

test("an icon past its sheet's last one is not drawn from the sheet's top again", () => {
  const cell = (column: number, row: number) => ({ file: "01.dds", fallback: null, columns: 4, rows: 16, column, row });
  assert.equal(inSheet(cell(3, 7), [128, 256]), true);
  assert.equal(inSheet(cell(0, 8), [128, 256]), false, "Episode 4's sheet ends after 32 icons");
  assert.equal(inSheet(cell(0, 15), [128, 512]), true);
  assert.equal(inSheet(cell(0, 16), [128, 512]), false);
  assert.equal(inSheet(cell(0, 8)), true, "not known before the sheet is read");
  assert.equal(inSheet(cell(4, 0), [128, 512]), false);
  const sprite = readFileSync(new URL("../../src/features/table/IconSprite.tsx", import.meta.url), "utf8");
  assert.ok(sprite.includes("!inSheet(p.cell, a.size)") && sprite.includes('backgroundRepeat: "no-repeat"'));
});
