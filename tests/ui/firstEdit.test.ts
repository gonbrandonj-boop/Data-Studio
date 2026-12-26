// "Your first edit" (docs/REDESIGN.md; Direction D v31's Home in its first state and its guided edit): what Home
// offers and says is a rule (src/features/home/firstEdit.ts), the guided trial's own words and its one way back are
// rules (src/features/record/trialRules.ts), and how they are wired is pinned from the sources.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { cardSays, editSeen, isFirst, LEVEL_MOST, nudged, offered, suggestedLevel } from "../../src/features/home/firstEdit.ts";
import { canUndoOwn, GUIDED_FIELD, GUIDED_STEPS, guidedSaid, stepSaid } from "../../src/features/record/trialRules.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";

const read = (file: string) => readFileSync(new URL(`../../${file}`, import.meta.url), "utf8");

test("the card offers level 25, and 30 for an item that is at 25 already", () => {
  assert.equal(suggestedLevel(11), 25);
  assert.equal(suggestedLevel(25), 30);
  assert.equal(suggestedLevel(0), 25);
});

test("the stepper stays between 0 and 255", () => {
  assert.equal(LEVEL_MOST, 255);
  assert.equal(nudged(25, 1), 26);
  assert.equal(nudged(0, -1), 0);
  assert.equal(nudged(255, 1), 255);
});

test("the hint says who would lose or gain the item, in the reference's words", () => {
  assert.deepEqual(cardSays("25", 11), { value: 25, invalid: false, unchanged: false, hint: "Level 11–24 players would lose access." });
  assert.equal(cardSays("12", 11).hint, "Level 11 players would lose access.");
  assert.equal(cardSays("5", 11).hint, "Level 5–10 players would gain access.");
  assert.equal(cardSays("10", 11).hint, "Level 10 players would gain access.");
  assert.equal(cardSays(" 30 ", 25).value, 30, "blanks around the number are not a fault");
});

test("a level that cannot be tried is said, and nothing starts from it", () => {
  for (const text of ["", "abc", "-1", "2.5", "256", "1e2", "99999"]) {
    const says = cardSays(text, 11);
    assert.equal(says.invalid, true, text);
    assert.equal(says.value, null, text);
    assert.equal(says.hint, "Enter a whole level from 0 to 255.");
  }
  assert.deepEqual(cardSays("11", 11), { value: 11, invalid: false, unchanged: true, hint: "Choose a different level to see its effect." });
});

test("a character starts at level 1: between a requirement of 0 and of 1 nobody gains or loses", () => {
  assert.equal(cardSays("1", 0).hint, "Every character meets either requirement.");
  assert.equal(cardSays("0", 1).hint, "Every character meets either requirement.");
  assert.equal(cardSays("3", 0).hint, "Level 1–2 players would lose access.", "nobody is at level 0");
  assert.equal(cardSays("0", 3).hint, "Level 1–2 players would gain access.");
});

test("Home is in its first state only for a studio that has opened one place at most and has seen no edit", () => {
  const fresh = { done: false, client: true, unsaved: 0, waiting: 0, places: 1 };
  assert.equal(isFirst(fresh), true);
  assert.equal(isFirst({ ...fresh, places: 0 }), true);
  assert.equal(isFirst({ ...fresh, places: 2 }), false, "a studio that has been worked in");
  assert.equal(isFirst({ ...fresh, done: true }), false, "it never comes back");
  assert.equal(isFirst({ ...fresh, client: false }), false, "the item is a client's");
  assert.equal(isFirst({ ...fresh, unsaved: 1 }), false);
  assert.equal(isFirst({ ...fresh, waiting: 3 }), false);
  assert.equal(editSeen({ unsaved: 0, waiting: 0 }), false);
  assert.equal(editSeen({ unsaved: 1, waiting: 1 }), true);
  assert.equal(editSeen({ unsaved: 0, waiting: 2 }), true, "a change list that waits");
});

test("the item offered is the first with a name of its own and a whole level", () => {
  const rows = [
    { name: "", level: "5" },
    { name: "Row 2", namePlaceholder: true, level: "5" },
    { name: "No level", level: null },
    { name: "Odd", level: "1.5" },
    { name: "Too high", level: "300" },
    { name: " Long Sword ", level: "11" },
    { name: "Noble Long Sword", level: "13" },
  ];
  const got = offered(rows, (r) => r.level);
  assert.equal(got?.row.name, " Long Sword ");
  assert.equal(got?.level, 11);
  assert.equal(offered(rows.slice(0, 5), (r) => r.level), null, "a list without one has no card");
  assert.equal(offered([{ name: "Zero", level: "0" }], (r) => r.level)?.level, 0, "a level of 0 is a level");
});

