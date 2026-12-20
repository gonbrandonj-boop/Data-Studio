import { test } from "node:test";
import assert from "node:assert/strict";
import { next, recorded, stepped, withGesture, withoutGesture, type Log } from "../../src/features/servermap/tools/gestureLog.ts";
import { keyOf, serverPick } from "../../src/features/servermap/tools/picked.ts";
import type { MapDraft, MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { ServerMapView } from "../../src/lib/api.ts";

const op = (row: number): MapOp => ({ op: "removeRow", list: "npcs", row });
const draft = (ops: MapOp[], joined?: number[]): MapDraft => ({ base: "read", seen: null, ops, list: null, ...(joined ? { joined } : {}) });

test("one undo takes both halves of the last gesture, and one redo makes them again", () => {
  const log: Log = { done: [], undone: [] }, before = draft([op(9)]);
  const g = { revision: 5, from: 1, ops: [op(3), op(2)], about: "2 things deleted" };
  const after = withGesture(before, g);
  assert.deepEqual(after.joined, [2], "the gesture's client edits are one step");
  recorded(log, g);
  assert.equal(next(log, "Undo", 5, after), g);
  assert.equal(next(log, "Undo", 6, after), null, "another edit of the table since: no link");
  assert.equal(next(log, "Undo", 5, withGesture(after, { from: 3, ops: [op(1)] })), null, "another client edit since: no link");
  const undone = withoutGesture(after, g);
  assert.deepEqual(undone, before);
  // The tab keeps each edit with what its row held, filled in by the file's first reading after the gesture was
  // recorded: the gesture is still the list's last one, for Undo and for taking a refused half back.
  const read = { ...after, ops: after.ops.map((o) => ({ ...o, held: "sha" })) };
  assert.equal(next(log, "Undo", 5, read), g);
  assert.deepEqual(withoutGesture(read, g).ops, [{ ...op(9), held: "sha" }]);
  assert.equal(next(log, "Undo", 5, { ...read, ops: [read.ops[0]!, read.ops[2]!, read.ops[1]!] }), null, "other edits: no link");
  // A refused gesture is taken back with what Redo could make again before it: it changed nothing.
  const redo = [[op(7)]];
  assert.deepEqual(withoutGesture(after, g, redo).undone, redo);
  assert.notEqual(withoutGesture(after, g, redo).undone, redo, "a list of its own, so the tab keeps it");
  // Undone with one client step left to Redo, the gesture is the next Redo only while that is so: an edit typed and
  // taken back since is made again first, and the older gesture does not come back under it.
  const l2: Log = { done: [], undone: [] };
  recorded(l2, g);
  stepped(l2, "Undo", g, 4, 1);
  const kept = { ...before, undone: [[op(8)]] };
  assert.equal(next(l2, "Redo", 4, kept)?.about, g.about);
  assert.equal(next(l2, "Redo", 4, before), null);
  assert.equal(next(l2, "Redo", 4, { ...before, undone: [[op(8)], [op(6)]] }), null);
  stepped(log, "Undo", g, 6);
  assert.equal(next(log, "Undo", 6, undone), null);
  assert.equal(next(log, "Redo", 6, undone)?.about, g.about);
  assert.deepEqual(withGesture(undone, g), after);
});

test("gestures made one right after another are undone and redone one after another, both halves each", () => {
  const log: Log = { done: [], undone: [] }, none = draft([]);
  // A copy of an NPC (the table at 5 then), and its delete right after (the table at 6 then).
  const copy = { revision: 5, from: 0, ops: [op(1), op(2)], about: "1 thing copied" }, gone = { revision: 6, from: 2, ops: [op(3)], about: "1 thing deleted" };
  recorded(log, copy, 4);
  const one = withGesture(none, copy);
  recorded(log, gone, 5);
  const two = withGesture(one, gone);
  // Undo of the delete: the table is at 7, and the copy is the next Undo, both halves.
  const last = next(log, "Undo", 6, two)!;
  assert.equal(last.about, gone.about);
  const back = withoutGesture(two, last);
  stepped(log, "Undo", last, 7, back.undone?.length ?? 0);
  const first = next(log, "Undo", 7, back)!;
  assert.equal(first?.about, copy.about);
  const start = withoutGesture(back, first);
  stepped(log, "Undo", first, 8, start.undone?.length ?? 0);
  assert.equal(next(log, "Undo", 8, start), null);
  // Redo of the copy: the table is at 9, and the delete is the next Redo, both halves.
  const again = next(log, "Redo", 8, start)!;
  assert.equal(again?.about, copy.about);
  const made = withGesture(start, again);
  stepped(log, "Redo", again, 9);
  assert.equal(next(log, "Redo", 9, made)?.about, gone.about);
  assert.equal(next(log, "Undo", 9, made)?.about, copy.about);
  // An edit of the table between two gestures ends the link, as before: the earlier one is not stepped whole.
  const apart: Log = { done: [], undone: [] };
  recorded(apart, copy, 4);
  recorded(apart, { ...gone, revision: 7 }, 6);
  stepped(apart, "Undo", next(apart, "Undo", 7, two)!, 8, 1);
  assert.equal(next(apart, "Undo", 8, back), null);
  // And so does an edit of the client's map between them.
  const between: Log = { done: [], undone: [] };
  recorded(between, copy, 4);
  recorded(between, { ...gone, from: 3 }, 5);
  assert.equal(between.done[1]!.follows, undefined);
});

test("a gesture's client edits are taken back only when they are the last ones", () => {
  assert.throws(() => withoutGesture(draft([op(1), op(4)]), { from: 1, ops: [op(3)] }));
  assert.throws(() => withGesture(draft([op(1), op(4)]), { from: 1, ops: [op(3)] }));
});

test("a server row's key changes when its number names another row after a delete", () => {
  const mark = (x: number) => ({ text: "", x, y: 0, z: x });
  const view = { areas: [], npcs: [], portals: [mark(1), mark(2), mark(3)], respawns: [], ladders: [], named: [] } as unknown as ServerMapView;
  const key = keyOf(serverPick("portals", 1), view, null);
  const after = { ...view, portals: [mark(1), mark(3)] } as unknown as ServerMapView;
  assert.notEqual(keyOf(serverPick("portals", 1), after, null), key);
  assert.equal(keyOf(serverPick("portals", 1), { ...view }, null), key);
});
