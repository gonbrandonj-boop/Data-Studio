// What becomes of each field of a record in a change of format (faredWords.ts), and that both reviews show it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { FATES, faredLoses, faredRows, faredSummary, fateHint, fateWord, type FieldFared } from "../../src/features/table/faredWords.ts";

const f = (what: string, fate: FieldFared["fate"], changed = 0, rows = 9212, unit = "item"): FieldFared => ({ what, fate, unit, rows, changed });

test("the summary counts the fields of each fate, the worst first, and leaves out a fate no field has", () => {
  const fields = [f("record5c", "dropped", 3), f("maxlevel (byte 92)", "dropped"), f("attack_range", "cut", 1), f("model", "copied"), f("slots", "moved"), f("quality", "moved")];
  assert.equal(faredSummary(fields), "2 no place, 1 cut short, 2 moved, 1 copied");
  assert.equal(faredSummary([f("cast_time", "filled"), f("model", "mapped")]), "1 filled in, 1 by column");
  assert.equal(faredSummary([]), "");
  assert.deepEqual(FATES, ["dropped", "cut", "filled", "mapped", "moved", "copied"], "the order the backend sorts by (episode_fields.rs `Fate`)");
});

test("a field's rows: how many lose their value where it has no place or is cut short, else all of them", () => {
  assert.equal(faredRows(f("record5c", "dropped", 1204)), "1,204 items of 9,212 lose the value");
  assert.equal(faredRows(f("attack_range", "cut", 1)), "1 item of 9,212 loses the value");
  assert.equal(faredRows(f("maxlevel (byte 92)", "dropped", 0)), "No item has a value there");
  assert.equal(faredRows(f("model", "moved")), "All 9,212 items");
  assert.equal(faredRows(f("heal1", "copied", 0, 1, "skill level")), "All 1 skill level");
  assert.ok(faredLoses(f("a", "dropped", 2)) && faredLoses(f("a", "cut", 1)));
  assert.ok(!faredLoses(f("a", "dropped", 0)) && !faredLoses(f("a", "filled", 0)) && !faredLoses(f("a", "moved", 0)));
});

test("every fate has its word and what it means", () => {
  for (const fate of FATES) assert.ok(fateWord(fate).length > 0 && fateHint(fate).length > 20, fate);
  assert.equal(new Set(FATES.map(fateWord)).size, FATES.length);
});

test("both reviews of a change of format show the account, under their own lists", () => {
  const read = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), "utf8");
  const menu = read("components/FormatControl.tsx");
  assert.ok(menu.includes("<FieldsFared fields={asking.dry.fields ?? []} />"), "the Format menu's question");
  assert.ok(menu.indexOf("Not kept") < menu.indexOf("<FieldsFared"), "after what is not kept");
  const copy = read("features/table/SaveCopyDialog.tsx");
  assert.ok(copy.includes("{found && !found.same && <FieldsFared fields={found.fields ?? []} />}"), "Save a copy, unless only the envelope changes");
  const block = read("features/table/FieldsFared.tsx");
  assert.ok(block.includes("if (fields.length === 0) return null;"), "a table with no such account shows nothing");
  assert.ok(block.includes("<details") && block.includes("faredSummary(fields)"), "closed, with the counts in its one line");
});
