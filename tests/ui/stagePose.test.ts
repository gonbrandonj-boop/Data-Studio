// Equip on character: the record view's stage shows a weapon or shield of an old client in the hand of a character
// that may hold it, as the game draws it equipped (crates/studio-art/src/legacy/hold.rs holds what was read from the
// game). The stage reaches React, three.js and Tauri, so its source is read, not run; the bar itself is checked in the
// app (docs/REDESIGN.md, "Equip on character").
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const stage = read("src/features/record/RecordStage.tsx");
const tools = read("src/features/record/StageTools.tsx");

test("the pose bar is one button on a weapon alone and three on a character, as the design has them", () => {
  // Bottom centre of the stage, one group, which says which of the two it is.
  assert.match(tools, /<div role="group" aria-label="On a character" data-stage-pose=\{p\.equip\.on \? "equipped" : "alone"\} className="studio-hud absolute bottom-4 left-1\/2 z-\[1\] flex -translate-x-1\/2 /);
  assert.match(tools, /<Tool id="equip" icon=\{UserRound\} name="Equip on character" title="Preview on character: [^"]+" onClick=\{\(\) => p\.equip!\.set\(true\)\} \/>/);
  assert.match(tools, /<Tool id="unequip" icon=\{Box\} title="Return to weapon: [^"]+" onClick=\{\(\) => p\.equip!\.set\(false\)\} \/>/);
  assert.match(tools, /<Tool id="body" icon=\{UserRound\} name=\{p\.equip\.body \?\? "Character"\} label=\{`Switch body, now \$\{p\.equip\.body \?\? "Character"\}`\} title="Switch body: /);
  assert.match(tools, /<Tool id="strike" icon=\{Swords\} name=\{p\.equip\.attack \? "Attack" : "Ready"\} label=\{`Switch pose, now \$\{p\.equip\.attack \? "Attack" : "Ready"\}`\} lit=\{p\.equip\.attack\} /);
  // What cannot be done says why and keeps the keyboard: no other holder, no attack motion.
  assert.match(tools, /off=\{p\.equip\.next \? null : "No other character may hold it\./);
  assert.match(tools, /off=\{p\.equip\.strike \? null : "No attack motion to show: /);
});

test("the bar's buttons have names that say what they do, and the swap is said", () => {
  // The words shown stay part of the name; a name that states the pose is lit without also being a pressed toggle.
  assert.match(tools, /aria-label=\{label \?\? \(name \? undefined : title\)\}/);
  assert.match(tools, /open \|\| pressed \|\| lit \? "bg-bg-4 text-gold" : "text-text-1"/);
  assert.doesNotMatch(tools, /id="strike"[^\n]*pressed=/);
  assert.match(tools, /<span role="status" className="sr-only">\{p\.equip\.on \? `Shown in the hand of \$\{p\.equip\.body \?\? "a character"\}` : ""\}<\/span>/);
});

test("the model file's name keeps clear of the pose bar at every stage width", () => {
  assert.match(tools, /p\.equip \? "max-w-\[calc\(50%-190px\)\] @max-\[560px\]:max-w-\[calc\(50%-110px\)\]" : "max-w-\[45%\]"/);
  // The hint that shares the bottom edge gives its place to the bar.
  assert.match(stage, /\{meshes\.length > 0 && !bare && !equip && !clean && <span /);
});

test("the wish to see it on a character is kept from row to row, and only the record view's own stage has it", () => {
  assert.match(stage, /^let keptEquipped = false;$/m);
  assert.match(stage, /const \[equipped, setEquippedNow\] = useState\(\(\) => Boolean\(tools\) && keptEquipped\);/);
  assert.match(stage, /const setEquipped = \(on: boolean\) => \(keptEquipped = on, setEquippedNow\(on\)\);/);
  // The bar is offered where the row says a hand holds it, or where it is held now.
  assert.match(stage, /const equip = tools && client && target && \(holder \|\| target\.canHold\) \? \{/);
  assert.match(stage, /\{holder && equip && <BodyBar says="Held by" body=\{holder\} raceOnly=\{false\} onChange=\{pick\} \/>\}/);
  assert.match(read("src/lib/legacy/stageApi.ts"), /heldBy: LookBody \| null;\s+canHold: boolean;/);
});

test("a held item is first shown as the character stands with it, and Attack plays the first attack", () => {
  // Before the first frame: never as its file stores it, at the character's feet.
  assert.match(stage, /if \(live && target\.heldBy && target\.clips\[0\]\) await stageApi\.pose\(info\.modelId, target, target\.clips\[0\], 0\);/);
  assert.match(stage, /setClipAt\(READY\);\s+setShown\(\{ info, buffers, target \}\);/);
  assert.match(stage, /const READY = \{ clip: 0, plays: false \};/);
  assert.match(stage, /attack: held !== null && clipAt\.clip > 0, strike: held && held\.clips\.length > 1 \? \(on: boolean\) => setClipAt\(\{ clip: on \? 1 : 0, plays: on \}\) : null,/);
  // The clip bar under the character and the pose bar show one clip: a pick in either is the other's.
  assert.match(stage, /picked=\{shown\.target\.heldBy \? clipAt : undefined\} onPick=\{\(clip\) => setClipAt\(\{ clip, plays: false \}\)\}/);
  // Another clip starts playing only when asked to (Attack), never because one was picked in the list.
  const bar = read("src/components/ClipBar.tsx");
  assert.match(bar, /starts = false \}/);
  assert.match(bar, /useEffect\(\(\) => void \(now\.current = 0, setAt\(0\), setLength\(null\), setPlaying\(starts\)\), \[of\]\);/);
});

test("the file named on a character is the item's, and its icon is not made from that view", () => {
  assert.match(stage, /const file = \(drawn\.find\(\(d\) => d\.hold\) \?\? drawn\[0\]\)\?\.mesh\.split\(\/\[\\\\\/\]\/\)\.pop\(\);/);
  assert.match(stage, /const ON_A_CHARACTER = "[^"]*Return to weapon[^"]*";/);
});

test("under its bars the record view's stage keeps a floor, and the strip under it gives way", () => {
  assert.match(stage, /className=\{tools && !wide \? "flex min-h-\[188px\] flex-1" : "flex min-h-0 flex-1"\}/);
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /<section [^>]*className="@container flex min-h-9 shrink flex-col border-t /);
  assert.match(strip, /tabIndex=\{-1\} className="min-h-0 overflow-y-auto outline-none"/);
});

test("a character's short name is its class, its full name its race too", () => {
  const parts = read("src/features/modelParts.tsx");
  assert.match(parts, /const who = job && short \? job : `\$\{race\?\.\[1\] \?\? "Character"\}\$\{job \? ` \$\{job\}` : ""\}`;\s+return `\$\{who\}, \$\{b\.sex === 1 \? "woman" : "man"\}`;/);
});
