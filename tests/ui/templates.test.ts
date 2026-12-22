import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { changeTemplates, MOST_BYTES, MOST_NAME, MOST_TEMPLATES, readTemplates, STORED, templatesFor, withoutTemplate, withTemplate, writeTemplates } from "../../src/features/table/templates.ts";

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
  assert.ok(readFileSync("src/features/table/TemplatePick.tsx", "utf8").includes("withTemplate(now, gone, true)"));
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
  assert.equal(JSON.parse(kept.get(STORED)!).version, 1, "kept with its version");
  for (const broken of ["{", '{"a":1}', '[{"name":"x"}]', "7", '{"version":2,"templates":[]}', '{"version":1,"templates":{}}', '{"version":1,"templates":[{"name":"x","row":{"of":"a","kind":1.5,"bytes":""}}]}']) {
    kept.set(STORED, broken);
    assert.throws(() => changeTemplates((all) => withTemplate(all, t("Axe"))));
    assert.equal(kept.get(STORED), broken);
  }
});

test("the plain list earlier versions kept is read, and the next change keeps it with a version", () => {
  const old = JSON.stringify([t("Axe"), t("Bow", "ITEM:items", 3)]);
  assert.deepEqual(readTemplates(old).map((x) => x.name), ["Axe", "Bow"]);
  const next = writeTemplates(withTemplate(readTemplates(old), t("Ace")));
  assert.deepEqual(JSON.parse(next), { version: 1, templates: [t("Ace"), t("Axe"), t("Bow", "ITEM:items", 3)] });
  assert.deepEqual(readTemplates(next), readTemplates(JSON.stringify([t("Ace"), t("Axe"), t("Bow", "ITEM:items", 3)])));
  assert.deepEqual(readTemplates(null), []);
  assert.throws(() => readTemplates('{"version":2,"templates":[]}'), /version 2.*left as they are/);
});

test("no more templates, no longer a name and no larger a row than the limits are kept", () => {
  const full = Array.from({ length: MOST_TEMPLATES }, (_, i) => t(`T${i}`));
  assert.throws(() => withTemplate(full, t("One more")), /200 templates are kept already/);
  assert.equal(withTemplate(full.slice(1), t("One more")).length, MOST_TEMPLATES);
  assert.throws(() => withTemplate([], t("n".repeat(MOST_NAME + 1))), /at most 80/);
  assert.equal(withTemplate([], t("n".repeat(MOST_NAME))).length, 1);
  assert.throws(() => withTemplate([], t("   ")), /name/);
  assert.throws(() => withTemplate([], { name: "Big", row: { of: "ITEM:items", kind: 1, bytes: "A".repeat(MOST_BYTES + 1) } }), /too large/);
  // More than the limit, kept by an earlier version: read whole, and one can still be deleted.
  const more = [...full, t("Extra"), t("Extra 2")];
  const read = readTemplates(JSON.stringify(more));
  assert.equal(read.length, MOST_TEMPLATES + 2);
  assert.throws(() => withTemplate(read, t("One more")), /delete one first/);
  const left = withoutTemplate(read, t("Extra"));
  assert.equal(left.length, MOST_TEMPLATES + 1);
  assert.equal(withTemplate(left, t("Extra"), true).length, MOST_TEMPLATES + 2, "Undo of a delete is never refused by the count");
  // Nor by a name or a row an earlier version kept past the limits; a name kept twice still is.
  const long = { name: "n".repeat(MOST_NAME + 20), row: { of: "ITEM:items", kind: 1, bytes: "A".repeat(MOST_BYTES + 1) } };
  assert.deepEqual(withTemplate([], long, true), [long]);
  assert.throws(() => withTemplate([long], long, true), /already/);
  assert.ok(readFileSync("src/features/table/TemplatePick.tsx", "utf8").includes("t.row.bytes === chosen.bytes"), "the chosen template is found by what it holds");
});
