// The page "Compare values" (src/features/record/ValuesPage.tsx): what it reads, what it may write and how, and the
// ways into it. Its rules are tests/ui/valuesRules.test.ts; here the page's own text is held to them.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { COMMANDS } from "../../src/features/commandRules.ts";
import { menuFor, type MenuContext } from "../../src/features/table/menu.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const page = read("src/features/record/ValuesPage.tsx");

test("the rows are read as the window reads them, and a place that may hold another row closes the page", () => {
  assert.match(page, /readOwn\(table\.archiveId\)\.then\(\(own\) => readAll\(table, own, list, kind, 0, \[cur, ref\]\)\)/, "the shared reading, both rows at once");
  assert.match(page, /\}, \[table\.tableId, cur, ref, revision\]\);/, "again with every change of the table");
  assert.match(page, /if \(a && mayBeAnother\(kind, a\.identity, shape0\.current, a\.shape\)\) return void \(toast\("warn", [^\n]+closeNow\.current\(\)\);/, "rows added or removed: nothing is shown as the same row");
  assert.match(page, /if \(!a\) return void \(toast\("warn", [^\n]+closeNow\.current\(\)\);/, "the current row gone: closed, said");
  assert.match(page, /setFault\(b \? null : "The reference is no longer in its list: choose another\."\);/);
  assert.match(page, /const b = got && got\.of === ref \? got\.b : null;/, "a reference just chosen is never shown with the values of the one before");
});

