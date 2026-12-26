// The pair view's flow, run on a fake backend with a fake question. A value
// being typed is kept as an edit before a save, a Use or another cell, once, and the close counts it until its edit is
// in. Save both asks before it saves. A refused save shows the edits with the choice; dropping them asks first
// and names how many. The Undo of a paired change asks with the server's file and its kept copy, and sends the
// choice.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { NO_PAIR_DRAFT, pageGuess, pairFlow, pendingWords, pickedRow, type PairDraft, type PairSaved, type PairState, type Side, type Typing } from "../../src/features/legacy/pairFlow.ts";
import { pairedUndoAsk } from "../../src/features/legacy/changes.ts";
import type { ChangeRow } from "../../src/lib/legacy/editApi.ts";

type Step = string | number;

const stateOf = (edits: number, more: Partial<PairState> = {}): PairState => ({
  dirty: edits > 0,
  differences: [],
  all: 0,
  edits: Array.from({ length: edits }, (_, i) => ({ side: "both" as Side, list: ["quests", i, "results"], row: 0, column: "experience", at: `quests ${i} › results 0 › experience`, value: "42" })),
  stale: null,
  left: [],
  ...more,
});

let tabs = 0;

/** A flow on a fake backend that logs every call in order; `answer` is what each question gets. */
function rig(o: { answer?: boolean; typing?: Typing | null; edits?: number; refuse?: string } = {}) {
  const calls: string[] = [];
  const asked: string[] = [];
  const toasts: string[] = [];
  const shown: PairState[] = [];
  let edits = o.edits ?? 0;
  let stale: string | null = null;
  let draft: PairDraft = { ...NO_PAIR_DRAFT, typing: o.typing ?? null, edits };
  const api = {
    set: async (_: number, side: Side, path: Step[], text: string) => {
      calls.push(`set ${side} ${path.join("/")} ${text}`);
      return stateOf(++edits);
    },
    use: async (_: number, from: Side, path: Step[]) => {
      calls.push(`use ${from} ${path.join("/")}`);
      return stateOf(++edits);
    },
    save: async (): Promise<PairSaved> => {
      calls.push("save");
      if (o.refuse) {
        stale = o.refuse;
        throw new Error(o.refuse);
      }
      edits = 0;
      return { message: "Both saved.", kept: "kept", changes: null };
    },
    renew: async (_: number, keep: boolean) => {
      calls.push(`renew ${keep}`);
      if (!keep) edits = 0;
      stale = null;
      return stateOf(edits);
    },
  };
  const flow = pairFlow({
    key: `pair-test-${tabs++}`,
    api,
    pair: () => 1,
    draft: { get: () => draft, set: (d) => void (draft = d) },
    ask: async (c) => {
      calls.push(`ask ${c.title}`);
      asked.push(c.text);
      return o.answer ?? true;
    },
    toast: (_, text) => void toasts.push(text),
    shown: (s) => void shown.push(s),
    reopen: async () => {
      calls.push("reopen");
      return stateOf(edits, { stale });
    },
    saved: (r) => void calls.push(`saved ${r.message}`),
  });
  return { flow, calls, asked, toasts, shown, draft: () => draft };
}

const typing = (text = "New"): Typing => ({ side: "client", path: ["quests", 0, "name"], text, was: "Old" });
const words = { title: "Save both files?", text: "Both or neither." };

test("Save both asks before it saves, and a no saves nothing", async () => {
  const no = rig({ answer: false, edits: 1 });
  await no.flow.save(words);
  assert.deepEqual(no.calls, ["ask Save both files?"]);
  const yes = rig({ edits: 1 });
  await yes.flow.save(words);
  assert.deepEqual(yes.calls.slice(0, 3), ["ask Save both files?", "save", "saved Both saved."]);
});

test("a value being typed is kept as an edit before Save both asks", async () => {
  const r = rig({ typing: typing() });
  await r.flow.save(words);
  assert.deepEqual(r.calls.slice(0, 3), ["set client quests/0/name New", "ask Save both files?", "save"]);
  assert.equal(r.draft().typing, null);
});

test("a value being typed is kept before a Use and before another cell is picked", async () => {
  const r = rig({ typing: typing() });
  await r.flow.use("server", ["quests", 0, "name"]);
  assert.deepEqual(r.calls, ["set client quests/0/name New", "use server quests/0/name"]);
  const p = rig({ typing: typing() });
  await p.flow.pick({ row: 1, column: 2, path: ["quests", 1, "id"] });
  assert.deepEqual(p.calls, ["set client quests/0/name New"]);
  assert.deepEqual(p.draft().picked?.path, ["quests", 1, "id"]);
  assert.equal(p.draft().edits, 1);
});

test("an Enter and the blur after it keep one edit; an unchanged box none", async () => {
  const r = rig({ typing: typing() });
  await Promise.all([r.flow.commit(), r.flow.commit()]);
  assert.deepEqual(r.calls, ["set client quests/0/name New"]);
  const same = rig({ typing: typing("Old") });
  await same.flow.commit();
  assert.deepEqual(same.calls, []);
  assert.equal(same.draft().typing, null);
});

