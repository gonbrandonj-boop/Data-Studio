// What the studio says of kept steps (keptWords.ts) and the question before the window closes (closeAssets.ts,
// App.tsx), the latter held fixed in the source since a window is not run here.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { discardWords, keptLine, notRemovedWords, quitTurns, quitWords, unknownStepsWords, unsavedWords, type KeptSteps } from "../../src/lib/legacy/keptWords.ts";
import { newKept, noteTyped, onlySteps, PENDING, SCENE_UNSAVED, SHARED, TYPED } from "../../src/lib/legacy/meshDocHeld.ts";
import { losses } from "../../src/stores/losses.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const AT = new Date(2026, 11, 20, 9, 5).getTime();
const kept = (over: Partial<KeptSteps>): KeptSteps => ({ file: "k.shsteps", at: AT, studio: "1", steps: 3, done: 2, fits: true, why: null, torn: false, how: "stopped", damage: null, ...over });

test("a kept file says how it came to be left: a stop, a close with the steps kept, or set aside", () => {
  const stopped = keptLine(kept({}));
  assert.match(stopped, /^A studio that stopped left 3 steps, 2 in effect of this file \(begun on /);
  const closed = keptLine(kept({ how: "closed", steps: 1, done: 1 }));
  assert.match(closed, /^The studio was closed with 1 step of this file that were not in the change list/);
  assert.doesNotMatch(closed, /stopped/);
  const aside = keptLine(kept({ how: "aside" }));
  assert.match(aside, /set aside when not all of it could be brought back/);
  assert.match(aside, /stays as it is until you discard it/);
  // Today is said as today.
  assert.match(keptLine(kept({}), new Date(AT + 60_000)), /begun today at /);
});

test("a kept file that is not whole says which record, and a discard says what goes with it", () => {
  const damage = "Record 4, at byte 210, does not match its checksum.";
  const line = keptLine(kept({ steps: 1, done: 1, torn: true, damage }));
  assert.ok(line.includes(`The file is not whole. ${damage}`), line);
  const asked = discardWords(kept({ steps: 1, done: 1, torn: true, damage }));
  assert.match(asked, /Discarding removes this kept file for good\./);
  assert.match(asked, /after the record that is not whole is in no other place/);
  assert.match(asked, /no other kept file is touched/);
  // A whole file promises nothing about damage.
  assert.doesNotMatch(discardWords(kept({})), /not whole/);
  // One that cannot be brought back says why; one that was not read says only that.
  assert.match(keptLine(kept({ fits: false, why: "they began on another file" })), /They cannot be brought back: they began on another file\.$/);
  assert.match(keptLine(kept({ at: 0, steps: 0, done: 0, fits: false, why: "it is no file of kept steps" })), /^A kept file of this file was not read\. They cannot/);
});

test("closing says what a discard and a keep each do, and says nothing with no steps", () => {
  assert.equal(unsavedWords([]), null);
  const one = unsavedWords([{ what: "model", title: "Item\\bow.3DO", steps: 1 }])!;
  assert.match(one, /^1 step of 1 model, picture or clip \(bow\.3DO\) is not in a change list\./);
  assert.match(one, /"Discard and quit" removes it for good\./);
  assert.match(one, /"Keep the steps and quit" leaves it on disk/);
  const many = unsavedWords([1, 2, 3, 4].map((n) => ({ what: "clip" as const, title: `a\\${n}.ANI`, steps: n })))!;
  assert.match(many, /^10 steps of 4 models, pictures or clips \(1\.ANI, 2\.ANI, 3\.ANI and 1 more\) are not in a change list\./);
  const failed = notRemovedWords(["bow.3DO: the file is in use"]);
  assert.match(failed, /^1 kept file could not be removed \(bow\.3DO: the file is in use\)\. It stays on disk/);
  assert.match(notRemovedWords(["a", "b", "c", "d"]), /\(a; b; c; and 1 more\)\. They stay on disk/);
});

test("closing says of each mix only what is so: steps that can stay, work that is lost either way, and both", () => {
  const steps = unsavedWords([{ what: "scene", title: "Hut", steps: 3 }]);
  const said = '3 changes of 1 scene (Hut) are in no project file. "Discard and quit" removes them for good. "Keep the steps and quit" leaves them on disk: Home offers them when the studio is opened again, and says that the studio was closed with them.';
  // Only steps: nothing says that closing discards them.
  assert.deepEqual(quitWords(losses(0, 1), losses(0, 0), steps), { title: "Quit with unsaved work?", text: said });
  // Only work no button keeps: as before.
  assert.deepEqual(quitWords(losses(2), losses(2), null), { title: "Quit and discard your work?", text: "2 tables have edits that are not saved. Closing discards them; save first to keep them." });
  // Both: the scene is not counted among what closing discards.
  assert.deepEqual(quitWords(losses(2, 1), losses(2, 0), steps), {
    title: "Quit with unsaved work?",
    text: `2 tables have edits that are not saved. Closing discards them; save first to keep them. ${said} "Keep the steps and quit" keeps only those steps: the unsaved edits and work named first are lost with either button.`,
  });
  // A backend that did not say which steps there are: all unsaved work is named, and never nothing.
  assert.match(quitWords(losses(0, 1), null, null).text, /^1 editor holds work/);
});

test("closing does not promise to keep steps that could not be written to disk", () => {
  const kept = unsavedWords([{ what: "scene", title: "Hut", steps: 3, unkept: null }])!;
  assert.doesNotMatch(kept, /could not be written to disk/);
  const off = unsavedWords([{ what: "scene", title: "Hut", steps: 3, unkept: "the disk is full" }, { what: "model", title: "Item\\bow.3DO", steps: 1, unkept: null }])!;
  assert.match(off, / But 3 steps of Hut could not be written to disk \(the disk is full\): "Keep the steps and quit" loses them too\. To keep them, cancel and save the scene first\.$/);
  const one = unsavedWords([{ what: "clip", title: "a\\run.ANI", steps: 1, unkept: "its folder refused the file" }])!;
  assert.match(one, / But 1 step of run\.ANI could not be written to disk \(its folder refused the file\): "Keep the steps and quit" loses it too\. To keep it, cancel and add the file to the change list first\.$/);
  // The studio tries once more to write them before it answers, and says why when it could not.
  assert.match(readFileSync("src-tauri/src/legacy/docs_close.rs", "utf8"), /pub unkept: Option<String>,/);
});

test("a tab holds only steps when it holds a scene's or a model's, and nothing typed beside them", () => {
  const own = newKept();
  assert.deepEqual([SCENE_UNSAVED, PENDING, SHARED, TYPED, "a value is being edited"].map((said) => onlySteps("tab", said, own)), [true, true, true, false, false]);
  noteTyped("tab", "panel", true, own);
  assert.deepEqual([onlySteps("tab", PENDING, own), onlySteps("other", PENDING, own)], [false, true]);
});

test("one asking before the window closes runs at a time, and a Cancel ends the one on its way", async () => {
  const turns = quitTurns();
  const answers: ((docs: string[]) => void)[] = [];
  const wait = () => new Promise<string[]>((answer) => answers.push(answer));
  // A second click on the close button while the studio is asked starts no second asking.
  const first = turns.ask(wait);
  assert.equal(await turns.ask(wait), null);
  assert.equal(answers.length, 1);
  answers[0]([]);
  assert.deepEqual(await first, { answer: [] });
  // A Cancel that comes while an asking waits: its answer closes nothing.
  const second = turns.ask(wait);
  turns.cancel();
  answers[1]([]);
  assert.equal(await second, null);
  // After either, the next asking is answered as usual; one that fails frees the turn too.
  const third = turns.ask(wait);
  answers[2](["a scene"]);
  assert.deepEqual(await third, { answer: ["a scene"] });
  await assert.rejects(turns.ask(() => Promise.reject(new Error("no"))));
  const last = turns.ask(wait);
  answers[3]([]);
  assert.deepEqual(await last, { answer: [] });
});

test("the window asks the backend before it closes, discards before it quits, and tells what was not removed", () => {
  const ask = read("src/features/legacy/closeAssets.ts");
  // With nothing to lose the window closes at once; cancelled, no command was called.
  assert.match(ask, /if \(!lost && !steps\) return quit\(\);/);
  // A backend that fails, or does not answer in time, has not said "none": the window asks, and says that it does
  // not know. It never closes unasked over steps that may be in memory only, and never stays open for good.
  assert.match(ask, /const said = await turns\.ask\(\(\) => Promise\.race\(\[unsaved\(\)\.catch\(\(e: unknown\) => errorMessage\(e\)\), late\]\)\);/);
  assert.match(ask, /if \(typeof docs === "string"\) return void useApp\.getState\(\)\.askConfirm\(\{ \.\.\.unknownStepsWords\(lost, docs\), yes: "Quit anyway", onYes: quit, onNo: cancelQuit \}\);/);
  // The page stays usable while the studio is asked: what would be lost is read after the answer, an asking that
  // another is ahead of or that a Cancel came after closes nothing, and a change begun meanwhile asks the window
  // again. So does a document that began or stopped holding steps meanwhile: "Discard and quit" removes the steps
  // of every document, so the question has to have named them all.
  assert.match(ask, /const before = holders\(\);\s+const said = await turns\.ask\(/);
  assert.match(ask, /if \(!said\) return;\s+\/\/[^\n]+\n\s+const now = losses\(\);\s+(\/\/[^\n]+\n\s+)+if \(!now \|\| holders\(\) !== before\) return again\(\);\s+const \{ lost, beside \} = now;/);
  assert.match(ask, /also: steps \? \{ label: "Keep the steps and quit", onClick: quit \} : undefined,\s+onNo: cancelQuit,/);
  // A Cancel in any of the questions about closing ends an asking that is still on its way.
  assert.match(ask, /export const cancelQuit = \(\): void => turns\.cancel\(\);/);
  assert.match(ask, /title: "Some kept steps could not be removed", text: notRemovedWords\(failed\), yes: "Quit anyway", onYes: quit, onNo: cancelQuit \}/);
  assert.match(read("src/App.tsx"), /title: "Not everything is saved yet", [^\n]+ yes: "Quit anyway", onYes: quit, onNo: cancelQuit \}\),/);
  assert.doesNotMatch(ask, /catch\(\(\) => \[\]/);
  const unknown = unknownStepsWords(null, "the studio is busy");
  assert.equal(unknown.title, "Quit without knowing what is unsaved?");
  assert.match(unknown.text, /^The studio could not say whether a model, a picture, a clip or a scene holds steps that are in no file \(the studio is busy\)\. /);
  assert.match(unknown.text, /steps it could not keep on disk go with the window\.$/);
  assert.match(unknownStepsWords(losses(2), "x").text, /^2 tables have edits that are not saved\. Closing discards them; save first to keep them\. The studio could not say/);
  assert.match(ask, /\.\.\.quitWords\(lost, beside, steps\),/);
  assert.match(ask, /yes: "Discard and quit",\s+onYes: \(\) => void \(steps \? discardThenQuit\(quit\) : quit\(\)\),\s+also: steps \? \{ label: "Keep the steps and quit", onClick: quit \} : undefined,/);
  // The discard runs first; the window quits after it, and a failure is said before that.
  assert.match(ask, /const failed = await discardUnsaved\(\)\.catch\(\(e: unknown\) => \[errorMessage\(e\)\]\);\s+if \(!failed\.length\) return quit\(\);\s+useApp\.getState\(\)\.askConfirm\(\{ title: "Some kept steps could not be removed", text: notRemovedWords\(failed\)/);
  const app = read("src/App.tsx");
  assert.match(app, /if \(!lossesNow\(\)\.lost && !mayHoldSteps\(\)\) return;\s+e\.preventDefault\(\);/);
  assert.match(app, /void askToQuit\(\(\) => \(!anyway && busyNow\(\) \? null : lossesNow\(\)\), \(\) => \(\(quitting = true\), void win\.destroy\(\)\), \(\) => void win\.close\(\)\);/);
  assert.match(app, /const beside = losses\(dirty, Object\.entries\(pending\)\.filter\(\(\[key, said\]\) => !onlySteps\(key, said\)\)\.length \+ typedToasts\(toasts\)\);/);
  // The backend removes only its own documents' files on a discard, and names the rest as kept when it exits.
  const close = read("src-tauri/src/legacy/docs_close.rs");
  assert.match(close, /fn asset_docs_unsaved\(/);
  assert.match(close, /fn asset_docs_discard_unsaved\(/);
  assert.match(read("src-tauri/src/lib.rs"), /legacy::docs_close::close\(&state\)/);
  // Both offers word a kept file the same way.
  for (const file of ["src/features/legacy/MeshKept.tsx", "src/features/legacy/KeptOffer.tsx"]) assert.match(read(file), /text: discardWords\(k\),/);
});
