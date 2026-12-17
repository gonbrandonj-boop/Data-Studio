// The drags of a column's header (useHeaderDrag.ts) and of a merchant's goods (useGoodsDrag.ts), run on a made-up page:
// what ends one without a change, that the release neither sorts nor chooses, and that a press alone still does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToString } from "react-dom/server";
import { useGoodsDrag } from "../../src/features/record/useGoodsDrag.ts";
import type { Dragged } from "../../src/features/record/goods.ts";
import { edgeScroll } from "../../src/features/table/layout.ts";
import { followPointer } from "../../src/features/table/pointerDrag.ts";
import { useHeaderDrag } from "../../src/features/table/useHeaderDrag.ts";

const win = new EventTarget();
let under: (x: number) => unknown = () => null;
Object.assign(globalThis, { window: win, document: { elementFromPoint: (x: number) => under(x) } });

const fire = (type: string, more: object = {}) => {
  const e = Object.assign(new Event(type, { cancelable: true }), { pointerId: 1, buttons: 1, clientX: 0, clientY: 0, ...more });
  win.dispatchEvent(e);
  return e;
};
/** Whether a mouse click reaches the page, which would sort or choose. */
const clicks = (detail = 1) => {
  let reached = true;
  const e = Object.assign(new Event("click"), { detail });
  e.stopPropagation = () => void (reached = false);
  win.dispatchEvent(e);
  return reached;
};
const PRESS = { button: 0, pointerType: "mouse", pointerId: 1, clientX: 100, clientY: 5 };
/** What a hook gives on its first render. */
function hook<T>(use: () => T): T {
  let got: T;
  renderToString(createElement(() => ((got = use()), null)));
  return got!;
}

function follow() {
  const log: string[] = [];
  const stop = followPointer(PRESS, { far: (dx) => Math.abs(dx) >= 5, move: () => log.push("move"), drop: () => log.push("drop"), end: () => log.push("end") });
  return { log, stop };
}

test("a drag let go drops once, and its release is no click", () => {
  const { log } = follow();
  fire("pointermove", { clientX: 103 });
  assert.deepEqual(log, [], "still a press");
  fire("pointermove", { clientX: 110 });
  fire("pointerup", { clientX: 110, buttons: 0 });
  assert.deepEqual(log, ["move", "end", "drop"]);
  assert.equal(clicks(), false);
  assert.equal(clicks(), true, "the next click is the user's own");
  fire("pointermove", { clientX: 150 });
  fire("pointerup", { clientX: 150, buttons: 0 });
  assert.equal(log.length, 3, "nothing listens any more");
});

test("a press that does not move still clicks", () => {
  const { log } = follow();
  fire("pointermove", { clientX: 102 });
  fire("pointerup", { clientX: 102, buttons: 0 });
  assert.deepEqual(log, []);
  assert.equal(clicks(), true);
});

const CANCELS: [string, (stop: () => void) => void][] = [
  ["Escape", () => fire("keydown", { key: "Escape" })],
  ["the window losing focus", () => fire("blur")],
  ["a lost pointer", () => fire("pointercancel")],
  ["a move with no button held", () => fire("pointermove", { clientX: 120, buttons: 0 })],
  ["the screen going away", (stop) => stop()],
];
for (const [name, cancel] of CANCELS)
  test(`${name} ends a drag without a drop`, () => {
    const { log, stop } = follow();
    fire("pointermove", { clientX: 110 });
    cancel(stop);
    assert.deepEqual(log, ["move", "end"]);
    fire("pointermove", { clientX: 130 });
    fire("pointerup", { clientX: 130, buttons: 0 });
    assert.deepEqual(log, ["move", "end"], "the release after it does nothing");
    assert.equal(clicks(0), true, "a key's click is never held back");
    assert.equal(clicks(), false, "nor does it sort");
    fire("pointermove", { clientX: 110 });
    cancel(stop);
    fire("pointerdown");
    assert.equal(clicks(), true, "a new press clicks");
  });

test("another pointer's cancel and release leave the drag alone", () => {
  const { log } = follow();
  fire("pointermove", { clientX: 110 });
  fire("pointercancel", { pointerId: 2 });
  fire("pointerup", { pointerId: 2, buttons: 0 });
  assert.deepEqual(log, ["move"]);
  fire("pointerup", { clientX: 110, buttons: 0 });
  assert.deepEqual(log, ["move", "end", "drop"]);
  clicks();
});

test("Escape is the drag's alone while something is dragged, and the window's otherwise", () => {
  const first = follow();
  assert.equal(fire("keydown", { key: "Escape" }).defaultPrevented, false);
  fire("pointermove", { clientX: 110 });
  assert.equal(fire("keydown", { key: "Escape" }).defaultPrevented, true);
  assert.deepEqual(first.log, ["move", "end"]);
  fire("pointerdown");
});

