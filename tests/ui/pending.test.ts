import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { afterRun, closeAfter, closeWaits, closing, EDITING_FIRST, holdClose, reopening, runningChange, track, upToDate } from "../../src/features/table/pending.ts";

test("a change is pending per table until it settles", async () => {
  let done!: () => void;
  const p = track(7, new Promise<void>((r) => (done = r)));
  assert.equal(runningChange(7), p);
  assert.equal(runningChange(8), null);
  done();
  await p;
  await Promise.resolve();
  assert.equal(runningChange(7), null);
});

test("a failed change is dropped too", async () => {
  const p = track(9, Promise.reject(new Error("x")));
  await assert.rejects(p);
  await Promise.resolve();
  assert.equal(runningChange(9), null);
});

test("a newer change does not hide an older one still running", async () => {
  let done!: () => void;
  const older = track(11, new Promise<void>((r) => (done = r)));
  await track(11, Promise.resolve(false));
  for (let i = 0; i < 3; i++) await Promise.resolve();
  const waiting = runningChange(11);
  assert.notEqual(waiting, null);
  let settled = false;
  void waiting!.then(() => (settled = true));
  await Promise.resolve();
  assert.equal(settled, false);
  done();
  await older;
  for (let i = 0; i < 3; i++) await Promise.resolve();
  assert.equal(settled, true);
  assert.equal(runningChange(11), null);
});

test("an answer read while a change came in is read again", async () => {
  // The store's tables and the backend's state of one; the change is in the backend after the first answer left it.
  let store = { dirty: false }, backend = false, reads = 0;
  const info = await upToDate(async () => {
    const answer = { dirty: backend };
    if (++reads === 1) (backend = true), (store = { dirty: true });
    await Promise.resolve();
    return answer;
  }, () => store);
  assert.deepEqual([info.dirty, reads], [true, 2]);
});

test("an answer with no change meanwhile is read once", async () => {
  let reads = 0;
  assert.equal(await upToDate(async () => ++reads, () => "same"), 1);
});

test("a table closed meanwhile is not given back: the second read fails", async () => {
  let store: object = {}, open = true;
  const read = async () => {
    if (!open) throw new Error("not open");
    (open = false), (store = {});
  };
  await assert.rejects(upToDate(read, () => store), /not open/);
});

test("Done or × while a typed value's commit runs: the close marks first, the refused commit has decided before the close goes on", async () => {
  // A fake change refused after the click, as a blur commit's answer comes.
  const id = 41;
  let refuse!: () => void;
  const change = track(id, new Promise<boolean>((answer) => (refuse = () => answer(false))));
  const order: string[] = [];
  // The commit (useCellEdit, RecordPanel): kept or not, and whether its tab is closing, read as soon as it is answered.
  const commit = afterRun(id, change).then((r) => void order.push(`commit kept ${r.kept}, closing ${r.closing}`));
  // The click: closeTab waits for what runs, marked closing from the start.
  const closed = closeAfter([id], [runningChange(id)!], () => void order.push(`close again, closing ${closing.has(id)}`));
  assert.equal(closing.has(id), true);
  refuse();
  await Promise.all([commit, closed]);
  assert.deepEqual(order, ["commit kept false, closing true", "close again, closing false"]);
});

test("a close is held while a refused value is coming back into its editor, and by an open editor only when it did not wait", () => {
  const editing = { "table:42": "a value is being edited" };
  assert.equal(holdClose([42], false, editing), EDITING_FIRST);
  // After the wait, a map field's value kept just now keeps its entry until React renders.
  assert.equal(holdClose([42], true, editing), null);
  assert.equal(holdClose([42], false, { "table:43": "x", "asset:42": "x" }), null);
  // A refused value whose editor is coming back (not yet mounted) holds every close of its tab.
  reopening.set(42, "101");
  assert.equal(holdClose([42], true, {}), EDITING_FIRST);
  assert.equal(holdClose([42], false, {}), EDITING_FIRST);
  reopening.delete(42);
  assert.equal(holdClose([42], false, {}), null);
});

test("a save that never ends does not keep the studio open: it is asked about after the wait, or at the second try", async () => {
  const said: string[] = [];
  const [again, ask] = [() => void said.push("again"), () => void said.push("ask")];
  const never = new Promise<void>(() => {});
  const rest = (ms: number) => new Promise((r) => setTimeout(r, ms));

  const wait = closeWaits(30);
  void wait([never], again, ask);
  assert.deepEqual(said, []);
  await rest(80);
  assert.deepEqual(said, ["ask"], "after the wait");

  said.length = 0;
  let done!: () => void;
  const slow = new Promise<void>((r) => (done = r));
  void wait([slow], again, ask);
  void wait([slow], again, ask);
  assert.deepEqual(said, ["ask"], "at once");
  done();
  await rest(80);
  assert.deepEqual(said, ["ask"], "the first wait neither closes nor asks over the question");

  said.length = 0;
  void wait([Promise.reject(new Error("x"))], again, ask);
  await rest(80);
  assert.deepEqual(said, ["again"], "a save that ended, however, closes");
});

test("the window's close uses that wait, and a yes goes on to the other questions", () => {
  const app = readFileSync(new URL("../../src/App.tsx", import.meta.url), "utf8");
  const close = app.split("win.onCloseRequested(")[1]!.split("const keys = Object.keys(pending)")[0]!;
  assert.match(close, /changing\.length && !anyway/);
  assert.match(close, /closing\(changing, /);
  assert.ok(!/allSettled|destroy/.test(close.split("const lost = losses(")[0]!));
});
