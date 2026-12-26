// "Try edit" (Direction D v31's trial): which numbers a value is tried on, the row read with the tried value, what
// the trial says in its three steps, the scale a value is dragged on, the rows nearest to it, and that nothing is
// written before step 2's button, which is the form's own write.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { Step } from "../../src/lib/api.ts";
import { keyOf, type Get } from "../../src/features/record/form.ts";
import { formGroups } from "../../src/features/table/recordForm.ts";
import { itemTooltip } from "../../src/features/record/tooltip.ts";
import { deltaSaid, effectSaid, isTrialKey, limitsOf, makeWhy, nearest, placeOn, scaleOf, stepSaid, tried, trialField, trialFields, trialId, trialSaid } from "../../src/features/record/trialRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

/** An item's row as the table gives it: its columns, and its 134-byte record with the level at bytes 4 and 5. */
function item(): { get: Get; type: (path: Step[]) => string | undefined } {
  const bytes = new Array<number>(134).fill(0);
  bytes[4] = 5;
  const cells = new Map<string, string>([[keyOf(["name_text"]), "Bastard Sword"], [keyOf(["required_level"]), "5"], [keyOf(["str"]), "0"], [keyOf(["description_text"]), "A sword"]]);
  bytes.forEach((b, i) => cells.set(keyOf(["fixed_record", i]), String(b)));
  const get: Get = (path) => cells.get(keyOf(path));
  return { get, type: (path) => (path[0] === "fixed_record" ? "u8" : path[0] === "name_text" || path[0] === "description_text" ? "utf8" : "u16") };
}

test("a value is tried on the numbers typed into a plain box that the row has, never on a text, a choice or a flag", () => {
  const { get, type } = item();
  const groups = trialFields(formGroups("Item", get).groups, get, type);
  const labels = groups.flatMap((g) => g.fields.map((f) => f.label));
  assert.ok(labels.includes("Required level"), labels.join(", "));
  assert.ok(labels.includes("STR"), labels.join(", "));
  assert.ok(!labels.includes("Name") && !labels.includes("Description"), "a text is typed in Properties");
  assert.ok(groups.every((g) => g.fields.length > 0 && g.name.length > 0));
  const level = trialField(groups, undefined)!;
  assert.equal(trialField(groups, trialId(level)), level);
  assert.equal(trialField(groups, "no such field"), groups[0]!.fields[0], "a field that is gone: the first there is");
  assert.equal(trialField([], undefined), null);
});

test("the row read with a tried value holds it in every place of the field, and the row itself is as it was", () => {
  const { get, type } = item();
  const level = trialFields(formGroups("Item", get).groups, get, type).flatMap((g) => g.fields).find((f) => f.label === "Required level")!;
  const with300 = tried(get, level, "300");
  assert.equal(with300(["required_level"]), "300");
  assert.deepEqual([with300(["fixed_record", 4]), with300(["fixed_record", 5])], ["44", "1"], "the record's own two bytes");
  assert.equal(with300(["name_text"]), "Bastard Sword");
  assert.deepEqual([get(["required_level"]), get(["fixed_record", 4]), get(["fixed_record", 5])], ["5", "5", "0"], "nothing of the row moved");
  assert.ok(itemTooltip(with300).lines.some((l) => l.text === "level 300"));
  assert.ok(itemTooltip(get).lines.some((l) => l.text === "level 5"));
});

test("the trial says what the value would be, and why it cannot be made an edit", () => {
  assert.equal(trialSaid("Level", "5", "44"), "Level 5 would be 44 (39 more)");
  assert.equal(trialSaid("Level", "44", "5"), "Level 44 would be 5 (39 less)");
  assert.equal(trialSaid("Price", "100", "3700"), "Price 100 would be 3700 (3,600 more)");
  assert.equal(trialSaid("Level", "5", "5"), "Level stays 5");
  assert.equal(trialSaid("Level", "5", "05"), "Level stays 5");
  const ok = { editable: true, problem: null, same: false, label: "Level" };
  assert.equal(makeWhy(ok), null);
  assert.equal(makeWhy({ ...ok, problem: "must be 0 to 65535" }), "Level must be 0 to 65535");
  assert.equal(makeWhy({ ...ok, same: true }), "The row holds this value already");
  assert.equal(makeWhy({ ...ok, editable: false }), "This file is read-only: the value is tried, not written");
  assert.equal(makeWhy({ ...ok, editable: false, readOnly: "This client is opened to look at only" }), "This client is opened to look at only");
  assert.equal(makeWhy({ ...ok, editable: false, problem: "must be a whole number" }), "Level must be a whole number", "what is wrong with the value first");
});

