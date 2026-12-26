// The crash journal's bar: what it says of edits a stopped studio left, of what came back, and before they are given
// up; and that the table tab shows it, with the way out when edits cannot be kept.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), "utf8");
import { backWords, dropWords, foundWords } from "../../src/features/table/keptSteps.ts";

const found = { file: "k.1-2.wal", at: 0, studio: "0.1.2", steps: 3, fits: true, why: null, torn: false };
const state = { dirty: true, canUndo: true, canRedo: false, unsaved: 3, revision: 9, shape: 0 };

test("a left journal says how many edits, when, and that the cut one is not among them", () => {
  assert.equal(foundWords(found, "21 Dec, 10:00"), "The studio stopped on 21 Dec, 10:00 with 3 edits of this table not saved.");
  assert.match(foundWords({ ...found, steps: 1, torn: true }, "x"), /with 1 edit of this table not saved\. The last one was cut short/);
  const other = foundWords({ ...found, fits: false, steps: 0, why: "These steps are of other bytes." }, "x");
  assert.match(other, /not for this table as it is now\. These steps are of other bytes\./);
});

test("what came back is said whole, and anything short of all of it is a warning that stays", () => {
  assert.deepEqual(backWords({ brought: 3, of: 3, stopped: null, broke: 0, takenBack: false, state }), { tone: "ok", text: "3 edits brought back, not saved yet." });
  const short = backWords({ brought: 1, of: 3, stopped: "a kept step does not fit", broke: 0, takenBack: false, state });
  assert.equal(short.tone, "warn");
  assert.match(short.text, /1 edit brought back, not saved yet\. 2 edits could not be: a kept step does not fit\./);
  assert.equal(backWords({ brought: 2, of: 2, stopped: null, broke: 1, takenBack: false, state }).tone, "warn");
  assert.match(backWords({ brought: 2, of: 2, stopped: null, broke: 0, takenBack: true, state }).text, /Undo gives them back/);
});

test("giving edits up is asked first and says it cannot be taken back", () => {
  assert.equal(dropWords(found), "Give up 3 edits? They cannot be brought back afterwards.");
  assert.match(dropWords({ ...found, fits: false }), /cannot be brought back afterwards/);
});

test("the table tab shows the bar; the warning is an alert with Try again and Save a copy, and no edit waits for it", () => {
  const bar = src("features/table/StepsKept.tsx");
  assert.match(src("features/TableEditor.tsx"), /<StepsKept info=\{info\} run=\{run\} toast=\{toast\} saveCopy=\{\(\) => save\.setCopying\(true\)\} \/>/);
  assert.match(bar, /role="alert"[\s\S]*Try again[\s\S]*Save a copy/);
  assert.match(bar, /setAsking\(f\.file\)\}>Give up…/, "Give up asks first");
  assert.match(bar, /if \(!trouble && found\.length === 0 && typed\.length === 0\) return null/, "nothing is shown while all is well");
  assert.match(src("lib/api.ts"), /stepsTrouble\?: string/);
  // The bar is the only caller of the journal's commands.
  assert.match(bar, /"table_journal_found"[\s\S]*"table_journal_recover"[\s\S]*"table_journal_drop"[\s\S]*"table_journal_retry"/);
});

import { placeWords } from "../../src/features/table/keptSteps.ts";
import { draftTyped, latestOnly, typedPlace, type TypedOne } from "../../src/features/table/typedKeep.ts";

/** A send that ends when the test says so. */
function slow<T>() {
  const sent: T[] = [];
  const ends: (() => void)[] = [];
  const send = (value: T) => new Promise<void>((end) => { sent.push(value); ends.push(end); });
  const end = async () => { ends.shift()!(); await new Promise((r) => setTimeout(r, 0)); };
  return { sent, send, end, flying: () => ends.length };
}

test("typed text is sent newest only: one send at a time, no key waits, the last text is the last sent", async () => {
  const { sent, send, end, flying } = slow<string>();
  const keep = latestOnly(send);
  for (const text of ["S", "Sw", "Swo", "Swor", "Sword"]) keep(text);
  assert.deepEqual(sent, ["S"], "the first goes at once");
  assert.equal(flying(), 1, "and no second one beside it");
  await end();
  assert.deepEqual(sent, ["S", "Sword"], "then the newest, not the ones between");
  await end();
  assert.equal(flying(), 0);
  // A send that fails does not stop the next.
  const failing = latestOnly((text: string) => (sent.push(text), Promise.reject(new Error("disk"))));
  failing("a");
  await new Promise((r) => setTimeout(r, 0));
  failing("b");
  assert.deepEqual(sent.slice(-2), ["a", "b"]);
});

