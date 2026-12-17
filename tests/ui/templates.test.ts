import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { changeTemplates, readTemplates, STORED, templatesFor, withoutTemplate, withTemplate } from "../../src/features/table/templates.ts";

const t = (name: string, of = "ITEM:items", kind = 1) => ({ name, row: { of, kind, bytes: "AA==" } });

test("only the templates of this table and item type are offered", () => {
  const all = [t("Axe"), t("Bow", "ITEM:items", 3), t("Wave", "SKIL:skills", 0)];
  assert.deepEqual(templatesFor(all, "ITEM:items", [1]).map((x) => x.name), ["Axe"]);
  assert.deepEqual(templatesFor(all, "SKIL:skills", [0]).map((x) => x.name), ["Wave"]);
  assert.deepEqual(templatesFor(all, "MONS:monsters", [0]), []);
});

test("a name is used once for a table's type, and deleting takes only that one", () => {
  const all = withTemplate([t("Axe"), t("Axe", "ITEM:items", 3)], t("Ace"));
  assert.deepEqual(all.map((x) => x.name), ["Ace", "Axe", "Axe"]);
  assert.throws(() => withTemplate(all, t("Axe")), /already/);
  assert.throws(() => withTemplate(all, t("")), /name/);
  const left = withoutTemplate(all, t("Axe"));
  assert.deepEqual(left.map((x) => x.row.kind), [1, 3]);
  assert.deepEqual(withTemplate(left, t("Axe")).map((x) => x.row.kind).sort(), [1, 1, 3], "Undo gives it back");
  assert.ok(readFileSync("src/features/table/TemplatePick.tsx", "utf8").includes("withTemplate(now, gone)"));
});

test("a store that cannot be read is told and never written over", (context) => {
  const kept = new Map<string, string>();
  const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) },
  });
  context.after(() => (before ? Object.defineProperty(globalThis, "localStorage", before) : Reflect.deleteProperty(globalThis, "localStorage")));
  changeTemplates((all) => withTemplate(all, t("Axe")));
  assert.deepEqual(readTemplates(kept.get(STORED)!), [t("Axe")]);
  for (const broken of ["{", '{"a":1}', '[{"name":"x"}]']) {
    kept.set(STORED, broken);
    assert.throws(() => changeTemplates((all) => withTemplate(all, t("Axe"))));
    assert.equal(kept.get(STORED), broken);
  }
});
