import assert from "node:assert/strict";
import test from "node:test";
import { holding, heldDoc, type Calls, type Where } from "../../src/features/record/heldDoc.ts";

/** Calls that note what was opened and closed; nothing is in use. */
function calls(tableId: number) {
  const opened: number[] = [], closed: number[] = [];
  const c: Calls = { open: async () => (opened.push(tableId), tableId), inUse: async () => false, close: async (id) => void closed.push(id) };
  return { c, opened, closed };
}
const where = (archiveId: number): Where => ({ archiveId, entry: 7 });
/** Lets the promises answered so far run their next steps. */
const settle = () => new Promise((done) => setTimeout(done, 0));

test("a lookup that answers after the editor went takes no holder and opens nothing", async () => {
  const { c, opened, closed } = calls(8);
  const docs = heldDoc(c);
  let answer!: (w: Where) => void;
  let live = true;
  const got = docs.get(() => new Promise<Where>((done) => (answer = done)), () => live);
  // Escape while the lookup runs.
  live = false;
  docs.giveBack();
  answer(where(1));
  assert.equal(await got, null);
  await settle();
  assert.equal(holding(where(1)), 0);
  assert.deepEqual([opened, closed], [[], []]);
});

test("the document is given back when the editor goes; one in a tab is kept", async () => {
  const used = calls(9);
  const docs = heldDoc(used.c);
  assert.equal((await docs.get(async () => where(2), () => true))?.tableId, 9);
  assert.equal(holding(where(2)), 1);
  docs.giveBack();
  await settle();
  assert.deepEqual(used.closed, [9]);
  assert.equal(holding(where(2)), 0);

  const inTab = calls(10);
  const kept = heldDoc(inTab.c);
  await kept.get(async () => where(3), () => true);
  kept.keep();
  kept.giveBack();
  await settle();
  assert.deepEqual(inTab.closed, []);
});

test("a document opened from a file on disk is held by its file, never by another file's holder", async () => {
  const opened: (string | undefined)[] = [];
  const c: Calls = { open: async (_a, _e, file) => (opened.push(file), opened.length + 20), inUse: async () => false, close: async () => undefined };
  const items = (file: string): Where => ({ archiveId: 0, entry: 0, file });
  const a = heldDoc(c), b = heldDoc(c);
  const one = await a.get(async () => items("C:\v68\data\Item\Item.SData"), () => true);
  const two = await b.get(async () => items("C:\v70\data\Item\Item.SData"), () => true);
  assert.deepEqual(opened, ["C:\v68\data\Item\Item.SData", "C:\v70\data\Item\Item.SData"]);
  assert.notEqual(one?.tableId, two?.tableId);
  assert.equal(holding(items("C:\v68\data\Item\Item.SData")), 1);
  assert.equal(holding(items("C:\v70\data\Item\Item.SData")), 1);
  a.giveBack();
  b.giveBack();
  await settle();
  assert.equal(holding(items("C:\v68\data\Item\Item.SData")), 0);
});