test("kept text is cleared only after its edit has landed, and never text typed since", async () => {
  const { sent, send, end } = slow<TypedOne[]>();
  const place = typedPlace(send);
  const one = (text: string): TypedOne[] => [{ path: ["items", 0, "name"], text, was: "Sword" }];
  place.keep(one("Axe"));
  await end();
  // Enter: the edit is on its way; the text stays kept until it has landed.
  let landed!: () => void;
  place.done(new Promise<void>((r) => (landed = r)));
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(sent, [one("Axe")], "not cleared while the edit runs");
  landed();
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(sent.at(-1), [], "cleared once it landed");
  await end();
  // Typed again before the earlier edit landed: that clear must not take the new text.
  place.done(new Promise<void>((r) => (landed = r)));
  place.keep(one("Bow"));
  landed();
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(sent.at(-1), one("Bow"));
  // With no edit running: cleared at once.
  await end();
  place.done(null);
  assert.deepEqual(sent.at(-1), []);
});

test("typed text reaches the keeper on every key, from the grid's editors and Quick edit, and the bar only shows it", () => {
  const shared = src("features/table/editors/shared.ts");
  assert.match(shared, /if \(at\) gridTyped\(at, base, text\);\s*\}, \[at, base, text\]\);/, "every change of the text");
  assert.match(shared, /useEffect\(\(\) => \(\) => void \(at && gridOver\(at\)\), \[at\]\);/);
  for (const editor of ["TextEditor", "NumberEditor", "NumbersEditor"]) assert.match(src(`features/table/editors/${editor}.tsx`), /useEditorKeys\(p, /, editor);
  assert.match(src("features/table/GridRow.tsx"), /at=\{editing\}/);
  assert.match(src("features/TableEditor.tsx"), /if \(editing\) typingIn\(editing, tableId\);/);
  const quick = src("components/QuickRecord.tsx");
  assert.match(quick, /keepTyped\(tableId, "quick", kept\)/);
  assert.match(quick, /\}, \[place, ready, fields, typed\]\);/);
  const bar = src("features/table/StepsKept.tsx");
  assert.match(bar, /It is not in the table: copy what you want to keep\./);
  assert.ok(!/tableSet|table_set|tableSetFields/.test(bar), "the bar puts no typed text into the table");
  assert.equal(placeWords(["items", 4, "name_text"]), "items › 5th row › name_text");
});

test("a key that ends a composed word (Korean, Chinese, Japanese input) enters nothing, in the grid and in Quick edit", () => {
  const shared = src("features/table/editors/shared.ts");
  assert.match(shared, /e\.stopPropagation\(\);\s*\/\/[^\n]*\n\s*if \(e\.nativeEvent\.isComposing\) return;\s*const a = editorKey\(/, "before the key is read as Enter, Tab or Escape");
  assert.match(src("components/QuickRecord.tsx"), /onKeyDown=\{\(e\) => \{\s*if \(e\.nativeEvent\.isComposing\) return;/);
  assert.match(src("components/QuickTables.tsx"), /e\.key !== "Enter" \|\| e\.nativeEvent\.isComposing/);
});

test("Quick edit searches as soon as Find does, one search at a time, and its rows say where a record is from", () => {
  const quick = src("components/QuickTables.tsx");
  assert.match(quick, /\}, SEARCH_AFTER_MS\);/);
  assert.ok(!/\}, 150\);/.test(quick), "the longer wait is gone");
  assert.match(src("features/findRules.ts"), /export const SEARCH_AFTER_MS = 40;/);
  assert.match(src("features/Find.tsx"), /import \{ SEARCH_AFTER_MS, /, "one number for both");
  assert.match(quick, /searching\.current = searching\.current\s*\.then\(search\)/);
  assert.match(quick, /title=\{`Edit \$\{r\.name\} here\$\{r\.where \? `\\n\$\{r\.where\}` : ""\}`\}/);
  assert.match(quick, /\{r\.why && <span/);
  // Ctrl+Enter (to Review) and Alt+arrows while a word is being composed do nothing.
  assert.match(src("components/QuickRecord.tsx"), /const onKeyDown = \(e: KeyboardEvent\) => \{\s*\/\/[^\n]*\n\s*if \(e\.nativeEvent\.isComposing\) return;/);
});

test("what a record's form holds and has not applied is kept as typed text of its row, and only what differs", () => {
  const stored = (path: (string | number)[]) => ({ name_text: "Sword", level: "11" })[String(path[0])];
  const draft = [{ path: ["name_text"], text: "Long sword" }, { path: ["level"], text: "11" }, { path: ["grade"], text: "4" }];
  assert.deepEqual(draftTyped(["items", 4], draft, stored), [
    { path: ["items", 4, "name_text"], text: "Long sword", was: "Sword" },
    { path: ["items", 4, "grade"], text: "4", was: null },
  ]);
  assert.deepEqual(draftTyped(["items", 4], [], stored), []);
  const form = src("features/record/RecordEditor.tsx");
  assert.match(form, /const kept = draftTyped\(rowPath, draft\.values\(\), \(path\) => storedNow\.current\(path\)\);\s*if \(kept\.length > 0\) keepTyped\(tableId, "record", kept\);\s*else typedDone\(tableId, "record"\);\s*\}, \[tableId, rec, rowPath, draft\]\);/);
  assert.match(form, /useEffect\(\(\) => \(\) => typedDone\(tableId, "record"\), \[tableId\]\);/);
});

