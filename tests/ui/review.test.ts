// Review changes (features/review) and Quick edit's own fields (components/quickFields.ts): the rules, with no Tauri.
import assert from "node:assert/strict";
import { test } from "node:test";
import { afterSent, draftEdits, draftsFromKept, editId, editWords, extraOf, keptWords, serverColumns, waitingWords, withDraft } from "../../src/features/review/serverDrafts.ts";
import type { GridView, RowView, TableChange } from "../../src/lib/api.ts";
import type { Beside } from "../../src/lib/legacy/dbApi.ts";
import { addsOf, applyOf, applyWhy, applyWords, changeId, clientSide, dbSide, fileSide, issuesOf, missingRows, modelShown, linkLost, pairOf, planWords, restWords, rowsOf, serverWords, tick, withModel } from "../../src/features/review/rules.ts";
import { findFields, kindFilter, quickFields, rowKey } from "../../src/components/quickFields.ts";

const change = (row: number, field: string, was: string, now: string, kind: TableChange["kind"] = "cell"): TableChange => ({
  kind, path: kind === "cell" ? ["items", row, field] : ["items", row], list: ["items"], row, id: `${1001 + row}`, idWas: null, key: null, name: "Sword", typeName: "Item", field, partOf: null, itemType: 1, was, now,
});
const level = change(0, "required_level", "11", "70");
const other = change(1, "required_level", "30", "40");
const beside: Beside = {
  table: "Items",
  differences: [
    { key: "1001", name: "Sword", row: 0, column: "Reqlevel", grid: "required_level", client: "70", database: "11", noImport: null, noWrite: null },
    { key: "1002", name: "Axe", row: 1, column: "Reqlevel", grid: "required_level", client: "40", database: "30", noImport: null, noWrite: null },
  ],
  paired: ["required_level", "name"],
  columns: ["Reqlevel", "ItemName"],
  missing: [4],
  adds: [],
  unpaired: ["Bonus", "Note"],
};
const sidesOf = (changes: TableChange[], read: Beside | null = beside) => new Map(changes.map((c) => [changeId(c), dbSide(c, "ITEM", read, "no database is connected")]));

test("a change is held against the database's own column, with the value there", () => {
  const side = dbSide(level, "ITEM", beside, "");
  assert.deepEqual(side, { kind: "write", pick: { key: "1001", column: "Reqlevel", client: "70", database: "11" }, column: "Reqlevel", value: "11" });
  assert.equal(dbSide(change(0, "name", "a", "b"), "ITEM", beside, "").kind, "same", "compared, and it does not differ");
  assert.match((dbSide(change(0, "model", "1", "2"), "ITEM", beside, "") as { why: string }).why, /no column for this field/);
  assert.match((dbSide(change(4, "required_level", "1", "2"), "ITEM", beside, "") as { why: string }).why, /no row for this record/);
  assert.match((dbSide(change(0, "", "", "", "added"), "ITEM", beside, "") as { why: string }).why, /has a row with this key already/);
  assert.match((dbSide(change(0, "", "", "", "removed"), "ITEM", beside, "") as { why: string }).why, /never removes a row/);
  const inside = { ...level, list: ["items", 0, "levels"], path: ["items", 0, "levels", 1, "damage"], field: "damage" };
  assert.equal(dbSide(inside, "SKIL", beside, "").kind, "none", "a value inside the row is never sent as the row's");
  assert.deepEqual(rowsOf([level, other, other, inside]), [0, 1]);
});

test("with no database its value is unknown, never made up, and the client can be staged alone", () => {
  assert.deepEqual(dbSide(level, "ITEM", null, "no database is connected"), { kind: "unknown", why: "no database is connected" });
  const a = applyOf([level, other], new Set([changeId(level)]), sidesOf([level, other], null), { client: true, database: true });
  assert.deepEqual(a, { keep: [["cell", ["items", 0, "required_level"]]], picks: [], file: [] });
  assert.equal(applyWords(a), "Stage 1 client edit");
  assert.equal(applyWhy(a, { client: true, database: false }, { ticked: 1, stale: false, reading: true, plan: false, writing: false, database: "" }), null);
});

