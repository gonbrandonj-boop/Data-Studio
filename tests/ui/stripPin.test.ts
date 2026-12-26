// "Pin stats" and "Show saved" beside the game preview (Direction D v31's strip): which lines of two tooltips differ,
// the pin's words and key, and that both only read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { diffSaid, isPinKey, lineKind, pinnedHere, pinWord, tipDiff, typesInto, type Pinned } from "../../src/features/record/stripRules.ts";
import type { Tooltip } from "../../src/features/record/tooltip.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const tip = (name: string, lines: string[], description = "", slots = 0): Tooltip => ({ name, color: "#ffffff", lines: lines.map((text) => ({ text, color: "#ffffff" })), description, slots });

test("a line differs when the other tooltip has no line of the same words; the count is of kinds of line", () => {
  const a = tip("Sword", ["attack-power 23 - 26", "attacking-speed normal", "level 5", "endurance : 1200/1200"]);
  const b = tip("Axe", ["attack-power 99 - 102", "attacking-speed normal", "STR +7", "level 5"]);
  const d = tipDiff(a, b, false);
  assert.deepEqual(d.a.lines, [true, false, false, true]);
  assert.deepEqual(d.b.lines, [true, false, true, false]);
  assert.equal(d.count, 3, "attack-power once, though both sides have it; STR; endurance");
  assert.equal(d.a.name, false, "two items always differ by name: no finding");
  assert.equal(tipDiff(a, b, true).a.name, true, "the same row then and now: a new name is a finding");
  assert.equal(tipDiff(a, b, true).count, 4);
  assert.equal(tipDiff(a, a, true).count, 0);
  assert.equal(lineKind("Purchasing price : 3,700"), "Purchasing price : #");
});

test("the same line twice on one side and once on the other marks one of the two", () => {
  const d = tipDiff(tip("A", ["STR +5", "STR +5"]), tip("B", ["STR +5"]), false);
  assert.deepEqual([d.a.lines, d.b.lines, d.count], [[false, true], [false], 1]);
});

test("the description and the slots count as one each", () => {
  const d = tipDiff(tip("A", [], "old words", 2), tip("A", [], "new words", 3), true);
  assert.deepEqual([d.a.description, d.a.slots, d.a.name, d.count], [true, true, false, 2]);
  assert.equal(diffSaid(0), "No line differs");
  assert.equal(diffSaid(1), "1 line differs");
  assert.equal(diffSaid(4), "4 lines differ");
});

test("the pin is of a row by its list, its place and its name; its word says what a press does", () => {
  const pin: Pinned = { tableId: 2, list: '["items"]', index: 10, name: "Bastard Sword", tip: tip("Bastard Sword", []) };
  assert.equal(pinnedHere(pin, '["items"]', 10, "Bastard Sword"), true);
  assert.equal(pinnedHere(pin, '["items"]', 11, "Bastard Sword"), false);
  assert.equal(pinnedHere(pin, '["items"]', 10, "Another row moved here"), false, "a row put in above it: the place alone is not the row");
  assert.equal(pinnedHere(null, '["items"]', 10, "Bastard Sword"), false);
  assert.deepEqual([pinWord(null, false), pinWord(pin, true), pinWord(pin, false)], ["Pin stats", "Unpin", "Repin"]);
});

test("Alt+R alone is the pin's key, and never where a key types or chooses", () => {
  const key = (o: object) => ({ key: "r", code: "KeyR", altKey: true, ctrlKey: false, shiftKey: false, metaKey: false, isComposing: false, repeat: false, ...o });
  assert.equal(isPinKey(key({})), true);
  assert.equal(isPinKey(key({ key: "к" })), true, "by the key's place on another layout");
  for (const off of [{ altKey: false }, { ctrlKey: true }, { shiftKey: true }, { metaKey: true }, { isComposing: true }, { repeat: true }, { key: "t", code: "KeyT" }]) assert.equal(isPinKey(key(off)), false, JSON.stringify(off));
  assert.deepEqual(["INPUT", "textarea", "SELECT", "BUTTON", "CANVAS"].map((t) => typesInto(t, false)), [true, true, true, false, false]);
  assert.equal(typesInto("DIV", true), true);
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /typesInto\(on\.tagName, on\.isContentEditable\)\) \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;/);
  assert.match(strip, /if \(s\.tabs\.find\(\(t\) => t\.key === s\.activeTab\)\?\.tableId !== info\.tableId\) return;/, "only the table whose tab is in front");
});

test("the strip offers Show saved only while the table holds unsaved work, for the row it was asked on; both ways only read", () => {
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /const saved = previewing && info\.state\.dirty && savedFor === rowAt;/);
  assert.match(strip, /\{previewing && info\.state\.dirty && \(\s*<button type="button" data-strip-saved/);
  assert.match(strip, /pinned=\{here \? null : pin\}/, "the pinned row itself is drawn alone");
  const preview = read("src/features/record/GamePreview.tsx");
  assert.match(preview, /api\.tableSavedRow\(tableId, list, index, PREVIEW_LISTS\[typeName\] \?\? \[\], PREVIEW_BYTES\)/);
  assert.match(preview, /if \(!p\.saved \|\| typeName === null\) return void setWas\(null\);/, "asked for only while it is shown");
  assert.match(preview, /const wasMine = was\?\.at === at \? was : null;/, "the saved values of another row are never drawn for this one");
  // Read against each other, the two tooltips can show what differs alone; and the preview opens in a window of its own.
  assert.match(preview, /data-preview-only aria-pressed=\{only\}/);
  assert.match(read("src/features/record/GameTooltip.tsx"), /\(cut && !marks\.lines\[i\] \? null :/);
  assert.match(strip, /createPortal\(\s*<Modal title=\{`Game preview · \$\{name \|\| "\(no name\)"\}`\}[\s\S]*?<GamePreview info=\{info\} list=\{p\.list\} index=\{p\.row\.index\} step=\{p\.row\.step\} revision=\{p\.revision\} saved=\{saved\} pinned=\{here \? null : pin\} big \/>/);
  const store = read("src/features/record/pinStore.ts");
  assert.doesNotMatch(store + preview + strip, /localStorage\.setItem\([^)]*pin|api\.(tableSet|tableRevert|tableUndo|tableStage)/i, "a pin is kept for the run and nothing is written");
  assert.match(read("src-tauri/src/commands/tables.rs"), /doc\.session\.for_changes\(\)\)\)\?;\s*Ok\(copy\.saved_views\(/, "the saved row is worked out on a copy");
  assert.match(read("src/features/commands.ts"), /"record\.pin": \(\) => \{[\s\S]*?askPin\(tableId\)/);
});
