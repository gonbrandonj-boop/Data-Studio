import { test } from "node:test";
import assert from "node:assert/strict";
import { answered, done, typed, unsent, type Draft, type Save } from "../../src/features/servermap/draft.ts";

const ok: Save = async () => null, other: Save = async () => null;
/** The cell says 5, and nothing is on its way. */
const still = { cell: "5", fresh: true, sent: null };
const keys = (...texts: string[]) => texts.reduce<Draft | null>((d, text) => typed(d, text, null, "5", ok), null)!;

test("a typed text goes to the row its first key was typed for, whatever the field shows by now", () => {
  const first = typed(null, "7", null, "5", ok), later = typed(first, "78", "too large", "40", other);
  assert.equal(later.save, ok);
  assert.deepEqual([later.text, later.problem, later.base], ["78", "too large", "5"]);
  // Refused, and typed on: still that row.
  assert.equal(typed(answered(later, "78", { why: "no", kept: false }, true), "7", null, "40", other).save, ok);
  // It is in the table: the next key begins a new text.
  const next = typed(answered(first, "7", null, true), "8", null, "5", other);
  assert.deepEqual([next.save, next.base, next.saved], [other, "7", undefined]);
});

test("rows moved: the text is in a message, and the field shows what the row has now", () => {
  assert.equal(answered(keys("7"), "7", { why: "rows moved", kept: true }, true), null);
  assert.deepEqual(answered(keys("7"), "7", { why: "too large", kept: false }, true), { ...keys("7"), problem: "too large" });
});

test("a field that goes away tells its text, unless it is saved, on its way or what the row says anyway", () => {
  assert.equal(unsent(null, still), null);
  assert.equal(unsent(keys("7"), still), "7");
  assert.equal(unsent(typed(null, "x", "is not a number", "5", ok), still), "x");
  assert.equal(unsent(keys("7"), { ...still, sent: "7" }), null);
  assert.equal(unsent(answered(keys("7"), "7", null, true), still), null);
  assert.equal(unsent(keys("57", "5"), still), null); // typed and taken back
});

test("text typed while an older one is being saved is never taken for that one", () => {
  const newer = keys("7", "78");
  assert.equal(unsent(newer, { ...still, sent: "7" }), "78");
  // Back to what the cell still shows: the older text is about to change it.
  assert.equal(unsent(keys("7", "5"), { ...still, sent: "7" }), "5");
  for (const last of [true, false]) {
    const after = answered(keys("7", "5"), "7", null, last)!;
    assert.equal(after.saved, undefined);
    assert.equal(unsent(after, still), "5"); // the cell is not read again yet
  }
  // Refused: the newer text stays as it is.
  assert.deepEqual(answered(newer, "7", { why: "no", kept: true }, true), newer);
  // 7, 78 and 7 again were sent: the first answer is not the last one's.
  assert.equal(answered(keys("7", "78", "7"), "7", null, false)!.saved, undefined);
});

test("a text that is what another row says is not taken for saved", () => {
  // Typed for a row that said 5; the rows moved, and the one shown now says 7.
  assert.equal(unsent(keys("7"), { ...still, cell: "7" }), "7");
  // Typed back to 5 while a change runs, which may change the cell.
  assert.equal(unsent(keys("57", "5"), { ...still, fresh: false }), "5");
});

test("Enter leaves the field once its text is saved, but not while newer text is in it", () => {
  // 7 and Enter during an undo, and typed on to 470 while it waits: the answer to the 7 comes in between.
  for (const now of [keys("7", "47"), keys("7", "47", "470"), typed(keys("7"), "4x", "is not a number", "5", ok)])
    for (const last of [true, false]) assert.equal(done(answered(now, "7", null, last)), false);
  assert.equal(done(answered(keys("7"), "7", null, true)), true);
  assert.equal(done(null), true); // the row was read again already
  // The 7 is saved, and the next text began before the field was left.
  assert.equal(done(typed(answered(keys("7"), "7", null, true), "47", null, "5", ok)), false);
});

test("a map of the world: text typed while the first is on its way is sent after it, and a refusal keeps it with the world's reason", () => {
  // 7 is on its way to the world; 78 is typed meanwhile.
  const both = keys("7", "78");
  assert.equal(unsent(both, { ...still, sent: "7" }), "78");
  const after7 = answered(both, "7", null, false)!;
  assert.equal(unsent(after7, still), "78"); // sent next
  assert.equal(answered(after7, "78", null, true)!.saved, true);
  const why = "Map 2 is at revision 5, but the command was made on revision 4.";
  assert.deepEqual(answered(after7, "78", { why, kept: false }, true), { ...after7, problem: why });
});