test("the close asks naming how many, the one being typed counted until its edit is in", async () => {
  assert.equal(pendingWords(0, null), null);
  assert.equal(pendingWords(2, null), "2 edits that are not saved");
  assert.equal(pendingWords(0, typing()), "1 edit that is not saved");
  assert.equal(pendingWords(0, typing("Old")), null);
  const r = rig({ typing: typing(), edits: 1 });
  const running = r.flow.commit();
  assert.equal(pendingWords(r.draft().edits, r.draft().typing), "2 edits that are not saved", "while its edit is on its way");
  await running;
  assert.equal(pendingWords(r.draft().edits, r.draft().typing), "2 edits that are not saved");
});

test("a refused save shows the edits kept, with the refusal", async () => {
  const why = "The server's NpcQuest.SData changed on disk since these tables were opened.";
  const r = rig({ edits: 2, refuse: why });
  await r.flow.save(words);
  assert.ok(r.toasts.some((t) => t.includes(why)), r.toasts.join("\n"));
  const last = r.shown.at(-1)!;
  assert.equal(last.stale, why);
  assert.equal(last.edits.length, 2);
});

test("dropping the edits asks first and names how many; applying them asks nothing", async () => {
  const no = rig({ edits: 3, answer: false });
  await no.flow.renew(false);
  assert.deepEqual(no.calls, ["ask Drop the edits?"]);
  assert.match(no.asked[0]!, /3 edits/);
  const yes = rig({ edits: 3 });
  await yes.flow.renew(false);
  assert.deepEqual(yes.calls, ["ask Drop the edits?", "renew false"]);
  const apply = rig({ edits: 3 });
  await apply.flow.renew(true);
  assert.deepEqual(apply.calls, ["renew true"]);
});

test("the Undo of a paired change asks with the server's file and its kept copy, and sends the choice", () => {
  const row: ChangeRow = { id: 4, kind: "replace", text: "Replace Data\\Npc\\NpcQuest.SData", lost: null, paired: { server: "C:\\Server\\Data\\NpcQuest.SData", kept: "C:\\places\\p\\kept\\t\\server\\NpcQuest.SData" } };
  const runs: (string | undefined)[] = [];
  const ask = pairedUndoAsk(row, (how) => void runs.push(how))!;
  assert.ok(ask, "it asks first");
  assert.match(ask.text, /C:\\Server\\Data\\NpcQuest\.SData/);
  assert.match(ask.text, /kept\\t\\server\\NpcQuest\.SData/);
  assert.equal(ask.yes, "Undo both");
  assert.equal(ask.also?.label, "Undo the client only");
  ask.onYes();
  ask.also!.onClick();
  assert.deepEqual(runs, ["both", "client"]);
  assert.equal(pairedUndoAsk({ ...row, paired: null }, () => {}), null);
});

test("the picked cell's values and its row are those of its own row, wherever the rows stand now", () => {
  const rows = [{ step: 4 }, { step: 7 }, { step: 9 }];
  const list = ["quests"];
  // Picked as the second row shown; found by its step.
  assert.equal(pickedRow(rows, list, { path: ["quests", 7, "name"] }), 1);
  // Its row left the rows shown (a filter, a value used that made both sides the same): the next row has its place,
  // and is not taken for it.
  assert.equal(pickedRow([{ step: 4 }, { step: 9 }], list, { path: ["quests", 7, "name"] }), -1);
  // The rows moved up one: it is found where it stands now.
  assert.equal(pickedRow([{ step: 7 }, { step: 9 }], list, { path: ["quests", 7, "name"] }), 0);
  // A whole row picked (no column step), a pick of another list, and a pick of the list itself.
  assert.equal(pickedRow(rows, list, { path: ["quests", 9] }), 2);
  assert.equal(pickedRow(rows, ["npcs"], { path: ["quests", 7, "name"] }), -1);
  assert.equal(pickedRow(rows, list, { path: ["quests"] }), -1);
  // The view asks it for the values it shows and for the row a whole-row Use takes, never the pick's old place.
  const view = readFileSync("src/features/legacy/PairView.tsx", "utf8");
  assert.match(view, /const pickedAt = picked && g \? pickedRow\(g\.rows, path, picked\) : -1;/);
  assert.match(view, /const rowPath = picked && pickedAt >= 0 \? \[\.\.\.path, g!\.rows\[pickedAt\]!\.step\] : null;/);
  assert.doesNotMatch(view, /rows\[picked\.row\]|server\[picked\.row\]|same\[picked\.row\]/);
});

test("a pair whose code page is a guess says so, since what is typed goes into two files in it", () => {
  assert.equal(pageGuess({ codePage: "EUC-KR", pageUnsure: false }), null);
  assert.equal(pageGuess({}), null, "an answer without the page says nothing");
  assert.equal(
    pageGuess({ codePage: "windows-1252", pageUnsure: true }),
    "Nothing settles the code page of this table, so both files are read and written as windows-1252. If names read wrong here, close this, open the client's table and choose its code page there first.",
  );
  assert.match(readFileSync("src/features/legacy/PairView.tsx", "utf8"), /\{pageGuess\(state\) && <p role="alert"/);
  // The studio's answer carries both with the pair's state.
  const pairs = readFileSync("src-tauri/src/legacy/pairs.rs", "utf8");
  assert.match(pairs, /code_page/);
  assert.match(pairs, /page_unsure/);
});
