import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { ICON_SHARED, iconBlocked, iconLine, iconMade, iconOf, iconOffered, sheetKey, sheetsOf, type IconOffer } from "../../src/components/cloneIconRules.ts";

const CELL = { file: "01.dds", fallback: null, columns: 16, rows: 16 };
const OFFER: IconOffer = { archiveId: 1, current: 6, from: { ...CELL, column: 5, row: 0 }, value: 9, cell: { ...CELL, column: 8, row: 0 }, sheet: "interface\\icon\\01.dds", blank: true, free: 40 };
const SEEN = "ab".repeat(32);

test("an icon of its own is asked only when its box is ticked, one is offered and the client's index is known", () => {
  assert.equal(iconOf(false, OFFER, SEEN), null, "not ticked");
  assert.equal(iconOf(true, null, SEEN), null, "the offer is still read");
  assert.equal(iconOf(true, { why: "The game draws no icon for this item" }, SEEN), null, "a row that gets none is not left waiting for one");
  assert.equal(iconOf(true, OFFER, null), null, "the client's index is not known");
  assert.deepEqual(iconOf(true, OFFER, SEEN), { seen: SEEN, expect: undefined, blank: undefined });
  // The copy itself names the icon its preview showed, and whether it held no picture.
  assert.deepEqual(iconOf(true, OFFER, SEEN, { value: 9, blank: true }), { seen: SEEN, expect: 9, blank: true });
  assert.deepEqual([iconOffered(null), iconOffered({ why: "no" }), iconOffered(OFFER)], [false, false, true]);
});

test("a ticked box that can no longer be met stops the copy and says how to go on", () => {
  const icon = iconOf(true, OFFER, SEEN);
  assert.equal(iconBlocked(true, OFFER, icon), null);
  assert.equal(iconBlocked(false, { why: "no" }, null), null, "not ticked: nothing is asked");
  // The row lost its icon while the box was ticked: no copy is made that shares the original's unasked.
  assert.equal(
    iconBlocked(true, { why: "The game draws no icon for this item, so there is none to copy" }, null),
    `The copy cannot get an icon of its own: The game draws no icon for this item, so there is none to copy. Untick "Its own icon" to make it with the original's.`,
  );
  // The client's index is not known, or the offer is not read: it waits.
  assert.equal(iconBlocked(true, OFFER, null), "The copy's own icon is still being read.");
  assert.equal(iconBlocked(true, null, null), "The copy's own icon is still being read.");
});

test("the two icons' sheets are read from the offer's client, each sheet once", () => {
  assert.equal(sheetKey(OFFER.from), "01.dds|");
  assert.deepEqual(sheetsOf([OFFER.from, OFFER.cell]), [{ key: "01.dds|", file: "01.dds", fallback: null }]);
  const other = { ...OFFER.cell, file: "30.dds", fallback: "icon_rapis.dds" };
  assert.deepEqual(sheetsOf([OFFER.from, other]).map((s) => s.key), ["01.dds|", "30.dds|icon_rapis.dds"]);
  const box = readFileSync("src/components/CloneIcon.tsx", "utf8");
  assert.ok(box.includes("const archiveId = offer?.archiveId;") && box.includes('invoke<ArrayBuffer>("legacy_icon_atlas", { archiveId, file, fallback })'), "not the sheets of whichever table editor is shown");
  assert.ok(box.includes("}, [archiveId, wanted, stamp]);"), "read again when the sheets or the client's files are others, not with every offer");
});

test("the form says which icon the copy would get and what it holds now", () => {
  assert.equal(iconLine(OFFER), "The original draws icon 6 of 01.dds. 40 icons of that sheet are drawn by no item: the copy would get icon 9, which holds no picture now.");
  assert.equal(
    iconLine({ ...OFFER, blank: false, free: 1 }),
    "The original draws icon 6 of 01.dds. 1 icon of that sheet is drawn by no item: the copy would get icon 9, whose picture no item draws: it would be written over.",
  );
  assert.match(ICON_SHARED, /^Unticked, the copy draws the original's icon/);
});

test("the message says which icon the copy got and where its picture waits", () => {
  const made = iconMade({ value: 9, blank: true, sheet: "interface\\icon\\01.dds", lines: [] });
  assert.match(made, /^ Its icon is icon 9 of 01\.dds, a copy of the original's picture/);
  assert.match(made, /waits in the client's change list/);
});

test("the form sends the icon with the look, and waits for what the table says of it", () => {
  const form = readFileSync("src/components/QuickClone.tsx", "utf8");
  assert.ok(form.includes("seenAt(view), skin, icon).then("), "the preview is asked with the icon");
  assert.ok(form.includes("seenOf(archiveId), preview.icon);"), "the copy names the icon its preview showed");
  assert.ok(form.includes("(!!icon && !preview.icon) || !!iconStops"), "Create waits for the icon's plan, and for a box that cannot be met to be unticked");
  assert.ok(form.includes("planned.linked, own, ownedIcon);"), "the copy is made with the icon");
  assert.ok(form.includes("view.tableRevision, listSha, iconFiles, again]);"), "the offer is read again when the table or the client's icon files change, and after a refused copy");
  assert.ok(form.includes("skin, icon, iconFiles, again, lookWaits"), "and so is what the copy would be");
  assert.ok(form.includes("if (ownIcon || wanted) setAgain((n) => n + 1);"), "a refused copy reads the icon and the files again");
  assert.ok(form.includes("picked.length || own || ownedIcon"), "one Undo is said to take all of it");
});