test("only the current row is written, once, as one change of the table, after a review that still holds", () => {
  assert.match(page, /const editable = !!take && table\.editable;/);
  assert.match(page, /valueLines\(a\.item, b\.item, editable, kind\.one\)/, "every refusal is compareRows.ts `takeValue`'s");
  assert.match(page, /const stale = review && !writing && reviewStale\(reviewed, lines, given\);/, "against what the apply would write now, not only what was reviewed");
  assert.match(page, /if \(!take \|\| !a \|\| !b \|\| busy\.current \|\| stale \|\| fault \|\| given\.length === 0\) return;\n    busy\.current = true;/, "one press writes once");
  assert.match(page, /if \(places && shape0\.current === undefined && \(a\.index !== places\[0\] \|\| \(b && ref === keys\[1\] && b\.index !== places\[1\]\)\)\)\n\s+return void \(toast\("warn", [^\n]+closeNow\.current\(\)\);/, "two rows sharing a number: the row read must be the row asked for, or nothing opens");
  assert.match(page, /const rowPath = \[\.\.\.a\.at\.list, a\.at\.step\];/, "the current row's own place");
  assert.match(page, /typedSet\(table\.tableId, \{ path: rowPath, rows: \{ list: a\.at\.list, count: a\.count \}, seen: a\.seen \}, valuesSaid\(given\.length\), undefined, \(seen\) => api\.tableSetFields\(table\.tableId, rowPath, writes, seen\)\)/, "one batch, refused if the row was changed since it was read");
  assert.match(page, /void take\(set, appliedSaid\(given\.length, nameOf\(a\), nameOf\(b\)\)\)\.then\(\(done\) => \(done \? gone\.current \|\| closeNow\.current\(\) : free\(\)\), free\);/, "the table's own run: one undo step, the page closed after it; a page already closed closes nothing more");
  assert.equal([...page.matchAll(/api\.table(Set|Insert|Remove|Paste)\w*\(/g)].length, 1, "the page has one write");
  assert.match(page, /disabled=\{!editable \|\| stale \|\| fault !== null \|\| given\.length === 0\} onClick=\{apply\}>Apply to table/);
  assert.match(page, /disabled=\{!editable \|\| fault !== null \|\| given\.length === 0\} onClick=\{toReview\}/);
  assert.match(page, /disabled=\{l\.hold !== null \|\| review\}/, "a held value cannot be ticked, nor any during the review");
  assert.match(page, /if \(l\.hold \|\| review\) return;/);
});

test("another reference starts over: nothing ticked for one row is given from another", () => {
  assert.match(page, /const pick = \(key: number\) => key !== cur && key !== refNow\.current && \(setRef\(key\), setTicked\(new Set\(\)\), setLast\(null\), setOver\(null\)\);/);
  assert.match(page, /return key === cur \? \[\] : \[\{ key, name:/, "the current row is never offered as its own reference");
  assert.match(page, /kind\.by === "key" \? api\.tableView\(table\.tableId, list, 0, FAMILY, `type@\$\{cur >> 8\}`, \[\]\)/, "an item's own type");
});

test("the two models: one view at one scale, side by side or wiped, the divider a slider", () => {
  assert.match(page, /usePairCameras\(box, \{ linked: true, same: true, active: 0, sideKey:/);
  assert.match(page, /data-pair-scene=\{i\}/, "the camera hook finds its scenes by this");
  assert.match(page, /mode === "wipe" && i === 1 && "\[clip-path:inset\(0_0_0_var\(--split\)\)\]"/, "the reference from the divider on");
  assert.match(page, /role="slider" tabIndex=\{0\} data-values-split aria-label="Model divider" aria-orientation="horizontal" aria-valuemin=\{SPLIT_LEAST\} aria-valuemax=\{SPLIT_MOST\} aria-valuenow=\{split\} aria-valuetext=\{splitSaid\(split\)\}/);
  assert.match(page, /onPointerCancel=\{\(\) => \{ if \(pull\.current\) setSplit\(pull\.current\.from\); pull\.current = null; \}\} onDoubleClick=\{\(\) => setSplit\(SPLIT_START\)\}/, "a cancelled drag puts it back");
  assert.match(page, /if \(e\.target instanceof HTMLSelectElement \|\| /, "W typed into the list of references chooses there");
  const css = read("src/styles/studio.css");
  assert.match(css, /\.values-page\[data-mode="wipe"\] \[data-stage-file\] \{ display: none; \}/);
  assert.match(css, /\.light \.values-page \{\n    --val-ref: #09675e;/, "the reference's colour reads on the light surface");
});

test("the dialog: Escape goes back from the review first, focus starts each step at its heading", () => {
  assert.match(page, /const back = useCallback\(\(\) => \(stepNow\.current === "review" \? setStep\("choose"\) : closeNow\.current\(\)\), \[\]\);\n  useFocusTrap\(box, back\);/);
  assert.match(page, /role="dialog" aria-modal="true" aria-label=\{VALUES_TITLE\}/);
  assert.match(page, /title\.current\?\.focus\(\{ preventScroll: true \}\);\n[^\n]+\n    if \(listBox\.current\) listBox\.current\.scrollTop = 0;\n  \}, \[step\]\);/);
  assert.doesNotMatch(page, /useEffect\(\(\) => \([^\n]*scrollTo\(/, "an effect hands back nothing but its own undoing: `scrollTo` answers with a promise in a newer WebView2");
  assert.match(page, /aria-label=\{`Copy \$\{l\.label\}`\} aria-description=\{l\.hold\?\.why \?\? `\$\{l\.now\} to \$\{l\.then\}`\}/, "why a value is held is read out with it");
  assert.match(page, /<p role="status" data-values-note/);
});

test("the ways in: a row dropped on Properties, Shift+V on the model, the row's menu, the command; the window stays", () => {
  const editor = read("src/features/record/useRecordEditor.tsx");
  assert.match(editor, /if \(given && each\.length === 2 && a\.models && a\.info\.schemaId !== "ALT_" && !kind\.levels\) return setValues\(\{ list, kind, keys: \[each\[0\]!, each\[1\]!\], places: \[given\[0\]!, given\[1\]!\] \}\);/, "two rows with models; a skill's level is the window's to choose");
  assert.match(editor, /<ValuesPage\n\s+key=\{values\.keys\.join\(\)\} /, "another pair asked for while it is open is another page: no tick or reference of the one before");
  assert.match(editor, /take=\{a\.info\.editable \? a\.run : undefined\}/, "a table that cannot be edited is read only there");
  assert.match(editor, /onMore=\{\(keys\) => \(setValues\(null\), setComparing\(\{ list: values\.list, keys, category: false, kind: values\.kind \}\)\)\}/, "the old window, on the two rows the page shows");
  assert.match(page, /data-values-more [^\n]+onClick=\{\(\) => onMore\(\[cur, ref\]\)\}/);
  assert.match(read("src/features/table/RecordCentre.tsx"), /if \(isValuesKey\(\{ \.\.\.e, isComposing: e\.nativeEvent\.isComposing \}\)\) return void \(e\.preventDefault\(\), askValues\(info\.tableId\)\);/);
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /useValuesRowAsk\(info\.tableId, \(\) => \{/);
  assert.match(pick, /rows\.find\(\(r\) => r !== row\.index\) \?\? \(await secondFor\(info\.tableId, list, row\.index, count\)\)\)/, "the other selected row, else as B of Compare models is chosen");
  assert.match(pick, /askValuesOf\(info\.tableId, \[row\.index, second\]\)/, "the active row first: the one a value is given to");
  assert.match(read("src/features/table/rowDrag.ts"), /export const askValuesOf = \(tableId: number, rows: \[number, number\]\): void => useValuesAsked\.setState\(\{ tableId, rows, at: Date\.now\(\) \}\);/, "by the way a dropped row asks");
  assert.match(read("src/features/table/useMenuActions.ts"), /case "values": return askValues\(a\.info\.tableId\);/);
  const base: MenuContext = { editable: true, readOnlyReason: "", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: true };
  assert.deepEqual(menuFor("row", { ...base, pair: true }).items.at(-1), { action: "values", label: "Compare values", shortcut: "Shift+V" });
  assert.equal(menuFor("row", base).items.some((i) => i.action === "values"), false, "not where the rows have no model the stage draws");
  const command = COMMANDS.find((c) => c.id === "record.values");
  assert.equal(command?.menu, "Tools");
  assert.match(command?.label ?? "", /^Compare values/);
  assert.match(read("src/features/commands.ts"), /"record\.values": \(\) => \{[\s\S]*?if \(tableId !== undefined\) askValues\(tableId\);/);
});