test("typed text names its row by its place in words, not by a number the grid may count otherwise", async () => {
  const { ordinal, placeWords } = await import("../../src/features/table/keptSteps.ts");
  assert.deepEqual([1, 2, 3, 4, 11, 12, 13, 21, 22, 101, 111, 1001].map(ordinal), ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st", "111th", "1,001st"]);
  // An item table's grid numbers its first row 0: "row 1" beside it read as the second.
  assert.equal(placeWords(["items", 0, "attack_spread"]), "items › 1st row › attack_spread");
  assert.equal(placeWords(["items", 16948, "name"]), "items › 16,949th row › name");
  // Each line can be shown in the table: the same jump the Changes list makes.
  const banner = readFileSync("src/features/table/StepsKept.tsx", "utf8");
  assert.match(banner, /focusTable\(info\.tableId, goTo\(one\.path/);
});

test("an action over several tables that a stop cut off is said, and so is a part that came back", () => {
  const part = { name: "Repair references", tables: ["Item\\Item.SData", "Item\\Cash.SData"] };
  // Nothing else is kept: the bar still says what was cut off, with no edit to bring back.
  const left = foundWords({ ...found, steps: 0, cutOff: [part] }, "x");
  assert.match(left, /with 0 edits of this table not saved\. The studio stopped while ‘Repair references’ over Item\\Item\.SData, Item\\Cash\.SData was being written\./);
  assert.match(left, /brought back in none of its tables/);
  const back = backWords({ brought: 2, of: 2, stopped: null, broke: 0, takenBack: false, cutOff: [part], parts: [], state });
  assert.equal(back.tone, "warn");
  assert.match(back.text, /^2 edits brought back, not saved yet\. The studio stopped while ‘Repair references’/);
  // Whole when the studio stopped: this table's part is back, and the others are named.
  const whole = backWords({ brought: 1, of: 1, stopped: null, broke: 0, takenBack: false, cutOff: [], parts: [part], state });
  assert.equal(whole.tone, "warn");
  assert.match(whole.text, /changed those tables together: here this table's part is back, and each of the others has its part once its own kept edits are brought back\. Undo then takes them back together; before that it asks\.$/);
  // Undone in one of its tables only when the studio stopped: each table's own step now, and said.
  const apart = backWords({ brought: 1, of: 1, stopped: null, broke: 0, takenBack: false, cutOff: [], parts: [], apart: [part], state });
  assert.equal(apart.tone, "warn");
  assert.match(apart.text, /‘Repair references’ over Item\\Item\.SData, Item\\Cash\.SData was undone in some of those tables and not in the others when the studio stopped: it is a step of its own in each table now, so undo or redo it in each\.$/);
  // Neither: as before.
  assert.deepEqual(backWords({ brought: 3, of: 3, stopped: null, broke: 0, takenBack: false, cutOff: [], parts: [], state }), { tone: "ok", text: "3 edits brought back, not saved yet." });
});

import { LEFT_TITLE, leftOf, leftWords, newestOnly } from "../../src/features/table/keptSteps.ts";

test("a table with edits a stopped studio left is said before it is opened: which, whose, when, how many", () => {
  const one = { archiveId: 3, entry: 41, table: "Item\\Item.SData", at: 1, steps: 1 as number | null, unread: null as string | null };
  assert.equal(leftWords(one, "Aurora", "24 Dec, 13:46"), "Item\\Item.SData of Aurora: the studio stopped on 24 Dec, 13:46 with 1 edit not saved.");
  assert.equal(leftWords({ ...one, steps: 12 }, null, "x"), "Item\\Item.SData: the studio stopped on x with 12 edits not saved.", "on the client's own page the client is not named again");
  assert.match(LEFT_TITLE, /^Opens the table\. Its own bar then says exactly what can be brought back, and asks before anything is given up\.$/);
  const two = [one, { ...one, archiveId: 4 }];
  assert.deepEqual(leftOf(two, 4).map((l) => l.archiveId), [4]);
  assert.equal(leftOf(two).length, 2);
});

test("a count that is not known before the table is opened is never said as none, and neither is a journal that does not read", () => {
  const one = { table: "Item\\Item.SData", steps: null, unread: null as string | null };
  assert.equal(leftWords(one, null, "x"), "Item\\Item.SData: the studio stopped on x and may have left edits of this table. Opening it says what can be brought back.");
  assert.equal(leftWords(one, "Aurora", null), "Item\\Item.SData of Aurora: a studio stopped and may have left edits of this table. Opening it says what can be brought back.");
  const unread = leftWords({ ...one, unread: "the file is not a journal of the studio" }, null, null);
  assert.match(unread, /left edits of this table that could not be read here \(the file is not a journal of the studio\)\. Opening the table names them\.$/);
  assert.doesNotMatch(unread, /\b0 edits|null|undefined/);
});

test("only the newest asking's reply is shown: an older one that answers late changes nothing", () => {
  const newest = newestOnly();
  const first = newest.ask(), second = newest.ask();
  assert.equal(newest.take(first), false, "the older reply is dropped");
  assert.equal(newest.take(second), true);
  assert.equal(newest.take(newest.ask()), true);
});

test("Home and a client's page list those tables; the list only opens a table, and says when it could not be read", () => {
  const offer = src("features/table/TablesKeptOffer.tsx");
  assert.match(src("features/Welcome.tsx"), /<SessionOffer \/>\s*<TablesKeptOffer \/>\s*<SceneKeptOffer \/>/, "among the first things on the start page");
  assert.match(src("features/legacy/LegacyHome.tsx"), /<FilesNotes .*\/>\s*<TablesKeptOffer archiveId=\{archiveId\} \/>/);
  assert.match(offer, /invoke<TableLeft\[\]>\("table_journals_left"\)/);
  assert.doesNotMatch(offer, /table_journal_recover|table_journal_drop/, "bringing back and giving up stay with the table's own bar");
  assert.match(offer, /title=\{LEFT_TITLE\} onClick=\{\(\) => void useApp\.getState\(\)\.openTable\(l\.archiveId, l\.entry\)\}/);
  assert.match(offer, /role="alert"[\s\S]*could not be read[\s\S]*Look again/, "an unread list is not taken for an empty one");
  assert.match(offer, /const clients = useApp\(\(s\) => s\.archives\);[\s\S]*useEffect\(look, \[look, tabs, front, clients\]\)/, "looked at again when a tab opens, closes or comes to the front, and when a client is opened anew");
  assert.match(offer, /const asked = newest\.ask\(\);[\s\S]*newest\.take\(asked\) && \(setLeft\(l\)[\s\S]*newest\.take\(asked\) && \(setLeft\(\[\]\)/, "a late reply to an older asking is dropped");
  assert.match(offer, /window\.addEventListener\(KEPT_CHANGED, look\);\s*return \(\) => window\.removeEventListener\(KEPT_CHANGED, look\);/);
  assert.match(src("features/table/StepsKept.tsx"), /finally \{[^}]*void again\(\); window\.dispatchEvent\(new Event\(KEPT_CHANGED\)\); \}/, "a list beside the table looks again once edits were brought back or given up");
  const back = readFileSync(new URL("../../src-tauri/src/table_journal.rs", import.meta.url), "utf8");
  assert.match(back, /pub steps: Option<usize>,[\s\S]*pub unread: Option<String>,/, "the host says an unknown count as unknown");
  assert.match(back, /Err\(e\) if e\.kind\(\) == std::io::ErrorKind::NotFound => return Ok\(Vec::new\(\)\),\s*Err\(e\) => return Err\(e\),/, "a folder that cannot be read is an error, not an empty list");
});
