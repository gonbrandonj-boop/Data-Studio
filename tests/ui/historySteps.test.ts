import { test } from "node:test";
import assert from "node:assert/strict";
import { historyOf, walkNext, walkTo, type Walk } from "../../src/features/servermap/historySteps.ts";
import { recorded, stepped, withGesture, withoutGesture, type Log } from "../../src/features/servermap/tools/gestureLog.ts";
import { opWords, redoStep, undoStep, type MapDraft, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";

const op = (row: number): MapOp => ({ op: "removeRow", list: "npcs", row });
const draft = (ops: MapOp[], joined?: number[]): MapDraft => ({ base: "read", seen: null, ops, list: null, ...(joined ? { joined } : {}) });
const words = (h: ReturnType<typeof historyOf>) => h.steps.map((s) => `${s.undone ? "(undone) " : ""}${s.words}`);

test("the client's edits are listed as gestures, the newest first, each where a click on it leads", () => {
  const h = historyOf({ draft: draft([op(1), op(2), op(3), op(4)], [2]) });
  assert.deepEqual(words(h), [opWords(op(4)), `${opWords(op(2))}, and 1 more with it`, opWords(op(1))]);
  assert.deepEqual(h.steps.map((s) => s.at), [3, 2, 1]);
  assert.equal(h.done, 3);
  assert.deepEqual(historyOf({ draft: null }), { steps: [], done: 0, savedAt: [], notes: ["The server map's own steps are not listed: this page is not told of them."] });
});

test("the list is cut where Undo cuts, and what Undo took back is listed in Redo's order", () => {
  let d = draft([op(1), op(2), op(3), op(4)], [2]);
  for (let left = 3; left > 0; left--) {
    assert.equal(historyOf({ draft: d }).done, left);
    d = undoStep(d);
  }
  const h = historyOf({ draft: d });
  assert.equal(h.done, 0);
  assert.deepEqual(words(h), [`(undone) ${opWords(op(4))}`, `(undone) ${opWords(op(2))}, and 1 more with it`, `(undone) ${opWords(op(1))}`]);
  assert.deepEqual(h.steps.map((s) => s.at), [3, 2, 1], "the last one listed is the first Redo makes again");
  const one = historyOf({ draft: redoStep(d) });
  assert.deepEqual(words(one), [`(undone) ${opWords(op(4))}`, `(undone) ${opWords(op(2))}, and 1 more with it`, opWords(op(1))]);
  assert.equal(one.done, 1);
});

test("a gesture of both halves has its own words, and is the next Redo only as the page's Redo takes it", () => {
  const log: Log = { done: [], undone: [] }, g = { revision: 5, from: 1, ops: [op(3), op(2)], about: "2 things deleted" };
  const after = withGesture(draft([op(9)]), g);
  recorded(log, g);
  const h = historyOf({ draft: after, log, revision: 5 });
  assert.deepEqual(words(h), ["2 things deleted", opWords(op(9))]);
  assert.deepEqual(h.steps.map((s) => s.both), [true, false]);
  assert.equal(h.notes.length, 1, "in step: nothing more to say");
  // The table edited since: the step keeps its words, and the list says what Undo takes.
  assert.match(historyOf({ draft: after, log, revision: 6 }).notes.at(-1)!, /Undo takes back its client half only/);
  // What a row held, filled in by a later reading, does not unname it (gestureLog.ts:31).
  const read = { ...after, ops: after.ops.map((o) => ({ ...o, held: "sha" })) };
  assert.equal(historyOf({ draft: read, log, revision: 5 }).steps[0]!.words, "2 things deleted");
  // Another edit where the gesture was is not it.
  assert.equal(historyOf({ draft: draft([op(9), op(7)]), log, revision: 5 }).steps[0]!.both, false);

  // Undone with one client step left to Redo: it comes back first, the client's step after it.
  const kept = undoStep(draft([op(9), op(8)])), l2: Log = { done: [], undone: [] }, g2 = { ...g, from: 1 };
  recorded(l2, g2);
  stepped(l2, "Undo", g2, 4, 1);
  const undone = historyOf({ draft: kept, log: l2, revision: 4 });
  assert.deepEqual(words(undone), [`(undone) ${opWords(op(8))}`, "(undone) 2 things deleted", opWords(op(9))]);
  assert.deepEqual(undone.steps.map((s) => s.at), [3, 2, 1]);
  // At another revision Redo makes the client's step only, and the gesture cannot follow it: it is not listed.
  assert.deepEqual(words(historyOf({ draft: kept, log: l2, revision: 9 })), [`(undone) ${opWords(op(8))}`, opWords(op(9))]);
  assert.deepEqual(withoutGesture(after, g), draft([op(9)]), "the fixtures are the log's own");
});

test("the server map's steps are said, not listed", () => {
  const none = historyOf({ draft: null, server: { canUndo: false, canRedo: false } });
  assert.deepEqual(none.notes, ["The server map has no steps of its own to undo or redo."]);
  const some = historyOf({ draft: null, server: { canUndo: true, canRedo: true, unsaved: 1200, undoGroup: { name: "NPC 4 renumbered" }, redoGroup: null } });
  assert.deepEqual(some.steps, []);
  assert.deepEqual(some.notes, [
    "The server map has steps to undo (1,200 since its last save). They have no names here, so they are not listed. The next is “NPC 4 renumbered”.",
    "The server map has steps to redo, not listed either.",
  ]);
});

test("a walk asks for one step at a time, one way, and stops at the first that changes nothing", () => {
  assert.equal(walkTo(2, 2), null);
  const back = walkTo(1, 4)!;
  assert.deepEqual(back, { goal: 1, verb: "Undo", from: null });
  // Driven as the panel drives it: each answer to "step" is one Undo that takes `takes` steps back.
  const run = (w: Walk, done: number, takes: number[]) => {
    for (let asked = 0; ; asked++) {
      const move = walkNext(w, done);
      if (move !== "step") return { move, done, asked };
      w = { ...w, from: done };
      done += (w.verb === "Undo" ? -1 : 1) * (takes[asked] ?? 0);
      assert.ok(asked < 100, "it ends");
    }
  };
  assert.deepEqual(run(back, 4, [1, 1, 1, 1]), { move: "there", done: 1, asked: 3 });
  assert.deepEqual(run(back, 4, [1, 0, 1]), { move: "stuck", done: 3, asked: 2 }, "a refused step: no other is asked");
  assert.deepEqual(run(back, 4, [1, 5]), { move: "there", done: -2, asked: 2 }, "past its goal it does not turn round");
  assert.deepEqual(run(back, 4, [-1]), { move: "stuck", done: 5, asked: 1 }, "the wrong way is no step");
  assert.deepEqual(run(walkTo(3, 1)!, 1, [1, 1, 1]), { move: "there", done: 3, asked: 2 });
  assert.deepEqual(run(walkTo(3, 1)!, 1, []), { move: "stuck", done: 1, asked: 1 });
});
