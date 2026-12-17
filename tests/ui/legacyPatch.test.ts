import { test } from "node:test";
import assert from "node:assert/strict";
import { applyWhy, inNumberOrder, makeWhy, numberFrom, patchDialog, patchName, replacesText, SOURCES } from "../../src/features/legacy/patch.ts";
import { rootItems } from "../../src/features/legacy/setup.ts";
import type { PatchPlan, PatchView } from "../../src/lib/legacy/patchApi.ts";

const plan = (over: Partial<PatchPlan> = {}): PatchPlan => ({
  number: 56,
  versionIni: 55,
  last: null,
  since: "the index kept before the first save",
  files: ["Data\\a.dds"],
  count: 1,
  bytes: 4,
  deleted: [],
  deletedCount: 0,
  unsaved: 0,
  indexSha256: "ab",
  ...over,
});

const view = (name: string, number: number | null, replaces: (boolean | null)[] = []): PatchView => ({
  path: `D:\\patches\\${name}`,
  name,
  number,
  files: replaces.map((r, i) => ({ path: `Data\\${i}.dds`, size: 1, replaces: r })),
  bytes: replaces.length,
  deflated: false,
  token: name,
  indexSha256: null,
});

test("a patch is named ps and four digits, numbered 1 to 9999", () => {
  assert.equal(patchName(56), "ps0056.patch");
  assert.equal(patchName(187), "ps0187.patch");
  assert.equal(numberFrom(" 56 "), 56);
  assert.equal(numberFrom("9999"), 9999);
  for (const text of ["0", "10000", "", "5.5", "-1", "abc"]) assert.equal(numberFrom(text), null, text);
  assert.deepEqual(SOURCES.map((s) => s.source), ["client", "patch", "folder"]);
});

test("Make says what is missing: something to count from, a change, the earlier patch or folder, the number, the folder", () => {
  assert.match(makeWhy("client", null, null, null, "D:\\out", 56) ?? "", /being read/);
  assert.match(makeWhy("client", plan({ since: null }), null, null, "D:\\out", 56) ?? "", /from a folder/);
  assert.match(makeWhy("client", plan({ count: 0 }), null, null, "D:\\out", 56) ?? "", /Nothing changed/);
  assert.match(makeWhy("patch", plan(), null, null, "D:\\out", 56) ?? "", /earlier patch/);
  assert.match(makeWhy("patch", null, view("ps0055.patch", 55), null, "D:\\out", 56) ?? "", /being read/, "the earlier patch's changes come from the plan's index");
  assert.match(makeWhy("folder", null, null, null, "D:\\out", 56) ?? "", /folder to make the patch from/);
  assert.match(makeWhy("client", plan(), null, null, "D:\\out", null) ?? "", /number, 1 to 9999/);
  assert.match(makeWhy("client", plan(), null, null, null, 56) ?? "", /folder for the patch/);
  assert.equal(makeWhy("client", plan(), null, null, "D:\\out", 56), null);
  assert.equal(makeWhy("patch", plan({ count: 0 }), view("ps0055.patch", 55), null, "D:\\out", 56), null, "an earlier patch alone");
  assert.equal(makeWhy("folder", null, null, "D:\\files", "D:\\out", 7), null);
});

test("patches apply in number order, each needing a number and no two the same", () => {
  const order = inNumberOrder([view("ps0057.patch", 57), view("ps56.patch", 56), view("ps0100.patch", 100)]);
  assert.deepEqual(order.map((v) => v.name), ["ps56.patch", "ps0057.patch", "ps0100.patch"]);
  assert.match(applyWhy([]) ?? "", /Choose the patches/);
  assert.match(applyWhy([view("update.patch", null)]) ?? "", /update.patch is not named ps and a number/);
  assert.match(applyWhy([view("ps56.patch", 56), view("ps0056.patch", 56)]) ?? "", /Two patches are number 56/);
  assert.equal(applyWhy(order), null);
  assert.equal(replacesText(view("ps0056.patch", 56, [true, false, true])), "2 replace files the client has, 1 are new");
});

test("the Client root's menu opens Make patch, Open a patch and Apply patches, each on", () => {
  const items = rootItems("client", { server: null, connections: [] });
  const opened = items.filter((i) => patchDialog(i.action)).map((i) => [i.label, i.why, patchDialog(i.action)]);
  assert.deepEqual(opened, [
    ["Make patch…", null, "make"],
    ["Open a patch…", null, "open"],
    ["Apply patches…", null, "apply"],
  ]);
  assert.equal(patchDialog("build"), null);
});