test("the scale reaches a round number above twice the saved value, never past what the field takes", () => {
  const { get, type } = item();
  const fields = trialFields(formGroups("Item", get).groups, get, type).flatMap((g) => g.fields);
  const level = fields.find((f) => f.label === "Required level")!;
  assert.deepEqual(limitsOf(level, get, type), { min: 0, max: 65535, integer: true }, "what its two bytes in the record take");
  assert.deepEqual(limitsOf({ label: "Slots", at: [["slots"]], range: [0, 6] }, (p) => (p[0] === "slots" ? "2" : undefined), () => "ubyte"), { min: 0, max: 6, integer: true }, "the game's own range inside the type's");
  const bytes = (n: number) => ({ list: "fixed_record", byte: n, size: 2 as const });
  const attack: Get = (p) => (p[0] === "fixed_record" ? (p[1] === 42 ? "10" : "0") : undefined);
  assert.deepEqual(limitsOf({ label: "Max attack", at: [bytes(44)], over: { at: [bytes(42)], name: "Min attack" } }, attack, () => "ubyte"), { min: 10, max: 65545, integer: true }, "a number that stands on another starts there");
  const least = { label: "Min attack", at: [bytes(42)], holds: { at: [bytes(44)], name: "Max attack" } };
  const shared: Get = (p) => (p[0] === "fixed_record" ? (p[1] === 42 ? "10" : p[1] === 44 ? "30" : "0") : undefined);
  assert.equal(limitsOf(least, shared, () => "ubyte").max, 40, "the lower of two that share a sum reaches as far as the sum");
  assert.deepEqual(limitsOf({ label: "Experience", at: [["exp"]] }, (p) => (p[0] === "exp" ? "50000000" : undefined), () => "long"), { min: -Number.MAX_SAFE_INTEGER, max: Number.MAX_SAFE_INTEGER, integer: true }, "a 64-bit number is not cut to a made-up most");
  assert.equal(limitsOf({ label: "Gold", at: [["gold"]] }, (p) => (p[0] === "gold" ? "5" : undefined), () => "ulong").min, 0);
  assert.deepEqual(scaleOf({ saved: 5, prior: 5, min: 0, max: 65535, integer: true }), { min: 0, max: 30, step: 1 }, "a small number still has room: 25 and a round end");
  assert.deepEqual(scaleOf({ saved: 39, prior: 39, min: 0, max: 65535, integer: true }), { min: 0, max: 80, step: 1 });
  assert.deepEqual(scaleOf({ saved: 5, prior: 5, min: 0, max: 65535, integer: true, most: 68 }), { min: 0, max: 70, step: 1 }, "as far as the most any row of its kind holds");
  assert.deepEqual(scaleOf({ saved: 5, prior: 5, min: 0, max: 65535, integer: true, most: null }), { min: 0, max: 30, step: 1 }, "until those rows are read");
  assert.deepEqual(scaleOf({ saved: 39, prior: 100, min: 0, max: 65535, integer: true }), { min: 0, max: 140, step: 1 }, "well above the value tried from");
  assert.deepEqual(scaleOf({ saved: 3, prior: 3, min: 0, max: 6, integer: true }), { min: 0, max: 6, step: 1 }, "six slots: the field's own most");
  assert.deepEqual(scaleOf({ saved: 200, prior: 200, min: 0, max: 255, integer: true }), { min: 0, max: 255, step: 1 });
  assert.deepEqual(scaleOf({ saved: null, prior: 12, min: 0, max: 65535, integer: true }), { min: 0, max: 30, step: 1 }, "a new row has no saved value");
  assert.equal(scaleOf({ saved: 10, prior: 10, min: 1, max: 100, integer: true }).min, 1, "a field whose least is above 0 starts there");
  assert.equal(scaleOf({ saved: -20, prior: -20, min: -32768, max: 32767, integer: true }).min, -40, "under 0 only for a number that is");
  assert.equal(scaleOf({ saved: 1.5, prior: 1.5, min: -1e38, max: 1e38, integer: false }).step, 30 / 200);
  const s = { min: 0, max: 80, step: 1 };
  assert.deepEqual([placeOn(s, 0), placeOn(s, 20), placeOn(s, 80), placeOn(s, 999), placeOn(s, -3), placeOn(s, NaN)], [0, 25, 100, 100, 0, 0]);
});