// ---- a header ----
/** A table 400 wide: the row numbers to 50, then the columns a (pinned), b and c, 100 wide each, and more to the right. */
function table() {
  const grid = { scrollLeft: 0, clientWidth: 400, getBoundingClientRect: () => ({ left: 0 }) };
  const row = { children: [] as unknown[] };
  const header = (col: string | undefined, pinned: string | undefined, right: number) => {
    const el = {
      dataset: { col, pinned }, parentElement: row, getBoundingClientRect: () => ({ right }),
      closest: (what: string) => (what === "[role=grid]" ? grid : what === "[data-col]" || what === `[data-col][data-pinned=${pinned}]` ? el : null),
    };
    row.children.push(el);
    return el;
  };
  header(undefined, undefined, 50);
  const [a, b, c] = [header("a", "true", 150), header("b", "false", 250), header("c", "false", 350)];
  under = (x) => (x < 150 ? a : x < 250 ? b : x < 350 ? c : null);
  return { grid, a, b, c };
}
const pressOn = (currentTarget: unknown, clientX: number) => ({ ...PRESS, clientX, currentTarget }) as unknown as React.PointerEvent;

test("a header dropped on another says both keys to the last render's drop; a press says nothing, and a touch scrolls", () => {
  const { b } = table();
  const said: string[] = [];
  const { press } = hook(() => useHeaderDrag((key, over) => said.push(`${key}>${over}`)));
  press(pressOn(b, 200), "b");
  fire("pointermove", { clientX: 300 });
  fire("pointerup", { clientX: 300, buttons: 0 });
  assert.deepEqual(said, ["b>c"]);
  assert.equal(clicks(), false, "no sort after a drag");
  press(pressOn(b, 200), "b");
  fire("pointerup", { clientX: 200, buttons: 0 });
  assert.equal(clicks(), true, "a press still sorts");
  press({ ...pressOn(b, 200), pointerType: "touch" }, "b");
  fire("pointermove", { clientX: 300 });
  fire("pointerup", { clientX: 300, buttons: 0 });
  assert.deepEqual(said, ["b>c"]);
});

test("a header held at the table's edge scrolls it, under the pinned columns too; a pinned header does not; the end stops it", async () => {
  const { grid, a, b } = table();
  const said: string[] = [];
  const { press } = hook(() => useHeaderDrag((key, over) => said.push(`${key}>${over}`)));
  const held = () => new Promise((r) => setTimeout(r, 60));
  press(pressOn(b, 200), "b");
  fire("pointermove", { clientX: 390 });
  await held();
  const right = grid.scrollLeft;
  assert.ok(right > 0);
  fire("pointermove", { clientX: 160 }); // 10 past the pinned column
  await held();
  assert.ok(grid.scrollLeft < right);
  fire("keydown", { key: "Escape" });
  const at = grid.scrollLeft;
  await held();
  assert.equal(grid.scrollLeft, at);
  press(pressOn(b, 200), "b");
  fire("pointermove", { clientX: 900 }); // the page still hears a held mouse outside the window
  await held();
  const outside = grid.scrollLeft;
  assert.ok(outside > at);
  fire("pointerup", { clientX: 900, buttons: 0 });
  await held();
  assert.equal(grid.scrollLeft, outside, "let go outside the window");
  press(pressOn(a, 100), "a");
  fire("pointermove", { clientX: 390 });
  await held();
  fire("pointerup", { clientX: 390, buttons: 0 });
  assert.equal(grid.scrollLeft, outside);
  assert.deepEqual(said, ["b>b", "a>a"], "which moves nothing");
});

test("the nearer the edge, the faster; none in the middle", () => {
  assert.equal(edgeScroll(200, 100, 400), 0);
  assert.equal(edgeScroll(140, 100, 400), 0);
  assert.ok(edgeScroll(130, 100, 400) < 0 && edgeScroll(105, 100, 400) < edgeScroll(130, 100, 400));
  assert.ok(edgeScroll(370, 100, 400) > 0 && edgeScroll(395, 100, 400) > edgeScroll(370, 100, 400));
  assert.equal(edgeScroll(900, 100, 400), edgeScroll(400, 100, 400), "no faster outside");
});

// ---- a merchant's goods ----
test("an item is dropped on the slot under the mouse; a press in a slot's box types there", () => {
  const slot = { closest: () => ({ dataset: { slot: "2" } }) };
  under = (x) => (x > 300 ? slot : null);
  const said: [Dragged, string | undefined][] = [];
  const { row } = hook(() => useGoodsDrag((from, place) => said.push([from, place])));
  const from = { item: { type: 1, id: 2 } };
  const down = (x: number, box: unknown = null) => row(from, "Sword").onPointerDown({ ...PRESS, clientX: x, target: { closest: () => box } } as unknown as React.PointerEvent);
  down(100);
  fire("pointermove", { clientX: 200 });
  fire("pointerup", { clientX: 350, buttons: 0 });
  assert.deepEqual(said, [[from, "2"]]);
  assert.equal(clicks(), false, "a drag never also chooses the row it started on");
  down(100, {});
  fire("pointermove", { clientX: 200 });
  fire("pointerup", { clientX: 350, buttons: 0 });
  down(100);
  fire("pointermove", { clientX: 200 });
  fire("keydown", { key: "Escape" });
  fire("pointerup", { clientX: 350, buttons: 0 });
  assert.equal(said.length, 1);
});
