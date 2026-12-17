// The app's messages: which leave by themselves, which are drawn, and that none lies over a control.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { drawn, MOST_DRAWN, staysFor } from "../../src/components/messageRules.ts";
import { keepToasts } from "../../src/features/table/autoSave.ts";

type Tone = "info" | "ok" | "warn" | "error";
const said = (id: number, tone: Tone = "ok", text = `m${id}`, sticky?: boolean | "message") => ({ id, tone, text, sticky });

test("a plain message leaves after some seconds, a long one or a warning later; an error or a sticky one stays", () => {
  const short = staysFor(said(1))!;
  assert.ok(short >= 5_000 && short <= 8_000);
  assert.ok(staysFor(said(1, "ok", "x".repeat(200)))! > short);
  assert.ok(staysFor(said(1, "ok", "x".repeat(5_000)))! <= 20_000);
  assert.ok(staysFor(said(1, "warn"))! > short);
  assert.equal(staysFor(said(1, "error")), null);
  assert.equal(staysFor(said(1, "warn", "typed", true)), null);
  assert.equal(staysFor(said(1, "info", "kept", "message")), null);
});

test("at most three are drawn, the newest, and the others are counted", () => {
  const list = [1, 2, 3, 4, 5, 6].map((id) => said(id));
  assert.equal(MOST_DRAWN, 3);
  assert.deepEqual(drawn(list, false), { shown: list.slice(3), more: 3 });
  assert.deepEqual(drawn(list, true), { shown: list, more: 3 });
  assert.deepEqual(drawn(list.slice(0, 2), false), { shown: list.slice(0, 2), more: 0 });
});

test("an error is never pushed out unseen, and the same one said again is shown once", () => {
  let list = [said(1, "error")];
  for (let id = 2; id <= 9; id++) list = keepToasts(list, said(id));
  assert.deepEqual(list.map((t) => t.id), [1, 6, 7, 8, 9]);
  list = keepToasts(list, said(10, "error", "m1"));
  assert.deepEqual(list.map((t) => t.id), [7, 8, 9, 10]);
  const typed = [said(1, "warn", "Not applied", true)];
  assert.equal(keepToasts(typed, said(2, "warn", "Not applied", true)).length, 2, "typed text is never taken for a repeat");
});

test("the messages take their own place in the window, so they lie over nothing", () => {
  const app = readFileSync("src/App.tsx", "utf8"), dock = readFileSync("src/components/Messages.tsx", "utf8");
  assert.match(app, /<Messages \/>\s*<StatusLine \/>\s*<\/main>/);
  assert.doesNotMatch(dock, /(^|["\s])(fixed|absolute)\b/);
});