test("what a tried value would do is said in words: a level by who gains or loses the item, a number by how far it is from the saved one", () => {
  assert.equal(deltaSaid("5", "8"), "+3 from 5");
  assert.equal(deltaSaid("5", "2"), "−3 from 5");
  assert.equal(deltaSaid("5", "5"), "Unchanged");
  assert.equal(deltaSaid("5", null), "Check value");
  const lv = { label: "Required level", saved: "39", prior: "39" };
  assert.deepEqual(effectSaid({ ...lv, value: "44" }), { title: "Compared with the saved level 39", text: "Characters at levels 39–43 would lose access." });
  assert.equal(effectSaid({ ...lv, value: "40" }).text, "Characters at level 39 would lose access.");
  assert.equal(effectSaid({ ...lv, value: "30" }).text, "Characters at levels 30–38 would meet this requirement.");
  assert.equal(effectSaid({ ...lv, value: "38" }).text, "Characters at level 38 would meet this requirement.");
  assert.equal(effectSaid({ ...lv, value: "0" }).text, "Every character below level 39 would meet this requirement.", "0: no requirement");
  assert.equal(effectSaid({ ...lv, value: "39" }).text, "The saved level requirement stays the same.");
  assert.equal(effectSaid({ ...lv, saved: "0", prior: "0", value: "20" }).text, "Characters below level 20 would lose access.");
  assert.equal(effectSaid({ ...lv, saved: "0", prior: "0", value: "1" }).text, "Every character meets either requirement.", "a character's level starts at 1");
  assert.equal(effectSaid({ ...lv, saved: "1", prior: "1", value: "0" }).text, "Every character meets either requirement.");
  assert.equal(effectSaid({ ...lv, value: "44", lines: 1 }).text, "Characters at levels 39–43 would lose access. One line of the game's tooltip would differ.");
  assert.deepEqual(effectSaid({ ...lv, saved: null, value: "44" }).title, "Compared with the current level 39", "a row added since the save has no saved value");
  assert.deepEqual(effectSaid({ label: "Min attack", saved: "10", prior: "10", value: "12", range: { low: "12", high: "40" }, lines: 2 }), { title: "Effect on this row", text: "Attack would be 12–40. 2 lines of the game's tooltip would differ." });
  assert.equal(effectSaid({ label: "Price", saved: "100", prior: "150", value: "3700" }).text, "The saved value is 100. Increase by 3,600.");
  assert.equal(effectSaid({ label: "Price", saved: "100", prior: "150", value: "40" }).text, "The saved value is 100. Decrease by 60.");
  assert.equal(effectSaid({ label: "Price", saved: "100", prior: "150", value: "100" }).text, "The saved value is 100. This matches it.");
});

