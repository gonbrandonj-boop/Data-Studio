// The window on one record's references (src/features/uses): what its lists may claim, what each state means, and what
// is asked before rows that other rows name are removed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { GAP_WHY, LEVEL, STATE, TARGET_NAME, byTable, impactSaid, notLookedAt, seenName, statesOf, usesSaid } from "../../src/features/uses/rules.ts";
import { changeSaid } from "../../src/features/uses/removal.ts";
import { menuFor, type MenuContext } from "../../src/features/table/menu.ts";
import type { Asked, Gap, Impact, ImpactHit, Line, LinkState, Seen } from "../../src/lib/legacy/graph.ts";

const seen = (target: Seen["target"], key: number, name: string | null = null, there = true): Seen => ({ target, key, name, there });
const line = (table: number, state: LinkState, holder: Seen | null, to: Seen): Line => ({ table, path: ["items", 3, "enchant"], key: "3", held: null, name: holder?.name ?? null, why: "", files: [], filesFound: 0, holder, to, state });
const table = (title: string) => ({ title, tableId: null, archiveId: 1, entry: 0, found: 0 });

test("an empty list is none only when every table was read and nothing is left out", () => {
  assert.equal(usesSaid(0, 0, true, true), "No row of this client names it. Every table was read and nothing is left out, so this is the whole answer.");
  assert.equal(usesSaid(0, 0, false, true), "No row of this client names it in what was read. That is not the whole answer: see what was not looked at.");
  assert.match(usesSaid(0, 0, false, false), /^It names no other record in what was read\. That is not the whole answer/);
  assert.equal(usesSaid(1, 1, true, true), "1 reference to it.");
  assert.equal(usesSaid(2_500, 200, false, true), "2,500 references to it. The first 200 are listed.");
  assert.equal(usesSaid(1, 1, true, false), "It names 1 other record.");
  assert.equal(usesSaid(3, 3, true, false), "It names 3 other records.");
  // Every state has a word and says what the word claims; none of them is a bare "none".
  const states: LinkState[] = ["found", "missing", "notIndexed", "namedOnly", "notConnected"];
  assert.deepEqual(Object.keys(STATE).sort(), [...states].sort());
  for (const s of states) assert.ok(STATE[s].word && STATE[s].says.length > 20, s);
  assert.equal(new Set(states.map((s) => STATE[s].word)).size, states.length);
  assert.notEqual(STATE.missing.tone, STATE.notIndexed.tone, "missing and unknown do not look alike");
  // The coverage document uses the same words.
  const doc = readFileSync("docs/DEPENDENCIES.md", "utf8").toLowerCase();
  for (const s of states) assert.ok(doc.includes(STATE[s].word), `docs/DEPENDENCIES.md explains "${STATE[s].word}"`);
});

test("a record is named by what it is, its number and its name; an item by its type and number", () => {
  assert.equal(seenName(seen("monster", 12, "Wolf")), "Monster 12 Wolf");
  assert.equal(seenName(seen("quest", 7)), "Quest 7");
  assert.equal(seenName(seen("npc", 65537, "Erina")), "NPC 1:1 Erina", "as Find and its own table show it");
  assert.equal(seenName(seen("item", (1 << 8) | 5, "Long Sword")), "Item 1:5 (1005) Long Sword");
  for (const name of Object.values(TARGET_NAME)) assert.ok(name);
});

test("what a change reaches is said with its levels, and never as the whole answer when it is not", () => {
  const base = { breaks: 0, follows: 0, records: 0, complete: true, cut: false };
  assert.equal(impactSaid(base), "No other row of this client names it, so the change reaches nothing here.");
  assert.equal(impactSaid({ ...base, complete: false }), "No other row names it in what was read. That is not the whole answer: see what was not looked at.");
  assert.equal(impactSaid({ ...base, breaks: 2, records: 2 }), "2 references would name the wrong record or none: 2 records reached.");
  assert.equal(impactSaid({ ...base, breaks: 1, follows: 4, records: 5 }, true), "1 reference would lead nowhere, and 4 references to the records that hold them follow: 5 records reached.");
  assert.match(impactSaid({ ...base, breaks: 1, records: 1, cut: true, complete: false }), /stopped at its limit.*not the whole answer/);
  assert.deepEqual([LEVEL.breaks.word, LEVEL.follows.word], ["breaks", "follows"]);
  assert.notEqual(LEVEL.breaks.tone, LEVEL.follows.tone);
});

