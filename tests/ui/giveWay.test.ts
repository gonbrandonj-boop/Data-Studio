import assert from "node:assert/strict";
import { test } from "node:test";
import { formsGiveWay, standsInTheWay, STAYED } from "../../src/features/record/giveWay.ts";

const said: string[] = [];
const warnings = (): string[] => said;
const ask = (): boolean => formsGiveWay((why) => said.push(why));

test("with no form open, what a window opens elsewhere goes on and nothing is said", () => {
  const before = warnings().length;
  assert.equal(ask(), true);
  assert.equal(warnings().length, before);
});

test("a form with nothing to apply closes for it; a form with typed values stays, and the ask is refused in words", () => {
  let closed = 0;
  const idle = standsInTheWay(() => (closed++, true));
  assert.equal(ask(), true);
  assert.equal(closed, 1);
  idle();

  const before = warnings().length;
  const typed = standsInTheWay(() => false);
  assert.equal(ask(), false, "nothing is opened over values not applied");
  assert.equal(warnings().length, before + 1);
  assert.equal(warnings().at(-1), STAYED);
  typed();
  assert.equal(ask(), true, "a form that closed is no longer in the way");
});

test("every open form is asked, and one that stays is enough to refuse", () => {
  const asked: string[] = [];
  const a = standsInTheWay(() => (asked.push("a"), true));
  const b = standsInTheWay(() => (asked.push("b"), false));
  assert.equal(ask(), false);
  assert.deepEqual(asked, ["a", "b"]);
  a();
  b();
});