test("the closest values are three other rows, the nearer first, and the steps say what each is", () => {
  const rows = [{ index: 0, name: "A", value: 10 }, { index: 1, name: "B", value: 44 }, { index: 2, name: "C", value: 40 }, { index: 3, name: "D", value: 48 }, { index: 4, name: "E", value: 90 }, { index: 5, name: "Self", value: 44 }];
  assert.deepEqual(nearest(rows, 44, 5).map((r) => r.name), ["B", "C", "D"], "of two as near, the one higher in the list; the row itself is left out");
  assert.deepEqual(nearest(rows, 100, 5).map((r) => r.name), ["E", "D", "B"]);
  assert.deepEqual(nearest(rows, NaN, 5), []);
  assert.deepEqual(nearest(rows.slice(5), 44, 5), [], "no other row");
  const at = { readOnly: false, restore: false, kept: false, back: false, table: "Item.SData" };
  assert.equal(stepSaid({ ...at, step: 0 }).title, "Try a change");
  assert.match(stepSaid({ ...at, step: 0, readOnly: true }).text, /read-only.*nothing is changed/);
  assert.deepEqual(stepSaid({ ...at, step: 1 }), { title: "Check the change", text: "This changes one field of Item.SData as it is open here. Nothing is saved: your files stay untouched." });
  assert.equal(stepSaid({ ...at, step: 2, kept: true }).title, "Edit made");
  assert.match(stepSaid({ ...at, step: 2, kept: true }).text, /an unsaved edit of Item\.SData, which Undo takes back/);
  assert.equal(stepSaid({ ...at, step: 2, kept: true, saved: true }).text, "Only this field changed, and Item.SData has been saved since.", "saved with the pane still open");
  assert.deepEqual(stepSaid({ ...at, step: 2, kept: true, restore: true }), { title: "Saved value restored", text: "This field is as last saved again." });
  assert.equal(stepSaid({ ...at, step: 2, back: true }).title, "Change reversed", "undone since");
  assert.equal(stepSaid({ ...at, step: 2 }).title, "Value changed", "edited elsewhere since");
  const key = { key: "E", shiftKey: true, ctrlKey: false, altKey: false, metaKey: false };
  assert.equal(isTrialKey(key), true);
  assert.deepEqual([isTrialKey({ ...key, shiftKey: false }), isTrialKey({ ...key, ctrlKey: true }), isTrialKey({ ...key, repeat: true }), isTrialKey({ ...key, isComposing: true }), isTrialKey({ ...key, key: "Q" })], [false, false, false, false, false]);
});

