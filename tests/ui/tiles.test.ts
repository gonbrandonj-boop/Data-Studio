import { test } from "node:test";
import assert from "node:assert/strict";
import { perRowFor, tileEdge, tileMove } from "../../src/features/table/tiles.ts";

test("tileMove moves by one across and by a row of tiles down, clamped", () => {
  assert.equal(tileMove(5, 0, 1, 4, 10), 6);
  assert.equal(tileMove(5, 1, 0, 4, 10), 9);
  assert.equal(tileMove(7, 1, 0, 4, 10), 9);
  assert.equal(tileMove(9, 1, 0, 4, 10), 9);
  assert.equal(tileMove(2, -1, 0, 4, 10), 2);
  assert.equal(tileMove(0, 0, -1, 4, 10), 0);
});
test("tileMove by several rows clamps to the first and last tile rows", () => {
  assert.equal(tileMove(1, 5, 0, 4, 10), 9);
  assert.equal(tileMove(9, -5, 0, 4, 10), 1);
});
test("tileEdge goes to the row's ends or the list's", () => {
  assert.equal(tileEdge(6, "first", true, 4, 10), 4);
  assert.equal(tileEdge(6, "last", true, 4, 10), 7);
  assert.equal(tileEdge(9, "last", true, 4, 10), 9);
  assert.equal(tileEdge(6, "last", false, 4, 10), 9);
  assert.equal(tileEdge(6, "first", false, 4, 10), 0);
});
test("perRowFor fits whole tiles and at least one", () => {
  assert.equal(perRowFor(900, 216, 8), 4);
  assert.equal(perRowFor(100, 216, 8), 1);
});
