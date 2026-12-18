// The old-client map's 3D view: which layers it marks at first and after a switch, apart for Studio's picture and the
// game's, and which placement a click on the game's picture selects (never one the newest edits may have moved to another
// row). The rules are run; the page and the hooks reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { GameViewHit } from "../../src/lib/api.ts";
import type { MapDraft, MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import { gameEdits, NO_ROW } from "../../src/features/gameview/gameView.ts";
import { ACTOR_LIST } from "../../src/features/gameview/actorPick.ts";
import { AREA_LAYERS, buildLayers, readMapValue, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { OTHER_READING, TAKEN_OUT } from "../../src/features/legacy/move3d.ts";
import { BEHIND, placedBy, shownIn } from "../../src/features/legacy/shown3d.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const at = (x: number) => ({ position: { x, y: 0, z: 0 }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } });
const doc: WorldDoc = {
  ...(readMapValue("world", {}) as WorldDoc),
  // Seven lists in the file's order, list k with k + 1 rows.
  placements: Array.from({ length: 7 }, (_, k) => ({ names: ["a.SMOD"], rows: Array.from({ length: k + 1 }, (_, i) => ({ index: 0, placement: at(i) })) })),
};
const layers = buildLayers(doc, [], null);
const on = (shown: Record<string, boolean>) => Object.keys(shown).filter((id) => shown[id]);

test("Studio's picture has its dots and portals at first, without the placed models' dots (it draws the models), the sound rings and the other boxes; the game's picture has no mark", () => {
  const studio = shownIn("studio", layers, {});
  assert.deepEqual(Object.keys(studio), layers.map((l) => l.id), "every layer is said, so none falls back to the 2D map's default");
  for (const id of [...AREA_LAYERS, "sounds"]) assert.equal(studio[id], id === "portals", id);
  for (const l of layers) if (!AREA_LAYERS.has(l.id) && l.id !== "sounds") assert.equal(studio[l.id], l.defaultVisible && !l.id.startsWith("pl:"), l.id);
  assert.ok(!on(studio).some((id) => id.startsWith("pl:")), "thousands of dots would hide the textured ground");
  assert.deepEqual(on(shownIn("game", layers, {})), []);
});

test("a switch turned stays, also on another map's layers; the 2D map's own defaults are as before", () => {
  assert.deepEqual(on(shownIn("game", layers, { "pl:0": true, sounds: true })), ["pl:0", "sounds"]);
  const studio = shownIn("studio", layers, { "pl:0": false, portals: true });
  assert.equal(studio["pl:0"], false);
  assert.equal(studio.portals, true);
  for (const id of [...AREA_LAYERS, "sounds"]) assert.equal(layers.find((l) => l.id === id)?.defaultVisible, true, id);
  // Kept as MapPage keeps its own, each picture under its own key.
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /useKept<Record<string, boolean>>\("legacy-map:shown", \{\}\)/);
  assert.match(page, /useKept<Record<string, boolean>>\("legacy-map:shown-game", \{\}\)/);
  // What is drawn is what is picked: both get the same switches, and the 2D map's do not reach the 3D view.
  assert.match(page, /useMove3D\(\{[^}]*layers: view\.layers, visible,/);
  assert.match(page, /<Map3DView\s+\{\.\.\.view\}\s+doc=\{mv\.doc\}\s+visible=\{visible\}/);
  assert.doesNotMatch(read("src/features/legacy/LegacyMap.tsx").match(/<LegacyMap3D [^\n]*tabKey=[^\n]*/)![0], /visible=/);
  assert.match(read("src/features/legacy/useMove3D.ts"), /layers\.filter\(\(l\) => visible\[l\.id\] && \(boxes \|\| !AREA_LAYERS\.has\(l\.id\)\)\)/);
});

const READ = "a".repeat(64);
const hit = (list: number, row: number): GameViewHit => ({ list, kind: "shape", row, model: "a.SMOD", center: [0, 0, 0], radius: 1 });
const move: MapOp = { op: "set", list: "place1", row: 0, column: "x", value: "5" };
const draft = (...ops: MapOp[]): MapDraft => ({ base: ops.length ? READ : null, ops });
/** The picture draws exactly the edits of `d`, unless `drawn` says others. */
const pick = (h: GameViewHit, d = draft(), drawn: string | null = JSON.stringify(gameEdits(d, READ))) => placedBy(h, { drawn, draft: d, read: READ, doc });

test("a hit on lists 0 to 3 (building, shape, tree, grass) is that row of that list of the file", () => {
  for (let k = 0; k < 4; k++) assert.deepEqual(pick(hit(k, k)), { layer: `pl:${k}`, row: k });
  // Moves, renames, heights and a place added at its list's end leave every row its number.
  const d = draft(move, { op: "rename", names: "place1", at: 0, name: "b.SMOD" }, { op: "add", list: "place1", name: "b.SMOD", like: null });
  assert.deepEqual(pick(hit(1, 1), d), { layer: "pl:1", row: 1 });
  assert.equal(pick(hit(1, 2), d), null, "the place added: the page has no such row yet");
});

test("no row, a monster or NPC, and the Entity\\Object and later lists select nothing", () => {
  assert.equal(pick(hit(1, NO_ROW)), null, "the client's own art");
  assert.equal(pick(hit(4, NO_ROW)), null, "an Entity\\Object part");
  assert.equal(pick(hit(4, 0)), null, "list 4 of a hit is not the file's list 4 (.VANI)");
  assert.equal(pick(hit(ACTOR_LIST, 0)), null);
  assert.equal(pick(hit(ACTOR_LIST, 0), draft(move), null), null, "and nothing is said of edits");
});

test("a picture that does not draw the newest edits selects nothing, and says so", () => {
  assert.equal(pick(hit(1, 1), draft(move), JSON.stringify(gameEdits(draft(), READ))), BEHIND, "a move not drawn yet");
  assert.equal(pick(hit(1, 1), draft(), JSON.stringify(gameEdits(draft(move), READ))), BEHIND, "an Undo not drawn yet");
  assert.equal(pick(hit(1, 1), draft(move), null), BEHIND, "a reload under way, refused, or between the click and its answer");
});

test("an edit list that takes a file out, or began on another reading, selects nothing, in the 3D view's own words", () => {
  assert.equal(pick(hit(1, 1), draft({ op: "delete", list: "place1", at: 0 })), TAKEN_OUT);
  assert.equal(pick(hit(1, 1), { base: "b".repeat(64), ops: [move] }), OTHER_READING, "the game then draws no edits: NO_EDITS");
});

test("the hook says which edits a card's picture drew; the page selects from it only when no mark was under the click", () => {
  const hook = read("src/features/gameview/useGameView.ts");
  // From the first frame of a start or a reload, the edits that one was sent; none from the moment a reload goes.
  assert.match(hook, /if \(e\.state === "ready" && \(e\.revision === now\.current\.latest \|\| e\.revision === reload\)\) now\.current\.drawn = now\.current\.loading;/);
  assert.match(hook, /n\.reload = reload\.revision;\s+Object\.assign\(n, \{ loading: JSON\.stringify\(reload\.edits\), drawn: null \}\);/);
  assert.match(hook, /setCardDrawn\(drawn !== null && drawn === n\.drawn \? drawn : null\)/);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  // The boxes of the kinds switched on are taken too, after the marks (to move and size them).
  assert.match(page, /free\.current = mv\.pick\(x, down\.current, true\);/);
  assert.match(page, /gv\.card && free\.current \? placedBy\(gv\.card, \{ drawn: gv\.refused \? null : gv\.cardDrawn, draft, read, doc: asRead \}\) : null/);
});

test("both map pages have the one switch, in gameview", () => {
  for (const page of ["servermap/MapPage.tsx", "legacy/LegacyMap3D.tsx"]) {
    const text = read(`src/features/${page}`);
    assert.match(text, /import \{ MapSwitch \} from "\.\.\/gameview\/MapSwitch";/, page);
    assert.match(text, /aria-label="Shown in the map"/, page);
    assert.doesNotMatch(text, /role="switch"/, page);
  }
});
