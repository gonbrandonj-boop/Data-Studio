import { test } from "node:test";
import assert from "node:assert/strict";
import { formatPick } from "../../src/components/formatPick.ts";

type Dry = { lost: string[] };

/** A menu whose dry runs wait for `answer`, and what its picks did, in order. */
function menu() {
  const did: string[] = [];
  const waiting: { yes: (d: Dry | null) => void; no: (e: unknown) => void }[] = [];
  const picks = formatPick();
  const closed = picks.shown();
  const pick = (id: string) =>
    picks.pick<Dry>({
      dryRun: () => {
        did.push(`dry ${id}`);
        return new Promise((yes, no) => waiting.push({ yes, no }));
      },
      ask: () => did.push(`ask ${id}`),
      apply: () => did.push(`apply ${id}`),
      close: () => did.push("close"),
      fail: () => did.push("fail"),
    });
  return { did, picks, pick, closed, waiting };
}

test("a menu closed during the dry run does nothing after it", async () => {
  for (const end of [{ lost: [] }, { lost: ["a name"] }, null, "error"] as const) {
    const m = menu();
    const run = m.pick("a");
    m.closed();
    if (end === "error") m.waiting[0]!.no(new Error("refused"));
    else m.waiting[0]!.yes(end && { lost: [...end.lost] });
    await run;
    assert.deepEqual(m.did, ["dry a"]);
  }
});

test("a double click, or another format during the dry run, makes one change", async () => {
  const m = menu();
  const runs = [m.pick("a"), m.pick("a"), m.pick("b")];
  assert.ok(m.picks.picked());
  m.waiting[0]!.yes({ lost: [] });
  await Promise.all(runs);
  assert.deepEqual(m.did, ["dry a", "apply a"]);
});

test("an open menu asks before a loss, closes on nothing and says an error", async () => {
  for (const [end, what] of [[{ lost: ["a name"] }, "ask a"], [null, "close"], ["error", "fail"]] as const) {
    const m = menu();
    // As React's strict mode does: shown, closed, shown again.
    m.closed();
    m.picks.shown();
    const run = m.pick("a");
    if (end === "error") m.waiting[0]!.no(new Error("refused"));
    else m.waiting[0]!.yes(end && { lost: [...end.lost] });
    await run;
    assert.deepEqual(m.did, ["dry a", what]);
  }
});
