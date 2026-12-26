import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { Get } from "../../src/features/record/form.ts";
import { formOf, subtitleOf } from "../../src/features/record/forms.ts";
import { guildForms, guildServiceWords } from "../../src/features/record/guildHouse.ts";

const row = (values: Record<string, string | number>): Get => (path) => (path.length === 1 && path[0]! in values ? String(values[path[0] as string]) : undefined);
const keys = (type: string) => guildForms[type]!(row({})).flatMap((g) => g.fields.map((f) => String((f.at[0] as string[])[0]))).sort();

/** The fields the built-in layout declares for the table `name` (tables/legacy_layout.rs). */
function declared(name: string): string[] {
  const layout = readFileSync("crates/studio-tables/src/tables/legacy_layout.rs", "utf8");
  const body = new RegExp(`table ${name} \\{([^}]*)\\}`).exec(layout);
  assert.ok(body, name);
  return [...body[1]!.matchAll(/(\w+)\s*:/g)].map((m) => m[1]!).sort();
}

test("every field the layout declares for a guild house's rows has a place in its form, and no other", () => {
  for (const type of ["GuildHousePrices", "GuildHouseService", "GuildHouseNpc"]) assert.deepEqual(keys(type), declared(type), type);
  assert.equal(declared("GuildHouseService").length, 11);
});

test("each form says whose names these are, and the record editor has the forms", () => {
  for (const type of Object.keys(guildForms)) {
    const form = formOf(type, row({}));
    assert.match(form[0]!.note ?? "", /public Parsec library.*game's own reader was not read/, type);
  }
});

test("a service level in one line: a named NPC type, its group when it has one, its level", () => {
  assert.equal(guildServiceWords(row({ kind: 2, group: 0, level: 3 })), "Gate keeper, level 3");
  assert.equal(guildServiceWords(row({ kind: 1, group: 4, level: 0 })), "Merchant, group 4, level 0");
  // A type GuildHouse.ini does not name keeps its number.
  assert.equal(guildServiceWords(row({ kind: 6, group: 0, level: 5 })), "NPC type 6, level 5");
  assert.equal(subtitleOf("GuildHouseService", row({ kind: 2, group: 0, level: 1 })), "Gate keeper, level 1");
});
