import assert from "node:assert/strict";
import { test } from "node:test";
import type { GridView, Identity } from "../../src/lib/api.ts";
import { askFor, dropPin, pinnedRow, putPin, readPins, savePins, type Pin } from "../../src/lib/pins.ts";

const table = (name: string, over: Partial<Pin> = {}): Pin => ({ kind: "archive", home: "C:\\p", file: `data\\${name}.sdata`, record: null, name, sub: "", ...over });

test("pins are never pushed out, and one pinned again keeps its place", () => {
  const many = Array.from({ length: 200 }, (_, i) => table(`t${i}`)).reduce(putPin, []);
  assert.equal(many.length, 200);
  const again = putPin(many, table("t0", { name: "New name" }));
  assert.equal(again.length, 200);
  assert.equal(again[0]!.name, "New name");
  assert.equal(readPins(JSON.stringify(many)).length, 200);
});

test("a table and a record in it are two pins; each can be removed", () => {
  const record = table("item", { record: { list: "items", field: "key", key: "257" } });
  const both = putPin(putPin([], table("item")), record);
  assert.equal(both.length, 2);
  assert.deepEqual(dropPin(both, table("item")), [record]);
});
test("a pin that did not open keeps what went wrong, and a broken store reads as no pins", () => {
  const gone = table("a", { problem: "Not found" });
  assert.deepEqual(readPins(JSON.stringify([gone])), [gone]);
  for (const text of [null, "", "{", "{}", '[1,null,{"kind":"x"}]', JSON.stringify([table("a", { record: { list: "l", field: null, key: "x" } })])]) assert.deepEqual(readPins(text), []);
});

const store = (text: string | null) => {
  const kept = new Map(text === null ? [] : [["studio.pins", text]]);
  return { kept, getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
};

test("pins a newer studio made are written back, with what it added to the ones this studio knows", () => {
  const newer = { kind: "cloud", home: "h", where: [1] };
  const known = { ...table("a"), color: "red" };
  const s = store(JSON.stringify([newer, known, 7]));
  savePins(putPin(readPins(s.getItem("studio.pins")), table("b")), s);
  assert.deepEqual(JSON.parse(s.kept.get("studio.pins")!), [known, table("b"), newer, 7]);
  savePins([], s);
  assert.deepEqual(JSON.parse(s.kept.get("studio.pins")!), [newer, 7]);
});

test("a text that is no list of pins is kept under another name before it is written over", () => {
  const s = store('{"version":2}');
  savePins([table("a")], s);
  s.kept.set("studio.pins", "[{");
  savePins([table("b")], s);
  assert.deepEqual([...s.kept], [["studio.pins", JSON.stringify([table("b")])], ["studio.pins.unread1", '{"version":2}'], ["studio.pins.unread2", "[{"]]);
  const full = { getItem: (k: string) => (k === "studio.pins" ? "[{" : null), setItem: () => { throw new Error("full"); } };
  assert.throws(() => savePins([], full), /full/);
});

const view = (identity: Identity, rows: [index: number, key: string, name: string][], matched = rows.length) =>
  ({ identity, columns: [{ key: "id" }], matched, rows: rows.map(([index, key, name]) => ({ index, name, label: String(index), cells: [{ text: key }] })) }) as unknown as GridView;
const PLACED: Identity = { by: "position" };
const KEYED: Identity = { by: "uniqueKey", field: "id" };
const at = (found: ReturnType<typeof pinnedRow>) => (typeof found === "string" ? found : found.index);

test("a record pinned by its place opens when its name is still there, also when others have the name", () => {
  const wolf = { list: "l", field: null, key: "12" };
  assert.equal(askFor(wolf, 'Old "Wolf", grey'), '"Old ""Wolf"", grey"');
  assert.equal(at(pinnedRow(wolf, "Wolf", view(PLACED, [[3, "", "Wolf pup"], [12, "", "Wolf"]]))), 12);
  assert.equal(at(pinnedRow(wolf, "Wolf", view(PLACED, [[3, "", "Wolf"], [12, "", "Wolf"]]))), 12);
  assert.equal(at(pinnedRow(wolf, "Wolf", view(PLACED, [[3, "", "Wolf"], [13, "", "Wolf"]]))), "unsure");
  assert.equal(at(pinnedRow(wolf, "Wolf", view(PLACED, [[3, "", "Wolf"]], 5000))), "unsure", "not every row was looked at");
  assert.equal(at(pinnedRow(wolf, "Wolf", view(PLACED, [[13, "", "Wolf"]]))), "gone");
  assert.equal(at(pinnedRow(wolf, "Wolf", view(KEYED, [[12, "12", "Wolf"]]))), "gone", "the rows have keys now");
});

test("a record pinned by its key opens under another name, but not when several have the key and none the name", () => {
  const axe = { list: "l", field: "id", key: "769" };
  assert.equal(askFor(axe, "Axe"), "id=769");
  assert.equal(at(pinnedRow(axe, "Axe", view(KEYED, [[5, "769", "Sword"]]))), 5);
  assert.equal(at(pinnedRow(axe, "Axe", view(KEYED, [[5, "769", "Copy"], [9, "769", "Axe"]]))), 9);
  assert.equal(at(pinnedRow(axe, "Axe", view(KEYED, [[5, "769", "Copy"], [9, "769", "Other"]]))), "unsure");
  assert.equal(at(pinnedRow(axe, "Axe", view(KEYED, [[5, "770", "Axe"]]))), "gone");
});