test("lines are listed by their table, counted by their state, and what was not looked at is said", () => {
  const wolf = seen("monster", 12, "Wolf");
  const lines = [line(2, "found", wolf, seen("item", 261)), line(0, "missing", wolf, seen("item", 999, null, false)), line(2, "notIndexed", null, seen("quest", 4))];
  const tables = [table("Monster.SData"), table("Item.SData"), table("NpcQuest.SData")];
  assert.deepEqual(byTable(lines, tables).map((t) => [t.table.title, t.lines.length]), [["Monster.SData", 1], ["NpcQuest.SData", 2]]);
  assert.deepEqual(statesOf(lines), [["missing", 1], ["notIndexed", 1], ["found", 1]], "what is wrong comes first");
  assert.equal(notLookedAt([], []), null);
  assert.equal(notLookedAt([{ title: "Skill.SData", why: "it is not in the client" }], []), "Not looked at: 1 table could not be read");
  assert.equal(notLookedAt([], [{ about: "item", why: "server", what: "The monsters that drop it" }, { about: "item", why: "noRule", what: "Weapon skins" }]), "Not looked at: 2 kinds of reference are not followed");
  assert.match(notLookedAt([{ title: "a", why: "" }, { title: "b", why: "" }], [{ about: "item", why: "text", what: "x" }])!, /2 tables could not be read, and 1 kind of reference is not followed/);
  for (const why of ["noRule", "server", "text", "files"] as const) assert.ok(GAP_WHY[why]);
});

