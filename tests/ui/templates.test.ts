import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { putLine, putWhy, usedWarning } from "../../src/features/table/putTemplateRules.ts";
import { changeTemplates, chosenAt, MOST_BYTES, MOST_NAME, MOST_TEMPLATES, readTemplates, renamedTemplate, STORED, templatesFor, withoutTemplate, withTemplate, writeTemplates } from "../../src/features/table/templates.ts";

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

test("of two templates that hold the same row, the one picked by name is the one renamed or deleted", () => {
  const shown = [t("Axe"), t("Blade"), t("Bow", "ITEM:items", 3)];
  const row = shown[1]!.row;
  // Both Axe and Blade hold this row: by the row alone it would be Axe, the first.
  assert.equal(chosenAt(shown, row, "Blade"), 1);
  assert.equal(chosenAt(shown, row, "Axe"), 0);
  // A row chosen with no name picked, or under a name no longer kept, is the first that holds it.
  assert.equal(chosenAt(shown, row, null), 0);
  assert.equal(chosenAt(shown, row, "Gone"), 0);
  // A name picked for another row is not this row's template.
  assert.equal(chosenAt(shown, shown[2]!.row, "Blade"), 2);
  assert.equal(chosenAt(shown, null, "Blade"), -1);
  assert.equal(chosenAt(shown, { of: "ITEM:items", kind: 1, bytes: "BB==" }, "Blade"), -1);
  const page = readFileSync(new URL("../../src/features/table/TemplatePick.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("chosenAt(shown, chosen, picked)") && page.includes("setPicked(shown[Number(e.target.value)]?.name ?? null)"));
});

test("a template is renamed in place: the row it holds stays, and a refusal leaves every template as it was", () => {
  const all = [t("Axe"), t("Axe", "ITEM:items", 3), t("Bow")];
  const next = renamedTemplate(all, t("Axe"), "  Great axe ");
  assert.deepEqual(next.map((x) => [x.name, x.row.kind]), [["Axe", 3], ["Bow", 1], ["Great axe", 1]], "trimmed, sorted, the other type's Axe untouched");
  assert.equal(next.find((x) => x.name === "Great axe")!.row, all[0]!.row, "the same row");
  assert.deepEqual(all.map((x) => x.name), ["Axe", "Axe", "Bow"], "the list given is not changed");
  assert.equal(renamedTemplate(all, t("Axe"), "Axe"), all, "the same name changes nothing");
  assert.throws(() => renamedTemplate(all, t("Axe"), "Bow"), /already/, "its table's type has that name");
  assert.deepEqual(renamedTemplate(all, t("Axe", "ITEM:items", 3), "Bow").map((x) => `${x.name} ${x.row.kind}`).sort(), ["Axe 1", "Bow 1", "Bow 3"], "another type may have it");
  assert.throws(() => renamedTemplate(all, t("Axe"), "   "), /name/);
  assert.throws(() => renamedTemplate(all, t("Axe"), "x".repeat(MOST_NAME + 1)), /at most/);
  assert.throws(() => renamedTemplate(all, t("Gone"), "Here"), /no longer kept/);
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
  assert.ok(readFileSync("src/features/table/templates.ts", "utf8").includes("t.row.bytes === chosen.bytes"), "the chosen template is found by what it holds");
});

test("Put a template here says why it cannot write yet, what the write comes to, and warns of a row that has a name", () => {
  assert.match(putWhy(false, "", 0)!, /No template fits this row/);
  assert.equal(putWhy(false, "Blade", 2), "Choose a template");
  assert.equal(putWhy(true, "  ", 2), "Give the item a name");
  assert.equal(putWhy(true, "Blade", 2), null);
  assert.match(putLine({ changes: [], copied: 40 }, "1:7 ???007"), /nothing would change/);
  const change = { column: "level", inside: null, before: "1", after: "5" };
  assert.match(putLine({ changes: [change], copied: 39 }, "1:7 ???007"), /^1 value of 1:7 \?\?\?007 would be replaced; 39 stay as they are\. Its type and id stay its own\. One Undo takes it back$/);
  assert.match(putLine({ changes: [change, change], copied: 38 }, "x"), /^2 values of x/);
  assert.equal(usedWarning("1:7 ???007", true), null);
  assert.match(usedWarning("1:1 Short Sword", false)!, /may be an item the game uses/);
  // The dialog reads what would change before it offers the write, and sends the row as the page saw it.
  const page = readFileSync("src/features/table/PutTemplate.tsx", "utf8");
  assert.match(page, /disabled=\{busy \|\| !preview \|\| preview\.changes\.length === 0\}/);
  assert.equal(page.match(/seenAt\(read\.view\)/g)?.length, 2);
  const rust = readFileSync("src-tauri/src/commands/template_over.rs", "utf8");
  assert.equal(rust.match(/with_edit\(state, table_id, \|doc\| \{\s+rows_still\(doc, Some\(seen\), Named::Rows\)\?;/g)?.length, 2, "both by the door of an edit, on the read the page saw");
});