test("only the ticked change goes, to the chosen targets only", () => {
  const changes = [level, other], sides = sidesOf(changes), one = new Set([changeId(level)]);
  const both = applyOf(changes, one, sides, { client: true, database: true });
  assert.equal(both.keep.length, 1);
  assert.deepEqual(both.picks.map((p) => p.key), ["1001"]);
  assert.deepEqual(clientSide(7, both), { kind: "picked", only: { seen: 7, keep: [["cell", ["items", 0, "required_level"]]] } });
  assert.equal(applyWords(applyOf(changes, new Set(changes.map(changeId)), sides, { client: true, database: true })), "Apply 2 selected changes");
  const alone = applyOf(changes, one, sides, { client: false, database: true });
  assert.deepEqual(clientSide(7, alone), { kind: "left" });
  assert.equal(applyWords(alone), "Save 1 value to the database");
  assert.equal(restWords(2, both), "1 other change stays in the table, unsaved");
  assert.equal(restWords(2, alone), "The client's file is not touched: 2 changes stay in the table, unsaved");
});

test("the button says why it waits", () => {
  const a = applyOf([level], new Set([changeId(level)]), sidesOf([level]), { client: true, database: true });
  const to = { client: true, database: true }, ok = { ticked: 1, stale: false, reading: false, plan: true, writing: true, database: "PS_GameDefs" };
  assert.equal(applyWhy(a, to, ok), null);
  assert.match(applyWhy(a, to, { ...ok, writing: false })!, /PS_GameDefs is read only/);
  assert.match(applyWhy(a, to, { ...ok, plan: false })!, /statements/);
  assert.match(applyWhy(a, to, { ...ok, stale: true })!, /Reading/);
  const early = applyOf([level], new Set([changeId(level)]), sidesOf([level], null), to);
  assert.match(applyWhy(early, to, { ...ok, reading: true })!, /Reading the database/, "never the client alone while the database is ticked");
  assert.match(applyWhy(a, { client: false, database: false }, ok)!, /Choose where/);
  assert.match(applyWhy({ keep: [], picks: [], file: [] }, to, { ...ok, ticked: 0 })!, /Tick a change/);
});

test("an item's two names are ticked together, and a row added goes with any client save", () => {
  const name = change(0, "name", "Sword", "O'Brien"), text = change(0, "name_text", "Sword", "O'Brien"), added = change(9, "", "", "", "added");
  const changes = [name, text, level, added];
  const off = tick(changes, new Set(changes.map(changeId)), name, false);
  assert.deepEqual([...off], [level, added].map(changeId));
  assert.deepEqual([...tick(changes, off, text, true)].sort(), changes.map(changeId).sort());
  const a = applyOf(changes, new Set([changeId(level)]), sidesOf(changes), { client: true, database: false });
  assert.deepEqual(a.keep.map(([kind]) => kind), ["cell", "added"]);
});

test("the server's own file is named only where there is one", () => {
  assert.equal(pairOf("NPCQ", "Npc\\NpcQuest.SData"), "NpcQuest");
  assert.equal(pairOf("KILL", "data\\Character\\KillStatus.SData"), "KillStatus");
  assert.equal(pairOf("ITEM", "Item\\Item.SData"), null);
  assert.match(serverWords("ITEM", null, true), /No separate server file.*Items/);
  assert.match(serverWords("NPCQ", "NpcQuest", false), /No server folder is linked/);
  assert.match(serverWords("SETI", null, true), /No server file is known/);
});

