import { test } from "node:test";
import assert from "node:assert/strict";
import { mainBox, ndcAt, pointerNdc, SPLITS, storedSplit, viewRects } from "../../src/features/servermap/splitViews.ts";

test("the picture is one view, two side by side, or two rows of two, the edited view first", () => {
  assert.deepEqual(viewRects("one", 800, 600), [{ kind: "main", x: 0, y: 0, width: 800, height: 600 }]);
  assert.deepEqual(viewRects("two", 800, 600), [
    { kind: "main", x: 0, y: 0, width: 400, height: 600 },
    { kind: "above", x: 400, y: 0, width: 400, height: 600 },
  ]);
  assert.deepEqual(viewRects("four", 801, 600), [
    { kind: "main", x: 0, y: 0, width: 400.5, height: 300 },
    { kind: "above", x: 400.5, y: 0, width: 400.5, height: 300 },
    { kind: "front", x: 0, y: 300, width: 400.5, height: 300 },
    { kind: "side", x: 400.5, y: 300, width: 400.5, height: 300 },
  ]);
  // The views cover the picture and nothing twice.
  for (const { split } of SPLITS) assert.equal(viewRects(split, 640, 480).reduce((sum, r) => sum + r.width * r.height, 0), 640 * 480, split);
  assert.deepEqual(SPLITS.map((c) => c.name), ["One view", "Two views", "Four views"]);
});

test("a pointer is measured in the edited view, and a look-only view gives no ray", () => {
  const one = viewRects("one", 800, 600), four = viewRects("four", 800, 600);
  assert.deepEqual(pointerNdc(one, 400, 300), [0, 0]);
  assert.deepEqual(pointerNdc(one, 0, 0), [-1, 1]);
  assert.deepEqual(pointerNdc(one, 800, 600), [1, -1]);
  // The same pixel is the edited view's lower right corner once the picture is split in four.
  assert.deepEqual(pointerNdc(four, 200, 150), [0, 0]);
  assert.deepEqual(pointerNdc(four, 100, 75), [-0.5, 0.5]);
  assert.equal(pointerNdc(four, 600, 150), null, "from above");
  assert.equal(pointerNdc(four, 200, 450), null, "front");
  assert.equal(pointerNdc(four, 400, 300), null, "side: the dividing lines are the look-only views'");
  assert.equal(pointerNdc(viewRects("two", 800, 600), 401, 10), null);
  // A drag that left the picture goes on as it did with one view.
  assert.deepEqual(pointerNdc(one, -400, 900), [-2, -2]);
  assert.deepEqual(pointerNdc(four, -200, -150), [-2, 2]);
  assert.equal(pointerNdc([], 0, 0), null);
});

test("a canvas says its own split, and any other canvas has one view", () => {
  const canvas = (split?: string) => ({ dataset: { split }, getBoundingClientRect: () => ({ left: 100, top: 50, width: 800, height: 600 }) }) as unknown as Element;
  const plain = { getBoundingClientRect: () => ({ left: 100, top: 50, width: 800, height: 600 }) } as unknown as Element;
  for (const c of [plain, canvas(), canvas("nine")]) {
    assert.deepEqual(mainBox(c), { left: 100, top: 50, width: 800, height: 600 });
    assert.deepEqual(ndcAt(c, { clientX: 500, clientY: 350 }), [0, 0]);
  }
  assert.deepEqual(mainBox(canvas("two")), { left: 100, top: 50, width: 400, height: 600 });
  assert.deepEqual(mainBox(canvas("four")), { left: 100, top: 50, width: 400, height: 300 });
  assert.deepEqual(ndcAt(canvas("four"), { clientX: 300, clientY: 200 }), [0, 0]);
  assert.equal(ndcAt(canvas("four"), { clientX: 700, clientY: 500 }), null);
});

test("the split kept is one of the three, else one view", () => {
  const store = (kept: string | null) => ({ getItem: () => kept });
  assert.equal(storedSplit(store("four")), "four");
  assert.equal(storedSplit(store("two")), "two");
  assert.equal(storedSplit(store(null)), "one");
  assert.equal(storedSplit(store("3")), "one");
  assert.equal(storedSplit({ getItem: () => { throw new Error("blocked"); } }), "one");
});