test("the guided trial names its steps and says the first in the reference's words, with the studio's own for an edit", () => {
  assert.deepEqual([...GUIDED_STEPS], ["Preview", "Check", "Edit"]);
  assert.equal(GUIDED_FIELD, "Required level");
  const own = stepSaid({ step: 0, readOnly: false, restore: false, kept: false, back: false, table: "Item.SData", saved: true });
  assert.deepEqual(guidedSaid(own, { step: 0, readOnly: false, suggest: 25 }), { title: "Your first edit", text: "Try level 25 or choose your own. Check the effect before making the edit." });
  assert.deepEqual(guidedSaid(own, { step: 0, readOnly: false, suggest: null }), { title: "Your first edit", text: own.text }, "another number has the trial's own words");
  assert.equal(guidedSaid(own, { step: 0, readOnly: true, suggest: 25 }).text, own.text, "a table that takes no edit is not told to make one");
  const check = stepSaid({ step: 1, readOnly: false, restore: false, kept: false, back: false, table: "Item.SData", saved: true });
  assert.equal(guidedSaid(check, { step: 1, readOnly: false, suggest: 25 }), check, "the other steps are the trial's own");
});

test("\"Undo this edit\" is offered only while the table's next Undo is that edit", () => {
  const made = { kept: true, restored: false, canUndo: true, grouped: false, revision: 7, madeAt: 7, dirty: true };
  assert.equal(canUndoOwn(made), true);
  assert.equal(canUndoOwn({ ...made, revision: 8 }), false, "the table was changed since: Undo would take that back");
  assert.equal(canUndoOwn({ ...made, madeAt: null }), false, "nothing was written, or it was taken back already");
  assert.equal(canUndoOwn({ ...made, kept: false }), false, "the row holds another value");
  assert.equal(canUndoOwn({ ...made, restored: true }), false, "a value put back as saved is not an edit to undo");
  assert.equal(canUndoOwn({ ...made, canUndo: false }), false);
  assert.equal(canUndoOwn({ ...made, grouped: true }), false, "a part of a larger action is the table's own Undo's");
  assert.equal(canUndoOwn({ ...made, dirty: false }), false, "saved since");
});

