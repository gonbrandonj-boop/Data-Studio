// Find's commands are a list with ids, labels, other words, a scope and a reason when one cannot run
// (src/features/commandRules.ts): no button is guessed from what it says.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { COMMANDS, commandRank, matchCommands, type At } from "../../src/features/commandRules.ts";

const at = (over: Partial<At> = {}): At => ({ front: "table", client: true, clients: 1, unsaved: 1, details: true, besideWhy: null, two: true, ...over });
const byId = (id: string) => COMMANDS.find((c) => c.id === id)!;

test("every command has an id of its own, a label, other words, and a handler", () => {
  const ids = COMMANDS.map((c) => c.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(new Set(COMMANDS.map((c) => c.label)).size, COMMANDS.length, "two commands with one label would not say which");
  for (const c of COMMANDS) {
    assert.match(c.id, /^[a-z]+\.[a-z]+$/, c.id);
    assert.ok(c.label.length > 3 && c.synonyms.length > 0, c.id);
    assert.ok(["Studio", "View", "Table", "Client"].includes(c.scope), c.id);
  }
  // The handlers are typed by the ids, so one without a handler does not compile; each id is named there once.
  const run = readFileSync("src/features/commands.ts", "utf8");
  assert.match(run, /const RUN: Record<CommandId, \(\) => unknown> = \{/);
  for (const id of ids) assert.equal(run.split(`"${id}":`).length, 2, id);
});

test("a command is found by a word of its label first, then by the other words it is called by", () => {
  assert.deepEqual(matchCommands("compare", COMMANDS).map((c) => c.id), ["view.beside", "view.one"], "> compare: the label, then 'end compare'");
  assert.equal(matchCommands("dark", COMMANDS)[0]!.id, "view.theme");
  assert.equal(matchCommands("sql", COMMANDS)[0]!.id, "client.databases");
  assert.equal(matchCommands("unsaved", COMMANDS)[0]!.id, "review.changes");
  assert.equal(matchCommands("open cli", COMMANDS)[0]!.id, "open.client", "every word typed starts a word");
  assert.deepEqual(matchCommands("zzz", COMMANDS), []);
  assert.equal(matchCommands("", COMMANDS).length, COMMANDS.length, "> alone lists them all");
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "lay"), 0);
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "pan"), 1);
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "out"), null, "a word starts with it, it is not just somewhere inside");
});

test("a command that cannot run says why, in words, and one that can says nothing", () => {
  for (const c of COMMANDS) assert.equal(c.why(at()), null, c.id);
  assert.match(byId("review.changes").why(at({ unsaved: 0 }))!, /Nothing is changed/);
  assert.match(byId("view.problems").why(at({ front: "home" }))!, /bring one to the front/);
  assert.match(byId("view.details").why(at({ details: false }))!, /Nothing in front has details/);
  assert.equal(byId("view.beside").why(at({ besideWhy: "The window is too narrow" })), "The window is too narrow");
  assert.match(byId("view.one").why(at({ two: false }))!, /one area already/);
  assert.match(byId("client.server").why(at({ client: false, clients: 0 }))!, /Open a client first/);
  assert.match(byId("client.server").why(at({ client: false, clients: 3 }))!, /Several clients are open/);
});

test("no command writes or sends by itself, and Find guesses no button from what it says", () => {
  const run = readFileSync("src/features/commands.ts", "utf8");
  assert.doesNotMatch(run, /tableSave|tableSet|saveAll\(|legacyApply|invoke\(/, "what writes is reviewed where it is shown");
  assert.match(run, /if \(why\) return void useApp\.getState\(\)\.toast\("info", `\$\{c\.label\}: \$\{why\}`\);/, "asked again when it is chosen");
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /document\.querySelectorAll<HTMLButtonElement>\("button\[data-find\]"\)/, "only the buttons a page marks");
  assert.doesNotMatch(more, /querySelectorAll<HTMLButtonElement>\("button"\)/);
  assert.match(more, /offers\(saidBy\(b\), false, true\)/, "and never one that takes something away");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /if \(row\.off\) return setTold\(/, "choosing one that cannot run only says why");
  assert.doesNotMatch(find, /onMouseMove=\{\(\) => (?!setAt)/, "a highlight opens nothing");
});

test("Find asks the open clients for records by kind, shows why each was found, and reads names once behind it", () => {
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /api\.legacyFindRecords\(a\.id, kinds, keys\.map\(\(k\) => \[k\.target, k\.key\]\), named, read\)/);
  assert.match(more, /filter\(\(a\) => a\.client && /, "old clients only: their own tables name their records");
  assert.match(more, /why: WHY\[hit\.by\]/);
  assert.match(more, /id: several \? `\$\{id\} · \$\{a\.client\?\.name \|\| nameOf\(a\)\}` : id/, "with several clients open, each record says whose it is");
  assert.match(more, /where: \[a\.client\?\.name, a\.client\?\.profile\?\.name, a\.path\]/, "and, under the pointer, the episodes its format is of and its path");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /if \(!own\.late \|\| !live\) return;\s+const read = await more\.clientRecords\(scope, text, true\);/, "kept names first, then read once");
  assert.match(find, /if \(live\) setFound\(merged\(read\)\);/, "an answer for text typed over is dropped");
  const rust = readFileSync("src-tauri/src/legacy/find_records.rs", "utf8");
  assert.match(rust, /own\.read\(state\)\s+\} else \{\s+own\.now\(state\)/, "a search reads nothing unless asked to");
  assert.doesNotMatch(rust, /std::fs|File::create|write\(/, "nothing of a search is kept on the disk");
  assert.match(readFileSync("src-tauri/src/lib.rs", "utf8"), /legacy::find_records::legacy_find_records,/);
});