test("the window shows nothing of tables as they were, opens a row behind itself and remembers where the user was", () => {
  const read = readFileSync("src/features/uses/read.ts", "utf8");
  assert.match(read, /await ensureIndexed\(\[id\]\);\s+const a = await ask\(\);\s+if \(a\.found && isCurrent\(a\.indexed\)\) return a\.found;/);
  assert.match(read, /return null;/, "tables that keep changing answer nothing");
  const layer = readFileSync("src/features/uses/UsesLayer.tsx", "utf8");
  assert.match(layer, /close\(\);\s+window\.setTimeout\(\(\) => void jump\(\(\) => openLine\(table, line\)\)/);
  assert.match(layer, /<NotLookedAt unread=\{u\.unread\} gaps=\{u\.gaps\} \/>/, "under both lists");
  assert.match(layer, /<NotLookedAt unread=\{i\.unread\} gaps=\{i\.gaps\} \/>/, "and under what a change reaches");
  assert.match(layer, /usesSaid\(u\.intoFound, u\.into\.length, u\.complete, true\)/);
  assert.doesNotMatch(layer + readFileSync("src/features/uses/Compare.tsx", "utf8") + readFileSync("src/features/uses/ofRow.ts", "utf8"), /tableSet|tableRemoveRows|tableBatch|legacyStage/, "it reads only");
  assert.match(layer, /role="tablist"[\s\S]*role="tab" aria-selected=\{shown === t\}[\s\S]*role="tabpanel"/);
});

const hit = (level: "breaks" | "follows", holder: Seen | null): ImpactHit => ({ ...line(0, "found", holder, seen("item", 261)), depth: level === "breaks" ? 1 : 2, level, through: [] });

const impact = (over: Partial<Impact> = {}): Impact => ({ node: seen("item", 261), nodes: 1, tables: [], hits: [], breaks: 0, follows: 0, records: 0, cut: false, unread: [], gaps: [], complete: true, ...over });
const drops: Gap = { about: "item", why: "server", side: "namesIt", what: "Which monsters drop it: the drop lists are the server's." };
const asked = (over: Partial<Asked> = {}): Asked => ({ token: "t", archiveId: 1, op: "remove", known: true, gone: [seen("item", 261, "Sword")], goneCount: 1, kept: 0, now: null, taken: false, impact: impact(), gaps: [], ...over });

test("a record is taken away only after what names it, and what may, was said", () => {
  // No row names it, every table was read, but the drops cannot be read: said, not passed over.
  const gap = changeSaid(asked({ gaps: [drops] }), "Aurora", 1);
  assert.equal(gap.title, "What names this row is not all known");
  assert.equal(gap.text, "Item 1:5 (1005) Sword would be gone in Aurora.\n\nNo row that was read names it.\n\nThis cannot be checked from a client's tables, and may name it too:\n• Which monsters drop it: the drop lists are the server's.\n\nRemoving can be undone. The references are not changed.");
  assert.equal(gap.yes, "Remove the row");
  const unread = changeSaid(asked({ gone: [seen("quest", 4), seen("quest", 5)], goneCount: 2, impact: impact({ complete: false, unread: [{ title: "Skill.SData", why: "" }] }) }), "", 2);
  assert.equal(unread.title, "What names these rows is not all known");
  assert.match(unread.text, /^2 records would be gone: Quest 4, Quest 5\.\n\nNo row that was read names them\.\n\nA table of the client was not read \(Skill\.SData\): a row there may name them\./);
  assert.equal(unread.yes, "Remove the 2 rows");
  const one = changeSaid(asked({ impact: impact({ breaks: 2, hits: [hit("breaks", seen("monster", 12, "Wolf")), hit("breaks", seen("monster", 12, "Wolf"))] }) }), "Aurora", 1);
  assert.equal(one.title, "Other rows name this row");
  assert.match(one.text, /\n\n2 references would lead nowhere: Monster 12 Wolf\.\n\nRemoving can be undone\. The references are not changed\.$/);
  const holders = [1, 2, 3, 4, 5, 6].map((k) => hit("breaks", seen("quest", k)));
  const many = changeSaid(asked({ goneCount: 3, kept: 1, impact: impact({ breaks: 6, follows: 3, records: 8, hits: [...holders, hit("follows", seen("npc", 9))], unread: [{ title: "Skill.SData", why: "" }] }), gaps: [drops] }), "Aurora", 4);
  assert.equal(many.title, "Other rows name these rows");
  assert.match(many.text, /6 references would lead nowhere: Quest 1, Quest 2, Quest 3, Quest 4 and 2 more\. 3 more references follow through those; 8 records are reached in all\./);
  assert.match(many.text, /1 record of these rows stays: another row of the table has the same number, and what names it still finds that row\./);
  assert.match(many.text, /A table of the client was not read \(Skill\.SData\)/);
  // Another number: the old and the proposed record, and a number that is taken.
  const renumber = changeSaid(asked({ op: "renumber", now: seen("item", 265, null, true), taken: true, impact: impact({ breaks: 1, hits: [hit("breaks", seen("npc", 65537))] }) }), "Aurora", 1);
  assert.equal(renumber.title, "Other rows name this row's number");
  assert.match(renumber.text, /^Item 1:5 \(1005\) Sword would be Item 1:9 \(1009\) in Aurora\.\n\nA row of this client is that record already: two rows would have the same number\.\n\n1 reference would lead nowhere: NPC 1:1\./);
  assert.equal(renumber.yes, "Change the number");
  assert.match(renumber.text, /The change can be undone\. The references are not changed\.$/);
  // The index could not be read: nothing is claimed.
  const unknown = changeSaid(asked({ known: false, impact: null, gone: [], goneCount: 2 }), "Aurora", 2);
  assert.equal(unknown.title, "What names these rows is not known");
  assert.equal(unknown.text, "The tables in Aurora could not be read as they are now, so what names these rows is not known.\n\nRemoving can be undone.");
  assert.equal(unknown.yes, "Remove them anyway");

  // The backend decides whether there is a question; the window puts it and sends the edit again with the answer.
  const of = readFileSync("src/features/uses/ofRow.ts", "utf8");
  assert.match(of, /export const isImpact = \(e: unknown\): boolean => isCommandError\(e\) && e\.code === "impact";/);
  assert.match(of, /if \(!first \|\| first\.known\) return first;\s+try \{\s+await ensureIndexed\(\[first\.archiveId\]\);\s+\} catch \{\s+return first;/, "an index that cannot be read is asked about as not known");
  assert.match(of, /onYes: \(\) => answer\(asked\.token\), onNo: \(\) => answer\(null\), also \}/, "Cancel, a look, and the yes");
  assert.match(of, /mode: "impact" as const/);
  assert.match(of, /Nothing was removed\./, "a question that could not be read removes nothing");
  const acts = readFileSync("src/features/table/useTableActions.ts", "utf8");
  assert.match(acts, /if \(!isImpact\(e\)\) return askAboutGap\(e, tableId, rows\);\s+askBeforeRemoving\(tableId, path, rows, removeNow\);/);
  const cell = readFileSync("src/features/table/useCellEdit.ts", "utf8");
  assert.match(cell, /if \(!write && isImpact\(refused\)\) \{\s+const answer = await impactAnswer\(tableId, \{ op: "set", path: e\.path, text \}, 1\);\s+if \(answer === null\) throw Object\.assign\(new Error\("The number was not changed\."\), \{ saidByCaller: true \}\);\s+return await api\.tableSet\(tableId, e\.path, text, at, answer\);/);
  const api = readFileSync("src/lib/api.ts", "utf8");
  assert.match(api, /invoke<TableState>\("table_set", \{ tableId, path, text, impact, seen \}\)/);
  assert.match(api, /invoke<EditResult>\("table_remove_rows", \{ tableId, list, rows, impact, seen \}\)/);
});

test("a client's row offers what uses it, for one row", () => {
  const base: MenuContext = { editable: true, readOnlyReason: "", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: false };
  const labels = (c: MenuContext, target: "cell" | "row" | "range") => menuFor(target, c).items.map((i) => i.label);
  assert.ok(labels({ ...base, uses: true }, "row").includes("What uses it…"));
  assert.ok(labels({ ...base, uses: true }, "cell").includes("What uses it…"));
  assert.ok(!labels(base, "row").includes("What uses it…"), "a table of no client has none");
  assert.ok(!labels({ ...base, uses: true, oneRow: false }, "row").includes("What uses it…"));
  assert.ok(!labels({ ...base, uses: true }, "range").includes("What uses it…"));
});