test("the server's own file takes the ticked values, with the client or alone", () => {
  const quest = (row: number, now: string): TableChange => ({ ...change(row, "experience", "5", now), path: ["quests", row, "results", 0, "experience"], list: ["quests", row, "results"] });
  const a = quest(0, "777"), b = quest(1, "12345"), changes = [a, b];
  const file = { kind: "NpcQuest" as const, name: "NpcQuest.SData", seen: "ab", values: [{ path: a.path, server: "5", same: false }, { path: b.path, server: "12345", same: true }], refused: null };
  assert.deepEqual(fileSide(a, file, ""), { kind: "write", value: "5" });
  assert.deepEqual(fileSide(b, file, ""), { kind: "same" });
  assert.deepEqual(fileSide(a, null, "reading it"), { kind: "unknown", why: "reading it" });
  assert.match((fileSide(a, { ...file, refused: "A row was added" }, "") as { why: string }).why, /row was added/);
  const files = new Map(changes.map((c) => [changeId(c), fileSide(c, file, "")])), none = new Map(), one = new Set([changeId(a)]);
  const both = applyOf(changes, one, none, { client: true, database: false, file: true }, files);
  assert.deepEqual([both.keep, both.file], [[["cell", a.path]], [["cell", a.path]]]);
  assert.equal(applyWords(both), "Save 1 change to the client and the server's file");
  assert.equal(restWords(2, both), "1 other change stays in the table, unsaved");
  const alone = applyOf(changes, one, none, { client: false, database: false, file: true }, files);
  assert.deepEqual([alone.keep, alone.file.length], [[], 1]);
  assert.equal(applyWords(alone), "Save 1 value to the server's file");
  assert.equal(restWords(2, alone), "The client's file is not touched: 2 changes stay in the table, unsaved");
  const ok = { ticked: 1, stale: false, reading: false, plan: false, writing: false, database: "" };
  assert.equal(applyWhy(alone, { client: false, database: false, file: true }, ok), null);
  assert.match(applyWhy(alone, { client: false, database: false, file: true }, { ...ok, readingFile: true })!, /Reading the server's file/);
  const unread = applyOf(changes, one, none, { client: true, database: false, file: true }, new Map([[changeId(a), fileSide(a, null, "")]]));
  assert.match(applyWhy(unread, { client: true, database: false, file: true }, ok)!, /takes none/, "never the client alone while the server's file is ticked");
  assert.equal(applyOf(changes, one, none, { client: true, database: false }, files).file.length, 0, "not ticked, not written");
  // The file and the database in one press would save one of them only.
  assert.match(applyWhy({ ...both, more: 1 }, { client: true, database: true, file: true }, { ...ok, plan: true, writing: true })!, /one after the other/);
});

test("a monster's server-only values wait as a draft, and go with the save", () => {
  const monster = { mob: 7, columns: [{ name: "MobID" }, { name: "HP" }, { name: "Exp" }, { name: "Money1" }, { name: "AI" }].map((c) => ({ ...c, ty: "int", identity: false })) as never, values: ["7", "100", "5", null, "1"], drops: [{ place: 1, grade: "5", rate: "100" }, { place: 2, grade: null, rate: null }] };
  assert.deepEqual(serverColumns(monster, ["hp"], "").map((c) => c.name), ["Exp", "Money1"], "what the client has no column for, the ones changed most");
  assert.deepEqual(serverColumns(monster, ["hp"], "a").map((c) => c.name), ["AI"], "a search finds the others, never MobID or a paired one");
  const draft = { mob: 7, name: "Wolf", monster, typed: { Exp: "150", AI: "1" }, drops: { 2: { grade: "6", rate: "" } } };
  const edits = draftEdits(draft);
  assert.deepEqual(edits, [{ kind: "value", column: "Exp", value: "150" }, { kind: "drop", place: 2, grade: "6", rate: "0" }]);
  assert.deepEqual(edits.map((e) => editWords(draft, e)), [{ what: "Exp", was: "5", now: "150" }, { what: "Drop place 2", was: "no row", now: "grade 6, rate 0" }]);
  const drafts = withDraft({}, 3, draft);
  assert.equal(waitingWords(drafts[3]), "2 values typed for the server's database are not saved");
  assert.deepEqual(extraOf(drafts[3], new Set([editId(7, edits[1]!)])), [{ mob: 7, edits: [edits[0]] }]);
  const after = afterSent(draft, [edits[0]!]);
  assert.deepEqual(draftEdits(after), [edits[1]], "what was sent is typed no more; the rest still waits");
  assert.deepEqual(withDraft(drafts, 3, afterSent(after, [edits[1]!])), {}, "nothing left: no draft, no mark");
  const a = { keep: [], picks: [], file: [], more: 2 };
  assert.equal(applyWords(a), "Save 2 values to the database");
  assert.equal(applyWords({ ...a, keep: [["cell", ["monsters", 0, "hp"]]] }), "Apply 3 selected changes");
  assert.equal(restWords(0, a), "");
});

test("the checks shown are of the changed rows, errors first", () => {
  const issues = [
    { severity: "warning" as const, message: "w", path: ["items", 0, "model"] },
    { severity: "error" as const, message: "elsewhere", path: ["items", 3, "model"] },
    { severity: "error" as const, message: "e", path: ["items", 0, "required_level"] },
  ];
  assert.deepEqual(issuesOf(issues, [level]).map((i) => i.message), ["e", "w"]);
});

test("Quick edit shows the values one line can hold, the ones people change most first, never the row's own number", () => {
  const column = (key: string, more: object = {}) => ({ key, step: key, ty: "", kind: "integer", editable: true, note: "", fixedLen: null, ...more });
  const cell = (text: string, more: object = {}) => ({ text, kind: "integer", absent: false, editable: true, ...more });
  const view = {
    typeName: "Item", identity: { by: "uniqueKey", field: "key" }, protectedFields: ["key"],
    columns: [column("key"), column("type", { partOf: "key" }), column("unknown_1c"), column("attack", { title: "Attack", place: 3 }), column("required_level", { title: "Required level" }), column("levels", { kind: "list" }), column("gone", { title: "Gone" }), column("name", { kind: "codePage", title: "Name" })],
  } as unknown as GridView;
  const row = { index: 0, step: 0, label: "", cells: [cell("259"), cell("1"), cell("0"), cell("12"), cell("11"), cell("2"), cell("", { absent: true }), cell("Sword")] } as unknown as RowView;
  const fields = quickFields(view, row);
  assert.deepEqual(fields.map((f) => f.key), ["name", "required_level", "attack", "unknown_1c"]);
  const mob = { ...view, typeName: "Monster", columns: [column("key"), column("hp", { title: "HP" }), column("text", { kind: "codePage", title: "Name" })] } as unknown as GridView;
  assert.deepEqual(quickFields(mob, row).map((f) => f.title), ["Name", "HP"], "a name first, whatever its column is called");
  assert.deepEqual(findFields(fields, "req level").map((f) => f.key), ["required_level"]);
  assert.equal(findFields(fields, " ").length, 4);
  assert.equal(kindFilter(view, row), "key@256..511");
  assert.equal(rowKey(view, row), 259);
});

test("a record the database lacks is added only when asked, like the row it was copied from or the one typed", () => {
  const added = change(2, "", "", "", "added"), edited = change(4, "required_level", "1", "2");
  const read: Beside = { ...beside, missing: [2, 4], adds: [{ row: 2, key: "1003", like: "1001" }, { row: 4, key: "1005", like: null }] };
  assert.match((dbSide(added, "ITEM", read, "") as { why: string }).why, /has no row for it: it can be added, below/);
  assert.match((dbSide(edited, "ITEM", read, "") as { why: string }).why, /has no row for this record: it can be added, below/);
  assert.deepEqual(rowsOf([added, level]), [2, 0], "an added row's database row is read too");
  assert.deepEqual(dbSide(added, "ITEM", null, "reading it"), { kind: "unknown", why: "reading it" });
  const inside = { ...added, list: ["skills", 0, "levels"], path: ["skills", 0, "levels", 3] };
  assert.equal(dbSide(inside, "SKIL", read, "").kind, "none", "a level added inside a skill is not a row of its own here");

  // A new row and a row written over (its values changed) are both records the database has no row for; once each.
  const removed = change(2, "", "", "", "removed");
  const missing = missingRows([added, edited, { ...edited, field: "name" }, level, removed], read);
  assert.deepEqual(missing, [{ row: 2, name: "Sword", adds: [{ key: "1003", like: "1001" }] }, { row: 4, name: "Sword", adds: [{ key: "1005", like: null }] }]);
  assert.deepEqual(missingRows([added], null), [], "not read: nothing is offered");
  assert.deepEqual(missingRows([{ ...added, name: " " }], read)[0]!.name, "row 1003");

  assert.deepEqual(addsOf(missing, new Set(), {}, "ITEM"), [], "not ticked: no row is added");
  assert.deepEqual(addsOf(missing, new Set([2]), {}, "ITEM"), [{ key: "1003", like: "1001" }]);
  assert.deepEqual(addsOf(missing, new Set([2, 4]), { 2: " 1002 " }, "ITEM"), [{ key: "1003", like: "1002" }, { key: "1005", like: null }]);
  assert.deepEqual(addsOf(missing, new Set([2]), { 2: "" }, "ITEM"), [{ key: "1003", like: null }], "emptied: no model");
  assert.equal(modelShown([{ key: "1003", like: "1001" }], undefined, "ITEM"), "1001");
  assert.equal(modelShown([{ key: "1003", like: "1001" }], "", "ITEM"), "", "what was typed is shown, emptied too");

  // A skill is one row here and one row a level there: a typed skill id stands for each of its levels.
  const levels = [{ key: "300/1", like: "12/1" }, { key: "300/2", like: "12/2" }];
  assert.equal(modelShown(levels, undefined, "SKIL"), "12");
  assert.deepEqual(withModel(levels, "40", "SKIL"), [{ key: "300/1", like: "40/1" }, { key: "300/2", like: "40/2" }]);
  assert.deepEqual(withModel(levels, undefined, "SKIL"), levels);

  // The button says what is sent: the new rows by name, beside the values.
  const base = { keep: [], picks: [], file: [] };
  assert.equal(applyWords({ ...base, adds: [{ key: "1003", like: null }] }), "Save 1 new row to the database");
  const both = { ...base, picks: [{ key: "1001", column: "Reqlevel", client: "70", database: "11" }], adds: levels };
  assert.equal(applyWords(both), "Save 1 value and 2 new rows to the database");
  assert.equal(applyWhy({ ...base, adds: levels }, { client: false, database: true }, { ticked: 1, stale: false, reading: false, plan: true, writing: false, database: "PS_GameDefs" }), "PS_GameDefs is read only: switch Writing on, export the SQL, or untick the database");
});

test("a save whose commit answer was lost is never called not applied, and the window sends no save again by itself", async () => {
  const { refusedWords } = await import("../../src/features/review/rules.ts");
  const lost = refusedWords("unconfirmed", "The commit was sent but its answer was lost (reset).");
  assert.ok(!/not applied/i.test(lost), lost);
  assert.match(lost, /not known whether the database took this save/);
  assert.match(lost, /Nothing is sent again until you say so/);
  assert.match(refusedWords("refused", "No."), /^Not applied, and your edits are still in the table\. No\.$/);
  assert.match(refusedWords(null, "x"), /^Not applied/);
  // Two places in the window save a table to the database: the Database page through its own save, and Review changes
  // through its plan. Each once, in the handler of its button, with no loop, timer or second try around it; a refused
  // save ends the handler.
  const { readFileSync, readdirSync } = await import("node:fs");
  const files = (dir: string): string[] => readdirSync(dir, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? files(`${dir}/${f.name}`) : /\.tsx?$/.test(f.name) ? [`${dir}/${f.name}`] : []));
  const root = new URL("../../src", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
  const callersOf = (call: RegExp) => files(root).filter((f) => call.test(readFileSync(f, "utf8"))).sort();
  const callers = [...callersOf(/dbApi\.save\(/), ...callersOf(/reviewApi\.apply\(/)];
  assert.deepEqual(callers.map((f) => f.slice(root.length)), ["/features/legacy/DbSync.tsx", "/features/review/ReviewChanges.tsx"]);
  for (const [file, handler, send] of [[callers[0]!, "const save = async () => {", "dbApi.save("], [callers[1]!, "const run = async () => {", "reviewApi.apply("]] as const) {
    const text = readFileSync(file, "utf8");
    assert.equal(text.split(send).length - 1, 1, file);
    const from = text.indexOf(handler), call = text.indexOf(send);
    assert.ok(from >= 0 && call > from && call - from < 1600, `${file}: in the handler of its button`);
    assert.ok(!/\b(for|while)\s*\(|retry|setTimeout|setInterval/i.test(text.slice(from, call + 400)), `${file}: no loop, no timer, no second try`);
  }
  const review = readFileSync(callers[1]!, "utf8");
  // The database page shows the refusal as it is said, and stops there.
  assert.match(readFileSync(`${root}/features/legacy/useDbWindow.tsx`, "utf8"), /catch \(e\) \{\s*const said = errorMessage\(e\);[\s\S]{0,260}return undefined;/);
  assert.match(readFileSync(callers[0]!, "utf8"), /await refresh\(\)\.catch\(\(\) => undefined\);\s*if \(!saved\) return;/);
  // Review says the refusal in the same words where it is shown, and as a message when it is on screen no more.
  assert.match(review, /const words = refusedWords\(isCommandError\(e\) \? e\.code : null, errorMessage\(e\)\);\s*setProblem\(words\);\s*if \(!shown\.current\) useApp\.getState\(\)\.toast\("error", `Review changes of \$\{name\}: \$\{words\}`, true\);/);
  // While a save runs, Review stays on its table: no second save of it is started beside the first.
  assert.match(review, /useReviewAsk\.setState\(\{ saving: tableId \}\);[\s\S]{0,400}await reviewApi\.apply\(/);
  assert.match(readFileSync(`${root}/features/review/ask.ts`, "utf8"), /if \(saving !== null && saving !== tableId\) \{\s*useReviewAsk\.setState\(\{ refused: refused \+ 1 \}\);\s*return false;/);
  assert.equal(readFileSync(`${root}/lib/legacy/dbApi.ts`, "utf8").match(/"legacy_db_save"/g)!.length, 1, "one way to the command");
  assert.equal(readFileSync(`${root}/lib/legacy/reviewApi.ts`, "utf8").match(/"legacy_review_apply"/g)!.length, 1, "one way to the plan's save");
  // Review changes saves through its plan alone: none of the three saves underneath is called past it.
  assert.ok(!/dbApi\.save\(|pairsApi\.reviewSave\(|api\.tableStageOnly\(/.test(review), "one way out of Review changes");
});

test("values typed for the server's database come back from their file as they were, and a file that is not one is left out", async () => {
  const monster = { mob: 7, columns: [{ name: "MobID", kind: "int", identity: false }, { name: "Exp", kind: "int", identity: false }], values: ["7", "100"], drops: [{ place: 3, grade: null, rate: null }] };
  const wolf = { mob: 7, name: "Wolf", monster, typed: { Exp: "150" }, drops: { 3: { grade: "6", rate: "25" } }, readAt: 1_700_000_000_000 };
  const kept = JSON.parse(JSON.stringify({ 7: wolf }));
  const { drafts, bad } = draftsFromKept(kept);
  assert.equal(bad, 0);
  assert.deepEqual(drafts[7], wolf);
  assert.deepEqual(draftEdits(drafts[7]!).map((e) => e.kind), ["value", "drop"]);
  // Not a file of drafts, a draft of another monster than its own row, a value that is no text, a draft that changes
  // nothing: each is left out and counted, and nothing of it could reach a save.
  for (const not of [null, 5, "x", []]) assert.deepEqual(draftsFromKept(not), { drafts: {}, bad: 0 });
  const wrong = [
    { ...wolf, monster: { ...monster, mob: 8 } },
    { ...wolf, typed: { Exp: 150 } },
    { ...wolf, drops: { 3: { grade: 6, rate: "25" } } },
    { ...wolf, drops: { "3; DROP": "clear" } },
    { ...wolf, monster: { ...monster, values: ["7"] } },
    { ...wolf, typed: { Exp: "100" }, drops: {} },
    { ...wolf, mob: -1 },
    "text",
  ];
  assert.deepEqual(draftsFromKept(Object.fromEntries(wrong.map((w, i) => [i, w]))), { drafts: {}, bad: wrong.length });
  const said = keptWords(drafts, 1, () => "on the 1st");
  assert.match(said, /^2 values typed for the server's database were kept when the studio stopped and are back, not sent:/);
  assert.match(said, /The database was read for them on the 1st: it may hold other values now/);
  assert.match(said, /1 kept entry was not readable and was left out\.$/);
  // Nothing is written for a client before what a stopped studio left was read; one write at a time, the newest only.
  const { readFileSync } = await import("node:fs");
  const keep = readFileSync(new URL("../../src/features/review/serverKeep.ts", import.meta.url), "utf8");
  assert.match(keep, /if \(now\.drafts\[id\] !== was\.drafts\[id\] && ready\.has\(id\)\) send\(id, now\.drafts\[id\] \?\? null\);/);
  assert.match(keep, /senders\.set\(archiveId, \(to = latestOnly\(write\)\)\);/);
  assert.ok(!/reviewApi|dbApi|legacy_db_save|legacy_review_apply/.test(keep), "what comes back is typed and waiting: nothing is sent from here");
});

test("a plan that failed names Review's own button, and a link that ended while ticked is said once", () => {
  // The check behind the plan is the comparison page's, whose words name that page's button.
  assert.equal(
    planWords("1001 Reqlevel: the client or the database changed meanwhile. Compare again. Nothing was sent, nothing was changed"),
    "1001 Reqlevel: the client or the database changed meanwhile. Make the plan again. Nothing was sent, nothing was changed",
  );
  assert.equal(planWords("SQL Server did not answer"), "SQL Server did not answer");
  // The link ended while the database was ticked: said, with what stays.
  const said = linkLost({ online: true, ticked: true }, false);
  assert.match(said ?? "", /no longer connected.*no part of this save.*Every change typed is still here/);
  // It holds; it was never ticked; it was not connected before: nothing to say.
  assert.equal(linkLost({ online: true, ticked: true }, true), null);
  assert.equal(linkLost({ online: true, ticked: false }, false), null);
  assert.equal(linkLost({ online: false, ticked: true }, false), null);
});
