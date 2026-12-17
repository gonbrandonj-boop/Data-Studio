import { test } from "node:test";
import assert from "node:assert/strict";
import { findStillValid, placeIn, waitingRow } from "../../src/features/table/findValid.ts";

const sel = { active: { row: 1, col: 0 } };
const req = { tableId: 1, path: ["a", 0], filter: "sword", sort: [{ key: "id", desc: false }], sel };

test("a find reply applies only while path, filter, sort and selection are unchanged", () => {
  assert.equal(findStillValid(req, { ...req, path: ["a", 0], sort: [{ key: "id", desc: false }] }), true);
  assert.equal(findStillValid(req, { ...req, filter: "axe" }), false);
  assert.equal(findStillValid(req, { ...req, sort: [] }), false);
  assert.equal(findStillValid(req, { ...req, path: ["a", 1] }), false);
  assert.equal(findStillValid(req, { ...req, sel: { active: { row: 2, col: 0 } } }), false);
  assert.equal(findStillValid(req, { ...req, tableId: 2 }), false);
});

const all = { path: ["monsters"], text: "", filter: "", sort: [], revision: 3, count: 2000 };

test("a row waiting by its position is shown once its rows are there, and waits until then", () => {
  const w = { row: 322, of: all };
  assert.equal(waitingRow(w, all, 0), "wait");
  assert.equal(waitingRow(w, all, 322), "wait");
  assert.equal(waitingRow(w, all, 323), "show");
  assert.equal(waitingRow(w, { ...all, path: ["monsters"], sort: [] }, 2000), "show");
});

test("a waiting row is dropped by any change of what its position counts in, its rows there or not", () => {
  const changes = {
    "typed in the filter box, not applied yet": { text: "h" },
    "a quick filter or kind tab": { filter: "type=1" },
    "a saved view with a filter": { text: "helm", filter: "helm" },
    "a sort": { sort: [{ key: "level", desc: false }] },
    "an edit, undo, redo or code page": { revision: 4 },
    "rows added or removed elsewhere": { count: 1999 },
    "another list": { path: ["npc_skills"] },
  };
  for (const [what, change] of Object.entries(changes))
    for (const total of [0, 2000]) assert.equal(waitingRow({ row: 5, of: all }, { ...all, ...change }, total), "drop", what);
});

test("a tile's position belongs to the filter and sort it was opened under", () => {
  const of = { ...all, text: "helm", filter: "helm", sort: [{ key: "level", desc: true }] };
  assert.equal(waitingRow({ row: 5, of }, of, 40), "show");
  assert.equal(waitingRow({ row: 5, of }, all, 2000), "drop");
});

test("of two rows with one id the row asked for is selected, else none", () => {
  const rows = [{ index: 4 }, { index: 9 }];
  const at = (i: number) => rows[i];
  assert.equal(placeIn(at, 9, 2), 1);
  assert.equal(placeIn(at, 4, 2), 0);
  assert.equal(placeIn(at, 7, 2), -1, "gone, or another row by now");
  assert.equal(placeIn(() => undefined, 9, 2), null, "the filter's rows are not read yet");
});