test("the guided edit is wired: Home's card and button, the trial's guided mode, the way between them", () => {
  const home = read("src/features/Welcome.tsx");
  assert.match(home, /const first = !loading && !unavailable && isFirst\(\{ done: firstDone, client: front !== null, unsaved: unsaved\.length, waiting, places: places\.length \+ recent\.length \}\);/, "decided once the places opened before are read, and never from a list that could not be read");
  assert.match(home, /useLayoutEffect\(\(\) => void \(offered && left === null && leftBox\.current\?\.matches\(":hover, :focus-within"\) && setLeft\("continue"\)\), \[offered\]\);/, "the card is not put under a pointer or a key that is in the column already");
  assert.match(home, /const offer = useOffer\(first \? front : null\);/, "the item table is opened behind Home only for the first card");
  assert.match(home, /useEffect\(\(\) => void \(edited && firstEditDone\(\)\), \[edited\]\);/, "an edit seen ends the first state for good");
  assert.match(home, /\{ id: "first" as const, label: "Your first edit" \}\] : \[\]\), \{ id: "continue" as const, label: "Continue working" \}/, "Continue working stays in reach beside the card");
  assert.match(home, /data-home-try aria-disabled=\{why \? true : undefined\}[^\n]*<Footprints size=\{16\} aria-hidden \/>Try an edit<\/button>/);
  assert.match(home, /if \(offer && shownLeft === "first"\) return previewFrom\(offer, level\.text, document\.getElementById\(LEVEL_BOX\)\);/, "with the card shown, the button starts from the level typed on it");

  const card = read("src/features/home/FirstEditCard.tsx");
  assert.match(card, /if \(says\.invalid \|\| says\.unchanged \|\| says\.value === null\) return void box\?\.focus\(\);\s+void beginGuided\(offer, says\.value\);/, "a level that cannot be tried starts nothing");
  assert.match(card, /<div className="home-first-model" aria-hidden inert>/, "the model is a picture on Home");
  assert.match(card, /else if \(e\.key === "Escape"\) \(e\.stopPropagation\(\), onText\(String\(offer\.level\)\), requestAnimationFrame\(\(\) => box\.current\?\.select\(\)\)\);/, "Escape puts the level back and keeps the keyboard");
  // The model on the card is a picture: nothing there can be pressed, so nothing moves by itself and no button says it can.
  assert.match(card, /const AFLOAT = \{ display: AS_DRAWN, afloat: true, lean: 0\.68 \};/);
  assert.match(read("src/features/record/RecordStage.tsx"), /if \(v && \(v\.setRoll\(lean\), v\.fill\(LEAN_MARGIN\)\)\) return;\s+if \(\+\+tries < 30\) frame = requestAnimationFrame\(go\);/, "leant and filled once the view has fitted the model");
  assert.match(read("src/features/record/RecordStage.tsx"), /<ModelViewport stage afloat=\{bare\?\.afloat\} still=\{bare\?\.still \|\| bare\?\.lean !== undefined\} /);
  const viewport = read("src/components/ModelViewport.tsx");
  assert.match(viewport, /useState\(\(\) => stage && !still && mayTurn\(\)\);/);
  assert.match(viewport, /\{!onTurning && !still && \(/);
  assert.match(card, /const before = openedBefore\(archiveId\);\s+if \(before !== undefined\) return void \(before !== null && setTableId\(before\)\);/, "a table closed since is not opened a second time");
  assert.match(card, /useHeld<\{ of: string; text: string \} \| null>\("home:first-level", null\)/, "the level typed is still there when Home comes back");
  assert.match(card, /aria-describedby=\{hint\} aria-invalid=\{says\.invalid \|\| undefined\}/);

  const start = read("src/features/home/guidedStart.ts");
  assert.match(start, /const \{ info, added \} = await openTableBehind\(archiveId, entryFor\(found, language\(\)\)\);/, "opened behind, as the client's own Items page opens it");
  assert.match(start, /if \(state\.activeTab !== tab\) return;/, "never behind the user's back");
  assert.match(start, /on: stepsEqual\(f\.path, offer\.focus\.path\) && f\.key === offer\.focus\.key && f\.row === offer\.focus\.row/, "the offered row by its list, its key and its place");
  assert.match(start, /if \(now\?\.on && canAskTrial\(tableId\)\) break;\s+[^\n]*\s+if \(now && !now\.on && now\.key !== first\) return;/, "the trial opens only on the offered row, and does not follow a user who chose another");
  assert.match(start, /const \{ toast, activeTab: from \} = useApp\.getState\(\);[\s\S]*if \(useApp\.getState\(\)\.activeTab !== from\) return;/, "a user who went elsewhere while the items were read is left there");
  assert.match(start, /if \(!fields\.some\(\(g\) => g\.fields\.some\(\(f\) => f\.label === GUIDED_FIELD\)\)\) continue;/, "an item whose own form has no level to try is not offered");
  assert.match(start, /const focus: TableFocus = \{ \.\.\.offer\.focus, whole: true, valid: \(\) => useApp\.getState\(\)\.tables\[offer\.tableId\]\?\.state\.revision === offer\.revision \};/, "the item among the others, only while the table is as it was read");
  assert.match(read("src/features/table/useFocusRow.ts"), /if \(!focus\.whole && id && "field" in id && head\.columns\.some\(/);
  assert.doesNotMatch(start + card, /tableSetFields|writeFieldNow|tableSave|api\.table(Undo|Redo)/, "nothing is written from Home");
  assert.match(read("src/features/home/firstDone.ts"), /if \(s\.tables === was\.tables \|\| !Object\.values\(s\.tables\)\.some\(\(t\) => t\.state\.dirty\)\) return;\s+firstEditDone\(\);\s+stop\(\);/, "an edit made anywhere ends the first state");

  const trial = read("src/features/record/TryEdit.tsx");
  assert.match(trial, /<b className="font-semibold">\{guided \? "Guided edit" : "Preview"\}<\/b>/);
  assert.match(trial, /<li key=\{name\} aria-current=\{step === i \? "step" : undefined\} data-done=\{done \|\| undefined\}/);
  assert.match(trial, /\{step === 0 && !guided && problem === null && closest\.length > 0 && \(/, "the closest saved values are the un-guided trial's");
  assert.match(trial, /if \(!undoable \|\| !p\.onUndo \|\| making\.current \|\| !settled\(\)\) return;[\s\S]{0,120}await p\.onUndo\(\);/, "the editor's own Undo, and no backend call of the trial's");
  assert.match(read("src/features/TableEditor.tsx"), /save=\{\{ run: \(\) => void save\.stage\(\), busy \}\} undo=\{undo\}/, "the Undo its Ctrl+Z takes");
  assert.match(read("src/features/table/RecordPanel.tsx"), /guided=\{trialGuided\} onUndo=\{p\.undo\}/);
  assert.match(trial, /if \(guided && "value" in now && now\.wrote\) firstEditDone\(\);/);
  assert.match(trial, /const was = useApp\.getState\(\)\.tables\[info\.tableId\]\?\.state\.revision;\s+try \{\s+const w = await writeFieldNow\(/, "the table's count is taken before the write");
  assert.match(trial, /setMadeAt\(now\.wrote && left && was !== undefined && left\.revision === was \+ 1 \? left\.revision : null\);/, "only where the edit is the one change since");
  assert.doesNotMatch(trial, /setBusy\(false\), setMadeAt\(null\)/, "an Undo that was refused leaves its button");
  // The second review: the keyboard is not lost with the button, a double press does not skip the receipt, and a
  // trial the user has open is never ended by the guided start.
  assert.match(trial, /if \(undoable \|\| !undoHeld\.current\) return;\s+undoHeld\.current = false;\s+if \(!pane\.current\?\.contains\(document\.activeElement\)\) pane\.current\?\.querySelector<HTMLElement>\("h2"\)\?\.focus\(\{ preventScroll: true \}\);/);
  assert.match(trial, /data-trial-review-all onClick=\{\(\) => settled\(\) && p\.onReview\(\)\}/);
  assert.match(start, /if \(useTrials\.getState\(\)\[offer\.tableId\]\) \{\s+await jump\(\(\) => s\.openTable\(offer\.archiveId, offer\.entry\)\);\s+return void s\.toast\("info", TRYING\);\s+\}[\s\S]*const tableId = await jump\(\(\) => s\.openTable\(offer\.archiveId, offer\.entry, focus\)\);/, "asked before the row is chosen");
  assert.match(start, /if \(!now\) return again \? offerOf\(info, false\) : null;/, "a table that moved under the read is read once more");
  assert.match(read("src/features/table/RecordPanel.tsx"), /const trialGuided = useTrials\(\(s\) => s\[info\.tableId\]\?\.guided\);/);
  assert.match(read("src/features/record/trialStore.ts"), /useTrials\.setState\(\{ \[tableId\]: \{ at: null, tried: null, \.\.\.\(guided && \{ guided \}\) \} \}\);/);

  const command = COMMANDS.find((c) => c.id === "client.guided");
  assert.equal(command?.menu, "Tools");
  assert.equal(command?.why?.({ front: "home", client: false, clients: 0 } as never), "Open a client first");
  assert.match(read("src/features/commands.ts"), /"client\.guided": \(\) => \{\s+const id = clientOf\(useApp\.getState\(\)\);\s+if \(id !== null\) void import\("\.\/home\/guidedStart"\)\.then\(\(m\) => m\.beginGuidedFor\(id\)\);/);
});

test("the first card's measures are the design's: a stepper of 31 with a box of 53, a button of 35, the model in the right 53%", () => {
  const css = read("src/styles/home.css");
  assert.match(css, /\.home-first > \.home-first-crest,\s+\.home-first > \.home-first-model \{[^}]*inset: 0 auto 0 47%;\s+width: 53%;/);
  assert.match(css, /\.home-first-model \{[^}]*mask-image: linear-gradient\(90deg, transparent, #000 15%\);/);
  assert.match(css, /\.home-first-words \{[^}]*gap: 12px;\s+max-width: 53%;/);
  assert.match(css, /\.home-first-stepper > input \{\s+width: 53px;\s+height: 31px;/);
  assert.match(css, /\.home-first-stepper > button \{[^}]*width: 31px;\s+height: 31px;/);
  assert.match(css, /\.home-button\.home-first-go \{ height: 35px; padding: 0 15px;/);
  assert.match(css, /\.home-first-stepper > input \{ width: 43px; height: 25px;[^}]*\}\s+\.home-first-stepper > button \{ width: 25px; height: 25px; \}/, "the low window's");
});
