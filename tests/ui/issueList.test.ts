import { test } from "node:test";
import assert from "node:assert/strict";
import { issueRenewal, RENEW_DELAY, warningText } from "../../src/features/table/issueList.ts";

const line = (message: string) => ({ severity: "error" as const, message, path: [] });

/** A table the test changes by hand: every check stays open until the test answers it. */
function table(t: { mock: { timers: { enable: (o: object) => void; tick: (ms: number) => void } } }) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const s = { state: {} as object, changing: false, typing: false };
  const checks: { answer: (message: string) => Promise<void>; fail: () => Promise<void> }[] = [];
  const shown: { text: string; of: object; byHand: boolean }[] = [];
  const failed: unknown[] = [];
  const settle = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  };
  const list = issueRenewal<object>({
    state: () => s.state,
    changing: () => s.changing,
    typing: () => s.typing,
    check: () =>
      new Promise((done, refuse) => {
        checks.push({ answer: (m) => (done([line(m)]), settle()), fail: () => (refuse(new Error("gone")), settle()) });
      }),
    show: (issues, of, byHand) => void shown.push({ text: issues[0]!.message, of, byHand }),
    failed: (e) => void failed.push(e),
  });
  const pause = () => t.mock.timers.tick(RENEW_DELAY);
  return { s, checks, shown, failed, list, pause, change: () => ((s.state = {}), list.later()) };
}

test("Validate asks at once, and its answer belongs to the state it was asked in", async (t) => {
  const { s, checks, shown, list } = table(t);
  list.now();
  assert.equal(checks.length, 1);
  await checks[0]!.answer("a");
  assert.deepEqual(shown, [{ text: "a", of: s.state, byHand: true }]);
});

test("changes one after the other are checked once, after the last one's pause", async (t) => {
  const { s, checks, shown, change, pause } = table(t);
  for (let i = 0; i < 5; i++) {
    change();
    t.mock.timers.tick(RENEW_DELAY - 1);
  }
  assert.equal(checks.length, 0);
  pause();
  assert.equal(checks.length, 1);
  await checks[0]!.answer("a");
  assert.deepEqual(shown, [{ text: "a", of: s.state, byHand: false }]);
  pause();
  assert.equal(checks.length, 1, "a true list is not asked for again");
});

test("an answer for an older state is thrown away, and one check runs at a time", async (t) => {
  const { s, checks, shown, change, pause, list } = table(t);
  list.now();
  change();
  pause();
  list.now();
  assert.equal(checks.length, 1, "the first one still runs");
  await checks[0]!.answer("old");
  assert.deepEqual(shown, []);
  pause();
  await checks[1]!.answer("new");
  assert.deepEqual(shown, [{ text: "new", of: s.state, byHand: true }]);
});

test("a change on its way: no check starts, and an answer that comes meanwhile is thrown away", async (t) => {
  const { s, checks, shown, list, pause } = table(t);
  list.now();
  s.changing = true; // the host may have the change already; the editor's state is still the old one
  await checks[0]!.answer("either");
  assert.deepEqual(shown, []);
  pause();
  assert.equal(checks.length, 1);
  s.changing = false; // refused: the state stays
  pause();
  await checks[1]!.answer("now");
  assert.equal(shown[0]?.text, "now");
});

test("nothing is checked while a value is typed; Validate does not wait for it", (t) => {
  const { s, checks, change, pause, list } = table(t);
  s.typing = true;
  change();
  pause();
  pause();
  assert.equal(checks.length, 0);
  list.now();
  assert.equal(checks.length, 1);
});

test("a closed list is not renewed, and an answer that comes after is not shown", async (t) => {
  const { checks, shown, failed, change, pause, list } = table(t);
  change();
  list.close();
  pause();
  assert.equal(checks.length, 0);
  list.now();
  list.close();
  await checks[0]!.fail();
  assert.deepEqual([shown, failed], [[], []], "a closed tab's table is gone: no message");
  list.now();
  await checks[1]!.fail();
  assert.equal(failed.length, 1);
  pause();
  assert.equal(checks.length, 2, "a refusal is not asked for again and again");
});

test("a save's message counts the new warnings, and the old ones only beside them", () => {
  assert.equal(warningText([], 692), "");
  assert.equal(warningText([{ message: "a" }], 0), " 1 warning(s): a");
  assert.equal(warningText([{ message: "a" }, { message: "b" }], undefined), " 2 warning(s): a");
  assert.equal(warningText([{ message: "a" }, { message: "b" }], 692), " 2 warning(s), and 692 it already had: a");
});