test("the trial writes nothing by itself: the edit is the form's own write at step 2, from the value the trial began on", () => {
  const trial = read("src/features/record/TryEdit.tsx");
  assert.doesNotMatch(trial, /\bapi\.\w+\(|invoke\(/, "no backend call of its own");
  assert.match(trial, /await writeFieldNow\(info\.tableId, \{ list: p\.list, count: p\.count \}, \{ index: row\.index, step: row\.step \}, get, field, prior, text, `\$\{field\.label\}: \$\{text\}`, p\.run\);/);
  assert.match(trial, /if \(making\.current \|\| began\.id !== id\) return;\n    if \(off !== null\) return setAsked2\(true\);\n    if \(step === 0\) return setStep\(1\);\n    if \(step !== 1 \|\| !settled\(\)\) return;\n    making\.current = true;/, "the first step only looks; never twice at once; never a value the field does not take; never the second press of a double press on the button before");
  assert.match(trial, /const settled = \(\) => performance\.now\(\) - since\.current > SETTLE;/);
  assert.match(trial, /busy \|\| !settled\(\) \|\| \(step === 1 \? setStep\(0\) : p\.onClose\(\)\)/, "nor does a double press on Back cancel the trial");
  assert.match(trial, /const text = began\.id === id \? \(typed \?\? prior\) : current;/, "text typed for one number is never offered for another");
  assert.match(trial, /if \(who !== whoBegan\.current && !making\.current\) closing\.current\(\);/, "another record at the row's place ends the trial");
  assert.match(trial, /const close = \(\) => void \(making\.current \|\| p\.onClose\(\)\);/, "while the edit is written the pane stays");
  assert.match(trial, /else if \(now\.wrote\) useApp\.getState\(\)\.toast\("info", /, "an edit written after the trial was closed from outside is said");
  assert.match(trial, /onClick=\{\(\) => \(setTyped\(String\(x\.value\)\), setLost\(null\), setAsked2\(false\), number\.current\?\.focus\(\{ preventScroll: true \}\)\)\}/, "a nearest row's value is tried as it is, never clamped without a word");
  assert.match(trial, /const off = busy \? [^\n]+ : moved \? [^\n]+ : makeWhy\(/, "a field that moved under the trial is reloaded first");
  assert.match(trial, /const moved = step < 2 && !busy && !same\(current, prior\);/, "the row moving while this trial's own edit is written is the edit");
  assert.match(trial, /useEffect\(\(\) => \{\n    live\.current = true;\n    return \(\) => void \(live\.current = false\);\n  \}, \[\]\);/, "set on every mount: a development build mounts twice");
  assert.match(trial, /if \("lost" in now\) now\.told \|\| useApp\.getState\(\)\.toast\("error", `\$\{now\.lost\} \(\$\{of\}\)\. \$\{notApplied\(text\)\}`, true\);/, "a value not written is said even when the trial is gone, once");
  assert.match(trial, /e\.key === "Enter" && !e\.repeat && e\.target === number\.current/, "a held Enter is one press");
  assert.match(trial, /!same\(shown\.current, now\.value\); i\+\+\) await new Promise/, "the last step waits until the row drawn holds the value");
  assert.match(trial, /if \(e\.nativeEvent\.isComposing\) return;/);
  assert.match(trial, /busy \|\| \(step === 1 \? setStep\(0\) : close\(\)\)/, "Escape goes a step back before it closes, and waits for a write");
  assert.match(trial, /return \(\) => void \(el\?\.contains\(document\.activeElement\) && home\.current\(\)\);/, "taken away with the keyboard in it, the keyboard goes home");
  assert.match(trial, /useEffect\(\(\) => setTried\(info\.tableId, trying === null \? null : \{ field: id, value: trying \}\), \[info\.tableId, id, trying\]\);/, "the strip draws only a value the field takes and the row does not hold");
  const near = read("src/features/record/useNear.ts");
  assert.doesNotMatch(near, /api\.(?!tableView\()\w+\(/, "the closest values are read, nothing else");
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /const canTry = !!p\.run && !!p\.formed;/);
  assert.match(strip, /onClick=\{\(\) => \(trial \? void endTrial\(info\.tableId\) : openTrial\(info\.tableId\)\)\}/);
  assert.match(strip, /onClick=\{\(\) => \(setSavedFor\(saved \? null : rowAt\), void endTrial\(info\.tableId\)\)\}/, "Show saved and the trial close each other");
  const panel = read("src/features/table/RecordPanel.tsx");
  assert.match(panel, /if \(!canTry \|\| \(trialAt !== null && trialAt !== rowAt\)\) return void endTrial\(info\.tableId\);/, "the trial is of the row it opened on");
  assert.match(panel, /const trialAt = useTrials\(\(s\) => \(s\[info\.tableId\] \? s\[info\.tableId\]!\.at : undefined\)\);/, "the panel is not drawn anew with every key of the value tried");
  assert.match(panel, /const uncover = \(\) => useTrials\.getState\(\)\[info\.tableId\] && flushSync\(\(\) => void endTrial\(info\.tableId\)\);/, "a field asked for gives the fields back first");
  assert.match(panel, /useEffect\(\(\) => \(\) => void endTrial\(info\.tableId\), \[info\.tableId\]\);/, "and ends with the panel");
  assert.match(panel, /trying && "relative \[&>:not\(\[data-trial\]\)\]:invisible"/, "the fields keep their state under it, out of the keyboard's way");
  assert.match(panel, /<TryEdit key=\{rowAt\} [^\n]+\n[^\n]+ run=\{run\} onClose=\{closeTrial\} home=\{p\.focusGrid\}/, "the table's own run, queued behind a save");
  assert.match(read("src/features/table/RecordCentre.tsx"), /if \(e\.defaultPrevented \|\| !p\.row \|\| !quick\.onStage\(e\.target\)\) return;\n(?:[^\n]+\n){4}        if \(isTrialKey\(\{ \.\.\.e, isComposing: e\.nativeEvent\.isComposing \}\) && askTrial\(info\.tableId\)\) e\.preventDefault\(\);/, "Shift+E on the model only");
  assert.match(read("src/features/commands.ts"), /"record\.try": \(\) => \{[\s\S]*?askTrial\(tableId\)/);
  assert.match(read("src/features/TableEditor.tsx"), /Try again"\)\), run, models: pk\.canModel \}\}/, "the table's own run, queued behind a save");
});
