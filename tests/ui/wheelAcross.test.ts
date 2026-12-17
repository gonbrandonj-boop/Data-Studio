import { test } from "node:test";
import assert from "node:assert/strict";
import { wheelAcross } from "../../src/features/table/layout.ts";

// The Item grid in a 1600x1000 window, as measured in the real exe: 1336 px of a 7,279 px row shown, the grid ending at
// y 953 with its 10 px scroll bar along the bottom (from 943).
const grid = (scrollWidth = 7279) => ({
  scrollLeft: 0,
  scrollWidth,
  clientWidth: 1336,
  offsetHeight: 775,
  clientHeight: scrollWidth > 1336 ? 765 : 775,
  getBoundingClientRect: () => ({ bottom: 953 }),
  closest: () => null, // the scroll bars are the grid itself
});
const titles = { closest: (s: string) => (s === '[aria-rowindex="1"]' ? {} : null) };
const cell = { closest: () => null };
/** One plain notch down (100 px, as WebView2 sends it) at y over `on`; returns how far the grid went across and whether the browser was stopped. */
const turn = (on: object | "grid", y: number, more: { deltaX?: number; deltaY?: number; deltaMode?: number; shiftKey?: boolean; ctrlKey?: boolean; altKey?: boolean } = {}, g = grid()) => {
  let stopped = false;
  const e = { currentTarget: g, target: on === "grid" ? g : on, clientY: y, deltaX: 0, deltaY: 100, shiftKey: false, preventDefault: () => (stopped = true), ...more };
  wheelAcross(e as unknown as WheelEvent);
  return [g.scrollLeft, stopped];
};

test("a plain wheel over the column titles or the bottom scroll bar moves the grid across, not its rows", () => {
  assert.deepEqual(turn(titles, 195), [100, true]);
  assert.deepEqual(turn("grid", 948), [100, true]);
});
test("over the rows (and the scroll bar at the right) a plain wheel is left to the browser, which moves the rows", () => {
  assert.deepEqual(turn(cell, 213), [0, false]);
  assert.deepEqual(turn(cell, 942), [0, false]);
  assert.deepEqual(turn("grid", 600), [0, false]);
});
test("Shift and a tilt wheel are left to the browser, and so is a grid that fits its width", () => {
  assert.deepEqual(turn(titles, 195, { shiftKey: true }), [0, false]);
  assert.deepEqual(turn(titles, 195, { deltaX: 40 }), [0, false]);
  assert.deepEqual(turn(titles, 195, {}, grid(1336)), [0, false]);
});
test("Ctrl and Alt are left to the browser (zoom), so is a wheel that cannot move the grid further: at an end the rows move", () => {
  assert.deepEqual(turn(titles, 195, { ctrlKey: true }), [0, false]);
  assert.deepEqual(turn(titles, 195, { altKey: true }), [0, false]);
  assert.deepEqual(turn(titles, 195, { deltaY: -100 }), [0, false]); // at the left end, up
  const end = grid();
  end.scrollLeft = 7279 - 1336;
  assert.deepEqual(turn(titles, 195, {}, end), [7279 - 1336, false]); // at the right end, down
  assert.deepEqual(turn(titles, 195, { deltaY: -100 }, end), [7279 - 1436, true]); // and back up from it
});
test("a wheel that counts in lines moves 40 px a line", () => {
  assert.deepEqual(turn(titles, 195, { deltaY: 3, deltaMode: 1 }), [120, true]);
});
