// Files dragged out of the window (features/dragOut/run.ts): when a drag starts by itself, when the files wait for one,
// and what gives them up. The page, the backend and the mouse are made up.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { setTimeout as wait } from "node:timers/promises";
import type { JobFinished } from "../../src/lib/api.ts";
import { copyKey, isOwnDrag, type Preparing } from "../../src/lib/dragOut.ts";
import { dragsOut, type Ended } from "../../src/features/dragOut/run.ts";

const win = new EventTarget();
Object.assign(globalThis, { window: win });
const fire = (type: string, more: object = {}) => win.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { pointerId: 1, buttons: 1, clientX: 0, clientY: 0, ...more }));
const PRESS = { pointerId: 1, clientX: 0, clientY: 0 };
const RUN: Preparing = { run: 7, jobId: 3, files: 2, bytes: 10 };
const END: JobFinished = { jobId: 3, label: "Prepare", ok: true, cancelled: false, message: "done", extracted: { written: 2, skipped: 0, bytes: 10 } };

let log: string[] = [];
beforeEach(() => void (log = []));

function made(ended: Ended | Error = "dropped") {
  let finish!: (f: JobFinished) => void;
  const end = new Promise<JobFinished>((resolve) => (finish = resolve));
  const out = dragsOut({
    finished: () => end,
    start: async (run) => {
      log.push(`start ${run}`);
      if (ended instanceof Error) throw ended;
      return ended;
    },
    copy: async (run) => void log.push(`copy ${run}`),
    forget: async (run) => void log.push(`forget ${run}`),
    tell: (tone, text) => log.push(`${tone}: ${text}`),
    words: (e) => (e as Error).message,
  });
  const take = () => (log.push("take"), async () => RUN);
  const at = () => out.shown.getState()?.at ?? null;
  const drag = async () => {
    out.press(PRESS, take);
    fire("pointermove", { clientX: 9 });
    await wait(0);
  };
  return { out, at, take, drag, finish: async (f = END) => (finish(f), await wait(0)) };
}

test("a press that does not move takes nothing", async () => {
  const { out, at, take } = made();
  out.press(PRESS, take);
  fire("pointermove", { clientX: 3 });
  fire("pointerup", { buttons: 0 });
  await wait(0);
  assert.deepEqual([log, at()], [[], null]);
});

test("files ready while the button is down are dragged at once, and only once", async () => {
  const { at, drag, finish } = made();
  await drag();
  fire("pointermove", { clientX: 20 });
  assert.equal(at(), "preparing");
  await finish();
  fire("pointermove", { clientX: 30 });
  await wait(0);
  assert.deepEqual([log, at()], [["take", "start 7"], null]);
});

test("files ready after the button was let go wait, and no drag starts by itself", async () => {
  const { out, at, drag, finish } = made();
  await drag();
  fire("pointerup", { buttons: 0 });
  await finish();
  assert.deepEqual([log, at()], [["take"], "ready"]);
  out.grab(PRESS);
  fire("pointermove", { clientX: 9 });
  await wait(0);
  assert.deepEqual([log, at()], [["take", "start 7"], null]);
});

test("a button the backend finds up leaves the files waiting; the waiting files stay after a missed drop", async () => {
  for (const ended of ["notHeld", "notTaken", "cancelled"] as const) {
    const { out, at, drag, finish } = made(ended);
    await drag();
    if (ended !== "notHeld") fire("pointerup", { buttons: 0 });
    await finish();
    if (ended !== "notHeld") {
      out.grab(PRESS);
      fire("pointermove", { clientX: 9 });
      await wait(0);
    }
    assert.equal(at(), "ready", ended);
    out.close();
    assert.equal(log.at(-1), "forget 7");
  }
});

test("Escape gives up a drag that started by itself, and the files with it", async () => {
  const { at, drag, finish } = made("cancelled");
  await drag();
  await finish();
  assert.deepEqual([log, at()], [["take", "start 7", "forget 7"], null]);
});

test("Escape or a lost window while preparing gives the files up", async () => {
  for (const [type, more] of [["keydown", { key: "Escape" }], ["blur", {}]] as const) {
    log = [];
    const { at, drag, finish } = made();
    await drag();
    fire(type, more);
    await wait(0);
    await finish({ ...END, cancelled: true });
    assert.deepEqual([log, at()], [["take", "forget 7"], null], type);
  }
});

test("files that failed are told, and nothing starts by itself", async () => {
  const { out, at, drag, finish } = made();
  await drag();
  await finish({ ...END, ok: false, message: "1 failed: a.dds" });
  const now = out.shown.getState();
  assert.equal(now?.at === "ready" && now.words, "1 failed: a.dds");
  assert.deepEqual([log, at()], [["take"], "ready"]);
});

test("nothing written, or a refused drag, is told and leaves no card", async () => {
  const none = made();
  await none.drag();
  await none.finish({ ...END, ok: false, message: "the disk is full", extracted: undefined });
  assert.deepEqual([log, none.at()], [["take", "error: the disk is full"], null]);
  log = [];
  const refused = made(new Error("it does not answer"));
  await refused.drag();
  await refused.finish();
  assert.deepEqual([log, refused.at()], [["take", "start 7", "error: it does not answer"], null]);
});

test("Copy files prepares and copies, with no drag", async () => {
  const { out, at, take, finish } = made();
  const copied = out.copy(take());
  await finish();
  await copied;
  assert.deepEqual([log, at()], [["take", "copy 7", "ok: 2 files are copied: paste in Explorer"], null]);
});

test("the studio knows the files it drags itself, by the folder they are in", () => {
  const own = "C:\\Users\\a\\AppData\\Local\\Temp\\Data Studio\\drag-out\\12\\files\\Data\\a.dds";
  assert.ok(isOwnDrag([own, own.toUpperCase()]));
  assert.ok(!isOwnDrag([own, "C:\\a.dds"]));
  assert.ok(!isOwnDrag(["D:\\drag-out\\notes\\files\\a.dds"]));
  assert.ok(!isOwnDrag([]));
});

test("Ctrl+C is the list's only on the list itself, with no text selected", () => {
  const list = {};
  let text = "";
  Object.assign(win, { getSelection: () => ({ toString: () => text }) });
  const key = (more: object) => ({ key: "c", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false, target: list, currentTarget: list, preventDefault: () => undefined, ...more }) as never;
  const prepare = async () => RUN;
  assert.ok(!copyKey(key({}), null), "nothing selected");
  assert.ok(!copyKey(key({ ctrlKey: false }), prepare));
  assert.ok(!copyKey(key({ target: {} }), prepare), "a field in the list");
  text = "some";
  assert.ok(!copyKey(key({}), prepare));
});
