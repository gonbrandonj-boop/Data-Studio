import { test } from "node:test";
import assert from "node:assert/strict";
import { createAnnouncer } from "../../src/features/table/announceQueue.ts";

// Manual clock: defer(fn, ms) schedules; at(ms, fn) runs `fn` at that time after firing due timers in order.
function rig() {
  const out: Array<[number, string]> = [];
  let now = 0;
  let timers: Array<{ at: number; fn: () => void }> = [];
  const announce = createAnnouncer(
    (t) => out.push([now, t]),
    (fn, ms) => void timers.push({ at: now + ms, fn }),
  );
  const advance = (to: number) => {
    for (;;) {
      const due = timers.filter((t) => t.at <= to).sort((a, b) => a.at - b.at)[0];
      if (!due) break;
      timers = timers.filter((t) => t !== due);
      now = due.at;
      due.fn();
    }
    now = to;
  };
  return { out, announce, advance };
}

test("messages at t=0 and t=1 are read as one joined text", () => {
  const { out, announce, advance } = rig();
  announce("Pasted 1 cell");
  advance(1);
  announce("Undone");
  advance(2000);
  assert.deepEqual(out.map(([, t]) => t), ["", "Pasted 1 cell. Undone"]);
});

test("a text stays at least 500 ms, then a clear, then the next text", () => {
  const { out, announce, advance } = rig();
  announce("A");
  advance(100);
  announce("B");
  advance(2000);
  assert.deepEqual(out.map(([, t]) => t), ["", "A", "", "B"]);
  assert.ok(out[2][0] - out[1][0] >= 500);
});

test("the same message twice in a row is set again after a clear", () => {
  const { out, announce, advance } = rig();
  announce("Undone");
  advance(100);
  announce("Undone");
  advance(2000);
  assert.deepEqual(out.map(([, t]) => t), ["", "Undone", "", "Undone"]);
});
